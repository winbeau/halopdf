use super::blocks::{BlockStyle, TextBlock};
use super::fallback::MAX_TYPE3_GLYPHS;
use super::lines::{page_dict, text_lines};
use super::rewrite::rewrite_block_from;
use super::{DecodeBudget, Dict, Document, EditError, Object, TextLine, TextSession};

/// An embedded source font or an approved bundled document-font choice.
/// Source bytes stay in memory and are never installed or copied into another document.
#[derive(Clone, Debug)]
pub struct TextEditorFont {
    pub resource: String,
    pub face: String,
    pub bytes: Vec<u8>,
    /// A selectable replacement, rather than a source/matching preview face. Merely listing
    /// this choice must not reload an open editor's font atlas.
    pub choice_only: bool,
}

/// Reserved document-font choice for explicitly replacing text with the bundled Thai face.
/// This is a selector, never a font resource written into a PDF.
const BUILTIN_THAI_FONT: &str = "builtin:thai";

pub(super) fn builtin_thai_choice(fonts: &Dict) -> String {
    let mut choice = BUILTIN_THAI_FONT.to_owned();
    while fonts.contains(choice.as_bytes()) {
        choice.push('_');
    }
    choice
}

pub fn text_editor_fonts(doc: &Document, page: usize) -> Result<Vec<TextEditorFont>, EditError> {
    let p = page_dict(doc, page)?;
    let resources = p.dict.get(b"Resources").and_then(|o| doc.dict(o)).unwrap_or_default();
    let fonts = resources.get(b"Font").and_then(|o| doc.dict(o)).unwrap_or_default();
    let mut budget = 32_usize << 20;
    // Every program decoded counts, usable or not, so aliases of one program can't repeat the work.
    let mut decode = DecodeBudget::new(2 * budget, 0);
    let mut result = Vec::new();
    for (name, font) in fonts.iter().take(128) {
        let Some(font) = doc.dict(font) else { continue };
        let Some(bytes) = halopdf_fonts::pdf::embedded_sfnt_within(doc, &font, &mut decode) else { continue };
        if bytes.len() > budget {
            continue;
        }
        budget -= bytes.len();
        result.push(TextEditorFont {
            resource: String::from_utf8_lossy(name).into_owned(),
            face: halopdf_fonts::pdf::base_font_name(doc, &font).rsplit('+').next().unwrap_or_default().to_owned(),
            bytes,
            choice_only: false,
        });
    }
    // The approved full face follows all source subsets in the editor's font stack. It can
    // display newly inserted glyphs before Apply without changing the source text's face.
    let source_faces: Vec<_> = result.iter().map(|p| p.face.clone()).collect();
    for face in source_faces {
        for full in halopdf_fonts::embedding::matching_faces(&face) {
            if full.bytes.len() > budget || result.iter().any(|p| p.resource == format!("PCApproved{}", full.name())) {
                continue;
            }
            budget -= full.bytes.len();
            result.push(TextEditorFont {
                resource: format!("PCApproved{}", full.name()),
                face: face.clone(),
                bytes: full.bytes.to_vec(),
                choice_only: false,
            });
        }
    }
    // A missing source family must not make the bundled Thai replacement undiscoverable.
    // Offering it does not change the source; callers explicitly select this choice to replace it.
    if let Some(thai) = halopdf_fonts::document_thai_font()
        && thai.bytes.len() <= budget
    {
        result.push(TextEditorFont {
            resource: builtin_thai_choice(&fonts),
            face: thai.family.into(),
            bytes: thai.bytes.to_vec(),
            choice_only: true,
        });
    }
    Ok(result)
}

/// Load an explicit full face into this page's resources. Nothing on the page is replaced;
/// the new resource can complete matching source subsets or be chosen in a text style.
/// Automatically extracts the best matching face if `bytes` is a `.ttc`/`.otc` collection.
pub fn register_text_font(doc: &mut Document, page: usize, bytes: &[u8]) -> Result<String, EditError> {
    let idx = if halopdf_fonts::embedding::is_collection(bytes) { halopdf_fonts::embedding::best_collection_face(bytes) } else { 0 };
    register_text_font_face(doc, page, bytes, idx)
}

/// Load face `face_index` of `bytes` (standalone SFNT or `.ttc`/`.otc` collection) into this page's resources.
pub fn register_text_font_face(doc: &mut Document, page: usize, bytes: &[u8], face_index: u32) -> Result<String, EditError> {
    let standalone = halopdf_fonts::embedding::standalone_face(bytes, face_index).map_err(EditError::Invalid)?;
    halopdf_fonts::embedding::validate_document_input(&standalone).map_err(EditError::Invalid)?;
    let (_, postscript) = halopdf_fonts::embedding::names(&standalone).map_err(EditError::Invalid)?;
    let p = page_dict(doc, page)?;
    let mut resources = p.dict.get(b"Resources").and_then(|o| doc.dict(o)).unwrap_or_default();
    let mut fonts = resources.get(b"Font").and_then(|o| doc.dict(o)).unwrap_or_default();
    let name = halopdf_fonts::embedding::embed(doc, &mut fonts, &standalone, &postscript).map_err(EditError::Invalid)?;
    resources.set(b"Font".to_vec(), Object::Dict(fonts));
    doc.update_dict(p.obj, |d| d.set(b"Resources".to_vec(), Object::Dict(resources)))?;
    Ok(name)
}

/// Read-only draft bounds, measured with the same PDF rewrite used by Apply/Save.
#[derive(Clone, Debug, PartialEq)]
pub struct TextEditLayout {
    pub source_rect: [f64; 4],
    pub draft_rect: Option<[f64; 4]>,
    pub overflow: bool,
    /// Whether the draft lies over other text of the page that the paragraph didn't lie over.
    pub over_text: bool,
    /// Whether some of that text stands above the paragraph.
    pub over_above: bool,
    /// Whether it lies over a picture, a rule or a fill that the paragraph didn't lie over.
    pub over_drawing: bool,
}

pub fn text_edit_layout(doc: &Document, page: usize, block: usize, text: &str, style: &BlockStyle) -> Result<TextEditLayout, EditError> {
    TextSession::open(doc, page, block)?.layout(text, style)
}

/// A paragraph with a draft applied, on a copy of its document.
pub(super) struct Rewritten {
    pub(super) document: Document,
    /// The page's lines then, and which of them are the paragraph's.
    pub(super) lines: Vec<TextLine>,
    pub(super) own: Vec<usize>,
}

/// Paragraph `source` (number `block` among the page's `lines`) with `text` in it: the rewrite Apply runs, on a copy of `doc`.
pub(super) fn rewritten(
    doc: &Document,
    page: usize,
    lines: &[TextLine],
    source: &TextBlock,
    block: usize,
    text: &str,
    style: &BlockStyle,
) -> Result<Rewritten, EditError> {
    if text == source.editor_text && *style == BlockStyle::default() {
        return Ok(Rewritten { document: doc.clone(), lines: lines.to_vec(), own: source.lines.clone() });
    }
    let mut document = doc.clone();
    rewrite_block_from(&mut document, page, lines.to_vec(), block, Some(text), style, MAX_TYPE3_GLYPHS)?;
    let now = text_lines(&document, page)?;
    let own = own_lines(lines, source, &now);
    Ok(Rewritten { document, lines: now, own })
}

/// Which of `now`, the page's lines after a change of paragraph `source`, are that paragraph's: those that none of the other
/// `lines` of the page before is.
fn own_lines(lines: &[TextLine], source: &TextBlock, now: &[TextLine]) -> Vec<usize> {
    // Subtract the untouched runs by value, rather than by operator offsets: a rewrite may
    // split BT/ET or add font resources. Coincident repeated text counts as often as it is there.
    // Text after the paragraph in its text object is placed anew, which can change the last digits.
    const SAME: f64 = 0.02;
    let key = |line: &TextLine| (line.text.clone(), line.font.clone(), line.color.map(f64::to_bits));
    let mut untouched: std::collections::BTreeMap<_, Vec<([f64; 4], f64)>> = std::collections::BTreeMap::new();
    for (_, line) in lines.iter().enumerate().filter(|(index, _)| !source.lines.contains(index)) {
        untouched.entry(key(line)).or_default().push((line.rect, line.size));
    }
    let own = now.iter().enumerate().filter(|(_, line)| {
        let Some(known) = untouched.get_mut(&key(line)) else { return true };
        let same = |(rect, size): &([f64; 4], f64)| rect.iter().zip(line.rect).all(|(a, b)| (a - b).abs() < SAME) && (size - line.size).abs() < SAME;
        let found = known.iter().position(same);
        found.map(|i| known.swap_remove(i)).is_none()
    });
    own.map(|(i, _)| i).collect()
}

/// How paragraph `block` of `page` of `before` lies in `after`, which is that document after a change of the paragraph alone.
pub fn changed_layout(before: &Document, after: &Document, page: usize, block: usize) -> Result<TextEditLayout, EditError> {
    let (lines, now) = (text_lines(before, page)?, text_lines(after, page)?);
    let source = super::regions::group_blocks(&lines).into_iter().nth(block);
    let source = source.ok_or_else(|| EditError::Invalid("the paragraph no longer exists".into()))?;
    let own = own_lines(&lines, &source, &now);
    Ok(TextEditLayout::of((before, page), &source, &lines, &now, &own))
}

/// Refuses the change of format that made `after` of `before` when it set rows of paragraph `block` of `page` below the end of the
/// page, where nobody sees them. A paragraph that reached over it before, and text that isn't upright, are left alone.
pub fn stays_on_page(before: &Document, after: &Document, page: usize, block: usize) -> Result<(), EditError> {
    /// How much of a row, of its height, may be cut off there: less than its letters without their tails.
    const CUT: f64 = 0.2;
    let (lines, end) = (text_lines(before, page)?, page_dict(before, page)?.crop(before)[1]);
    let Some(source) = super::regions::group_blocks(&lines).into_iter().nth(block) else { return Ok(()) };
    let off = |line: &TextLine| line.rect[1] + CUT * (line.rect[3] - line.rect[1]) < end;
    let own: Vec<&TextLine> = source.lines.iter().filter_map(|i| lines.get(*i)).collect();
    if source.invisible || own.iter().any(|line| off(line) || !line.upright()) {
        return Ok(());
    }
    let now = text_lines(after, page)?;
    let fits = !own_lines(&lines, &source, &now).iter().filter_map(|i| now.get(*i)).any(|line| !line.text.trim().is_empty() && off(line));
    if fits { Ok(()) } else { Err(EditError::Invalid("the text set like that doesn't fit on the page".into())) }
}

impl TextEditLayout {
    /// How much further up the page the paragraph begins, in points.
    pub fn higher(&self) -> f64 {
        self.draft_rect.map_or(0.0, |rect| rect[3] - self.source_rect[3])
    }

    /// How much further down the page the paragraph ends, in points.
    pub fn lower(&self) -> f64 {
        self.draft_rect.map_or(0.0, |rect| self.source_rect[1] - rect[1])
    }

    /// How paragraph `source` of `page` of `doc`, whose lines are `lines`, lies once its lines are those of `now` that `own` names.
    pub(super) fn of((doc, page): (&Document, usize), source: &TextBlock, lines: &[TextLine], now: &[TextLine], own: &[usize]) -> TextEditLayout {
        let rows: Vec<[f64; 4]> = own.iter().filter_map(|i| now.get(*i)).map(shown_rect).collect();
        let rect = rows.iter().copied().reduce(super::union);
        let overflow = rect.is_some_and(|r| {
            r[0] < source.rect[0] - 0.5 || r[1] < source.rect[1] - 0.5 || r[2] > source.rect[2] + 0.5 || r[3] > source.rect[3] + 0.5
        });
        let old: Vec<[f64; 4]> = source.lines.iter().filter_map(|i| lines.get(*i)).map(|l| l.rect).collect();
        let others = lines.iter().enumerate().filter(|(i, l)| !source.lines.contains(i) && !l.text.trim().is_empty()).map(|(_, l)| l.rect);
        let new = |other: &[f64; 4]| rows.iter().any(|r| lies_over(*r, *other)) && !old.iter().any(|r| lies_over(*r, *other));
        let over: Vec<[f64; 4]> = others.filter(new).collect();
        let middle = |r: [f64; 4]| (r[1] + r[3]) / 2.0;
        let over_above =
            over.iter().any(|other| middle(*other) > middle(old.iter().copied().fold([f64::MIN; 4], |a, b| if b[3] > a[3] { b } else { a })));
        let over_text = !over.is_empty();
        let over_drawing = overflow && super::room::over_drawings(doc, page, &old, &rows).unwrap_or(false);
        TextEditLayout { source_rect: source.rect, draft_rect: rect, overflow, over_text, over_above, over_drawing }
    }
}

/// A draft of paragraph `source` (number `block` among the page's `lines`) laid out by the rewrite
/// Apply runs, on a copy of `doc`.
pub(crate) fn layout_draft(
    doc: &Document,
    page: usize,
    lines: &[TextLine],
    source: &TextBlock,
    block: usize,
    text: &str,
    style: &BlockStyle,
) -> Result<TextEditLayout, EditError> {
    if text == source.editor_text && *style == BlockStyle::default() {
        return Ok(TextEditLayout {
            source_rect: source.rect,
            draft_rect: Some(source.rect),
            overflow: false,
            over_text: false,
            over_above: false,
            over_drawing: false,
        });
    }
    let now = rewritten(doc, page, lines, source, block, text, style)?;
    Ok(TextEditLayout::of((doc, page), source, lines, &now.lines, &now.own))
}

/// Where `line` shows letters. Spaces typed after a row's last word are drawn but show nothing, so an upright row is
/// measured to the end of its last word: they don't make a draft overflow (#4199).
fn shown_rect(line: &TextLine) -> [f64; 4] {
    let mut r = line.rect;
    if line.upright() && !line.ink.is_empty() {
        if crate::bidi::rtl_base(&line.text) {
            r[0] = r[0].max(line.ink.iter().map(|i| i[0]).fold(f64::INFINITY, f64::min));
        } else {
            r[2] = r[2].min(line.ink.iter().map(|i| i[2]).fold(f64::NEG_INFINITY, f64::max));
        }
    }
    r
}

impl TextBlock {
    /// Where the page has other text that this paragraph lies over. `lines` are all of the page's.
    pub fn lies_over(&self, lines: &[TextLine]) -> Vec<[f64; 4]> {
        let rows: Vec<[f64; 4]> = self.lines.iter().filter_map(|i| lines.get(*i)).map(shown_rect).collect();
        let others = lines.iter().enumerate().filter(|(i, l)| !self.lines.contains(i) && !l.text.trim().is_empty()).map(|(_, l)| l.rect);
        others.filter(|other| rows.iter().any(|row| lies_over(*row, *other))).collect()
    }
}

/// Whether two rows of text cover each other by more than the little that rows set close do.
fn lies_over(a: [f64; 4], b: [f64; 4]) -> bool {
    let (width, height) = (a[2].min(b[2]) - a[0].max(b[0]), a[3].min(b[3]) - a[1].max(b[1]));
    width > 1.0 && height > (a[3] - a[1]).min(b[3] - b[1]) * 0.35
}
