//! Giving letters the format other letters have, and taking their format off (Format painter, Clear formatting). Only what
//! differs is changed: letters that already look as they are to look stay as the page has them.
//!
//! A font goes with the format. A page that hasn't got it takes the document's own font object into its resources, and a
//! letter that font has no glyph for is drawn as one typed into text of that font is (`FontResolver::encodable_font` and
//! what follows it). Chinese letters and the others each have a font, as Word gives a text two.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use super::blocks::{BlockStyle, RangeStyle, TextBlock, text_blocks};
use super::fallback::{MAX_TYPE3_GLYPHS, same_base_font, strip_subset_tag, unique_font_name};
use super::regions::{Layout, existing_gap, group_blocks, is_centred, source_row_step};
use super::rewrite::{LineEdit, rewrite_block, rewrite_block_from};
use super::row_style::family_key;
use super::{Dict, Document, EditError, Metrics, Object, TextLine, page_dict, text_lines};
use crate::added::{AddedText, Align, Family};

/// The engine takes 1024 ranges.
const MOST_RANGES: usize = 1000;

/// A font to set letters in, which their page may not have yet.
#[derive(Clone, Debug)]
pub enum FontSource {
    /// A font of the document as a page has it among its resources, and its name.
    Document { font: Object, name: String },
    /// A font of the page the letters are on, by the name of its resource. It takes the letters of a script it has any of.
    Page(String),
    /// A font file with one face. Letters it hasn't got stay in their font, as Word leaves Chinese letters alone when a font
    /// without any is picked.
    File(Arc<Vec<u8>>),
    /// A standard family.
    Standard(Family),
}

impl PartialEq for FontSource {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (FontSource::Document { font: a, name: b }, FontSource::Document { font: c, name: d }) => a == c && b == d,
            (FontSource::File(a), FontSource::File(b)) => Arc::ptr_eq(a, b) || a == b,
            (FontSource::Standard(a), FontSource::Standard(b)) => a == b,
            (FontSource::Page(a), FontSource::Page(b)) => a == b,
            _ => false,
        }
    }
}

/// The fonts letters are to be in: one for Chinese, Japanese and Korean ones, one for the rest. `None` leaves them in theirs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LetterFonts {
    pub cjk: Option<FontSource>,
    pub other: Option<FontSource>,
}

impl LetterFonts {
    /// All letters in `font`.
    pub fn all(font: FontSource) -> Self {
        LetterFonts { cjk: Some(font.clone()), other: Some(font) }
    }

    pub fn is_empty(&self) -> bool {
        self.cjk.is_none() && self.other.is_none()
    }

    fn of(&self, script: Script) -> Option<&FontSource> {
        match script {
            Script::Cjk => self.cjk.as_ref(),
            Script::Other => self.other.as_ref(),
        }
    }
}

/// Which of the two fonts of a text a letter is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::text) enum Script {
    Cjk,
    Other,
}

/// The script of `c`; `None` for what goes with the letters before it, such as a space or a dash.
fn script(c: char) -> Option<Script> {
    match u32::from(c) {
        0x1100..=0x11FF | 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF => {
            Some(Script::Cjk)
        }
        0x2010..=0x2027 | 0x2030..=0x205E | 0xB0 | 0xB7 | 0xD7 => None,
        _ if c.is_whitespace() => None,
        _ => Some(Script::Other),
    }
}

/// The scripts of `text`: where each stretch of one starts, by byte.
fn scripts(text: &str) -> Vec<(usize, Script)> {
    let first = text.chars().find_map(script).unwrap_or(Script::Other);
    let mut out = vec![(0, first)];
    for (at, c) in text.char_indices() {
        if let Some(own) = script(c).filter(|own| out.last().is_none_or(|(_, last)| last != own)) {
            out.push((at, own));
        }
    }
    out
}

/// The script of the letter at byte `at` of a text whose [`scripts`] these are.
fn script_at(scripts: &[(usize, Script)], at: usize) -> Script {
    scripts.partition_point(|(start, _)| *start <= at).checked_sub(1).and_then(|i| scripts.get(i)).map_or(Script::Other, |(_, script)| *script)
}

/// A font lent to a page: what its letters are set in there.
#[derive(Clone, Debug)]
pub(in crate::text) enum Given {
    /// A resource of the page, and what the font is.
    Resource {
        name: String,
        base_font: String,
        bold: bool,
        italic: bool,
    },
    Standard(Family),
}

/// The fonts of a change that `res`, the resources of its page, has now.
#[derive(Default)]
pub(in crate::text) struct Lent {
    fonts: Vec<(FontSource, Given)>,
    /// The scripts fonts of the page have no letters of, by where the font is among `fonts`.
    lacking: Vec<(usize, Script)>,
}

/// Whether the font `m` has letters of `script`: one of those in `text`, or a common one.
fn has_script(m: &Metrics, script: Script, text: &str) -> bool {
    let common = if script == Script::Cjk { "的一是不了在人有我他这中大国の가" } else { "aeinorst0123456789" };
    let own = text.chars().filter(|c| self::script(*c) == Some(script)).chain(common.chars());
    own.take(4000).any(|c| m.encode(c.encode_utf8(&mut [0; 4])).is_some())
}

impl Lent {
    /// Puts the fonts `ranges` of `text` ask for in `res` where it hasn't got them.
    pub(in crate::text) fn to(doc: &mut Document, res: &mut Dict, ranges: &[&RangeStyle], text: &str) -> Result<Self, EditError> {
        let mut lent = Lent::default();
        let wanted = ranges.iter().flat_map(|range| [&range.fonts.cjk, &range.fonts.other]).flatten();
        let mut fonts: Option<Dict> = None;
        for source in wanted {
            if lent.given(source).is_some() {
                continue;
            }
            if let FontSource::Standard(family) = source {
                lent.fonts.push((source.clone(), Given::Standard(*family)));
                continue;
            }
            let fonts = fonts.get_or_insert_with(|| res.get(b"Font").and_then(|f| doc.dict(f)).unwrap_or_default());
            let name = match source {
                FontSource::Document { font, name } => {
                    if !is_font(doc, font, name) {
                        return Err(EditError::Invalid(format!("the font {name} is not in the document any more")));
                    }
                    let own = fonts.iter().find(|(_, own)| *own == font).map(|(own, _)| String::from_utf8_lossy(own).into_owned());
                    own.unwrap_or_else(|| {
                        let name = unique_font_name(fonts, "FLent");
                        fonts.set(name.clone().into_bytes(), font.clone());
                        name
                    })
                }
                FontSource::File(bytes) => {
                    let face = halopdf_fonts::embedding::standalone_face(bytes, 0).map_err(EditError::Invalid)?;
                    halopdf_fonts::embedding::validate_document_input(&face).map_err(EditError::Invalid)?;
                    let (_, postscript) = halopdf_fonts::embedding::names(&face).map_err(EditError::Invalid)?;
                    halopdf_fonts::embedding::embed(doc, fonts, &face, &postscript).map_err(EditError::Invalid)?
                }
                FontSource::Page(name) => name.clone(),
                FontSource::Standard(_) => continue,
            };
            let font = fonts.get(name.as_bytes()).and_then(|f| doc.dict(f)).ok_or_else(|| EditError::Invalid("the font can't be read".into()))?;
            let m = Metrics::from_dict(doc, &font);
            if matches!(source, FontSource::Page(_)) {
                let lacking = [Script::Cjk, Script::Other].into_iter().filter(|script| !has_script(&m, *script, text));
                lent.lacking.extend(lacking.map(|script| (lent.fonts.len(), script)));
            }
            lent.fonts.push((source.clone(), Given::Resource { name, base_font: m.base_font.clone(), bold: m.bold, italic: m.italic }));
        }
        if let Some(fonts) = fonts {
            res.set(b"Font".to_vec(), Object::Dict(fonts));
        }
        Ok(lent)
    }

    fn given(&self, source: &FontSource) -> Option<&Given> {
        self.fonts.iter().find(|(own, _)| own == source).map(|(_, given)| given)
    }

    /// The bytes of `range` of `text` cut where another font of `fonts` begins, each piece by its start with what it is set
    /// in: nothing for letters that stay in their own.
    pub(in crate::text) fn pieces(&self, text: &str, range: &Range<usize>, fonts: &LetterFonts) -> Vec<(usize, Option<&Given>)> {
        let mut out: Vec<(usize, Option<&Given>)> = Vec::new();
        if fonts.is_empty() {
            return out;
        }
        let scripts = scripts(text);
        // The font a stretch is in, by where it is among the fonts lent; letters a file hasn't got are in none.
        let mut last: Option<Option<usize>> = None;
        for (at, c) in text.char_indices().skip_while(|(at, _)| *at < range.start).take_while(|(at, _)| *at < range.end) {
            if c.is_whitespace() && last.is_some() {
                continue;
            }
            let script = script_at(&scripts, at);
            let has = |at: &usize| match self.fonts.get(*at) {
                Some((FontSource::File(bytes), _)) => halopdf_fonts::embedding::covers(bytes, c.encode_utf8(&mut [0; 4])),
                _ => !self.lacking.contains(&(*at, script)),
            };
            let own = fonts.of(script).and_then(|source| self.fonts.iter().position(|(own, _)| own == source)).filter(has);
            if last != Some(own) {
                out.push((at, own.and_then(|own| self.fonts.get(own)).map(|(_, given)| given)));
                last = Some(own);
            }
        }
        out
    }
}

/// Whether `font` is a font of `doc` that is called `name`: what a reference names can have changed since it was taken.
fn is_font(doc: &Document, font: &Object, name: &str) -> bool {
    let named = |dict: &Dict| strip_subset_tag(&halopdf_fonts::pdf::base_font_name(doc, dict)) == name;
    doc.dict(font).is_some_and(|dict| dict.get(b"Subtype").is_some() && named(&dict))
}

/// How letters are to look, to give to others. What is `None` they keep.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextPaint {
    pub fonts: LetterFonts,
    /// In points.
    pub size: Option<f64>,
    /// The fill colour (RGB 0–1).
    pub color: Option<[f64; 3]>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strike: Option<bool>,
    /// The space between characters, in points.
    pub char_spacing: Option<f64>,
    /// The horizontal scaling, in percent.
    pub scale: Option<f64>,
    /// How the paragraph is set, when all of it was taken.
    pub paragraph: Option<ParagraphPaint>,
    /// It was picked, value by value, not taken from other text.
    pub picked: bool,
}

/// How a paragraph is set, to give to others.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ParagraphPaint {
    /// `None` when its rows don't tell.
    pub align: Option<Align>,
    /// As a multiple of the size; `None` for a paragraph of one row.
    pub line_spacing: Option<f64>,
    /// The space between two paragraphs, in points. It isn't taken from other text.
    pub spacing: Option<f64>,
}

/// How a paragraph of a page is set, and what there is of it to set.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ParagraphForm {
    /// `None` when its rows don't tell.
    pub align: Option<Align>,
    /// As a multiple of the size; `None` for a paragraph of one row.
    pub line_spacing: Option<f64>,
    pub rows: usize,
    /// How many paragraphs a reader sees in it, one after another.
    pub paragraphs: usize,
    /// The space between those beside the line spacing, in points; `None` when it isn't the same between all, or there is one.
    pub spacing: Option<f64>,
}

/// How paragraph `block` of `page` is set.
pub fn paragraph_form(doc: &Document, page: usize, block: usize) -> Result<ParagraphForm, EditError> {
    Ok(paragraph_forms(doc, page, &[block])?.pop().unwrap_or_default())
}

/// How each of the paragraphs `which` of `page` is set; the page is read once.
pub fn paragraph_forms(doc: &Document, page: usize, which: &[usize]) -> Result<Vec<ParagraphForm>, EditError> {
    let Some(first) = which.first() else { return Ok(Vec::new()) };
    let mut paragraph = Paragraph::read(doc, page, *first)?;
    let mut out = Vec::with_capacity(which.len());
    for at in which {
        paragraph.at = *at;
        out.push(form_of(doc, page, &paragraph)?);
    }
    Ok(out)
}

fn form_of(doc: &Document, page: usize, paragraph: &Paragraph) -> Result<ParagraphForm, EditError> {
    let set = set_out(doc, page, paragraph).unwrap_or_default();
    let Some(block) = paragraph.block() else { return Ok(ParagraphForm::default()) };
    let layout = Layout::of(block, &paragraph.lines, page_dict(doc, page)?.crop(doc));
    let starts: Vec<usize> =
        layout.map_or_else(Vec::new, |layout| (1..block.rows.len()).filter(|row| layout.starts_paragraph(block, *row)).collect());
    let step = source_row_step(block, &paragraph.lines, 0.0);
    let gaps = starts.iter().map(|row| existing_gap(block, &paragraph.lines, step, *row));
    let (low, high) = gaps.fold((f64::INFINITY, 0.0_f64), |(low, high), gap| (low.min(gap), high.max(gap)));
    let spacing = (high - low).abs() < 0.5;
    Ok(ParagraphForm {
        align: set.align,
        line_spacing: set.line_spacing,
        rows: block.rows.len(),
        paragraphs: 1 + starts.len(),
        spacing: spacing.then_some(low),
    })
}

/// What a change of format left out, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FormatNote {
    /// Letters are bold or italic in their own font, and no plain one of its family was found.
    StyleKept,
    /// The font is not in the document any more, so the letters kept theirs.
    FontGone,
    /// Text written from right to left, or turned, kept its font.
    FontKept,
    /// The paragraph kept its alignment and line spacing.
    ParagraphKept,
    /// No lines can be drawn along text on a scan.
    NoLinesOnScan,
    /// No lines can be drawn along added text.
    NoLinesOnAdded,
    /// Added text can't be in the font, and took the standard one that is the most like it.
    NearestFont,
}

/// What a change of format did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reformatted {
    /// Whether the page looks any other than before.
    pub changed: bool,
    pub substituted: Option<String>,
    pub notes: Vec<FormatNote>,
}

/// Where a change of format goes: paragraph `block` of `page`, whose text is `draft`, and the bytes of it that change.
#[derive(Clone, Copy, Debug)]
pub struct Place<'a> {
    pub page: usize,
    pub block: usize,
    pub draft: &'a str,
    pub range: &'a Range<usize>,
}

impl Place<'_> {
    /// Whether all letters of the paragraph change.
    fn is_whole(&self) -> bool {
        let outside = [self.draft.get(..self.range.start), self.draft.get(self.range.end..)];
        outside.into_iter().flatten().all(|text| text.trim().is_empty())
    }
}

/// The paragraph a change is for, as the page has it.
struct Paragraph {
    lines: Vec<TextLine>,
    blocks: Vec<TextBlock>,
    at: usize,
}

impl Paragraph {
    fn read(doc: &Document, page: usize, at: usize) -> Result<Self, EditError> {
        let lines = text_lines(doc, page)?;
        let blocks = group_blocks(&lines);
        if at >= blocks.len() {
            return Err(EditError::Invalid(format!("page {} has no paragraph {}", page + 1, at + 1)));
        }
        Ok(Paragraph { lines, blocks, at })
    }

    fn block(&self) -> Option<&TextBlock> {
        self.blocks.get(self.at)
    }
}

fn letters(text: &str) -> usize {
    text.chars().filter(|c| !c.is_whitespace()).count()
}

/// The runs of `range` of the paragraph's text, which `draft` is now, each with the line of the page it is set like.
fn runs<'a>(block: &TextBlock, lines: &'a [TextLine], draft: &str, range: &Range<usize>) -> Vec<(Range<usize>, &'a TextLine)> {
    let cut = |(span, line): (Range<usize>, usize)| {
        let own = span.start.max(range.start)..span.end.min(range.end);
        Some((own, lines.get(line)?)).filter(|(own, _)| own.start < own.end)
    };
    block.edited_spans(draft).into_iter().filter_map(cut).collect()
}

/// The size a run shows: that of the phrase for a scan, whose words each have their own guess.
fn size_of(block: &TextBlock, line: &TextLine) -> f64 {
    block.phrase_size().unwrap_or(line.size)
}

fn char_spacing_of(line: &TextLine) -> f64 {
    line.origin.state.char_spacing * line.origin.k
}

fn scale_of(line: &TextLine) -> f64 {
    line.origin.state.scale * 100.0
}

fn same_color(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.002)
}

/// The font `line` is in, as `page` has it. A scan's letters have none: what shows is the picture.
fn font_of(doc: &Document, page: usize, line: &TextLine) -> Option<FontSource> {
    let resources = page_dict(doc, page).ok()?.dict.get(b"Resources").and_then(|r| doc.dict(r))?;
    let font = resources.get(b"Font").and_then(|f| doc.dict(f))?.get(line.font.as_bytes())?.clone();
    let name = strip_subset_tag(&line.base_font).to_owned();
    is_font(doc, &font, &name).then_some(FontSource::Document { font, name })
}

/// How the letters at `place` are set, to give to others: as the first of them is, and at a caret (an empty range) as the
/// letter before it. All of a paragraph gives how it is set too.
pub fn text_paint(doc: &Document, place: Place<'_>) -> Result<TextPaint, EditError> {
    let paragraph = Paragraph::read(doc, place.page, place.block)?;
    let Some(block) = paragraph.block() else { return Ok(TextPaint::default()) };
    let (lines, draft, range) = (&paragraph.lines, place.draft, place.range);
    let inked = |(_, c): &(usize, char)| !c.is_whitespace();
    let first = if range.is_empty() {
        let before = draft.char_indices().take_while(|(at, _)| *at < range.start).filter(inked).last();
        before.or_else(|| draft.char_indices().skip_while(|(at, _)| *at < range.start).find(inked))
    } else {
        draft.char_indices().skip_while(|(at, _)| *at < range.start).take_while(|(at, _)| *at < range.end).find(inked)
    };
    let Some((at, c)) = first else { return Ok(TextPaint::default()) };
    let format = block.format_of(lines, draft, at..at + c.len_utf8());
    let whole = !range.is_empty() && place.is_whole();
    let set_out = whole.then(|| set_out(doc, place.page, &paragraph)).flatten();
    if block.invisible {
        return Ok(TextPaint { size: format.size, paragraph: set_out, ..TextPaint::default() });
    }
    Ok(TextPaint {
        fonts: fonts_near(doc, place.page, (block, lines, draft), at),
        size: format.size,
        color: format.color,
        bold: format.bold,
        italic: format.italic,
        underline: format.underline,
        strike: format.strike,
        char_spacing: format.char_spacing,
        scale: format.scale,
        paragraph: set_out,
        picked: false,
    })
}

/// The fonts of the letters of each script nearest to byte `at` of the paragraph's text, those after it first.
fn fonts_near(doc: &Document, page: usize, (block, lines, draft): (&TextBlock, &[TextLine], &str), at: usize) -> LetterFonts {
    let runs = runs(block, lines, draft, &(0..draft.len()));
    let (before, after): (Vec<_>, Vec<_>) = draft.char_indices().filter_map(|(at, c)| Some((at, script(c)?))).partition(|(own, _)| *own < at);
    let font = |wanted: Script| {
        let near = after.iter().chain(before.iter().rev()).find(|(_, script)| *script == wanted)?.0;
        let line = runs.iter().find(|(span, _)| span.contains(&near))?.1;
        font_of(doc, page, line)
    };
    LetterFonts { cjk: font(Script::Cjk), other: font(Script::Other) }
}

/// The boxes of a paragraph's rows.
fn rows_of(block: &TextBlock, lines: &[TextLine]) -> Vec<[f64; 4]> {
    block.rows.iter().filter_map(|row| row.iter().filter_map(|i| lines.get(*i)).map(|l| l.rect).reduce(super::union)).collect()
}

/// How the paragraph is set on its page.
fn set_out(doc: &Document, page: usize, paragraph: &Paragraph) -> Option<ParagraphPaint> {
    let (block, lines) = (paragraph.block()?, &paragraph.lines);
    let first = block.lines.first().and_then(|i| lines.get(*i)).filter(|line| line.upright())?;
    let crop = page_dict(doc, page).ok()?.crop(doc);
    let rows = rows_of(block, lines);
    let align = if is_centred(block, lines, (crop[0] + crop[2]) / 2.0, first.size) {
        Some(Align::Center)
    } else if rows.len() == 1 {
        // Where the rest of the text starts.
        let others = paragraph.blocks.iter().enumerate().filter(|(at, _)| *at != paragraph.at).map(|(_, other)| other.rect[0]);
        others.into_iter().any(|left| (left - block.rect[0]).abs() < first.size * 0.5).then_some(Align::Left)
    } else {
        let stretched = || Layout::of(block, lines, crop).is_some_and(|layout| layout.stretched(block, lines, crop));
        Some(match edges(&rows, first.size) {
            Align::Left if stretched() => Align::Justify,
            own => own,
        })
    };
    let line_spacing =
        (rows.len() > 1).then(|| source_row_step(block, lines, 0.0) / first.size).filter(|times| times.is_finite() && (0.5..=5.0).contains(times));
    Some(ParagraphPaint { align, line_spacing, spacing: None })
}

/// The alignment that the edges of `rows`, of letters of `size`, tell.
fn edges(rows: &[[f64; 4]], size: f64) -> Align {
    let apart = |ends: &mut dyn Iterator<Item = f64>| {
        let (low, high) = ends.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), at| (low.min(at), high.max(at)));
        high - low
    };
    // The first row may be set in, and the last one ends where the text does.
    let lefts = apart(&mut rows.iter().skip(1).map(|r| r[0]));
    let full = rows.split_last().map_or(rows, |(_, full)| full);
    let rights = apart(&mut full.iter().map(|r| r[2]));
    let all_rights = apart(&mut rows.iter().map(|r| r[2]));
    if full.len() > 1 && rights < (size * 0.06).max(0.6) && lefts < size * 0.5 {
        Align::Justify
    } else if all_rights < size * 0.1 && apart(&mut rows.iter().map(|r| r[0])) > size * 0.5 {
        Align::Right
    } else {
        Align::Left
    }
}

/// What of `goal` the runs of `range` haven't got, as ranges to change.
fn differences(
    block: &TextBlock,
    lines: &[TextLine],
    (draft, range): (&str, &Range<usize>),
    goal: &TextPaint,
    fix: impl Fn(&TextLine, &mut RangeStyle),
) -> Vec<RangeStyle> {
    let format = block.format_of(lines, draft, range.clone());
    let line_along = |has: Option<bool>, wanted: Option<bool>| wanted.filter(|wanted| has != Some(*wanted));
    let (underline, strike) = (line_along(format.underline, goal.underline), line_along(format.strike, goal.strike));
    let scripts = scripts(draft);
    let mut out: Vec<RangeStyle> = Vec::new();
    for (span, line) in runs(block, lines, draft, range) {
        // The scripts of the letters that are there, for the font each needs.
        let text = draft.get(span.clone()).unwrap_or_default();
        let has = |wanted: Script| text.char_indices().any(|(at, c)| !c.is_whitespace() && script_at(&scripts, span.start + at) == wanted);
        let other_font = |font: &Option<FontSource>, script: Script| {
            let same = |font: &FontSource| match font {
                FontSource::Document { name, .. } => same_base_font(&line.base_font, name),
                FontSource::File(_) | FontSource::Standard(_) | FontSource::Page(_) => false,
            };
            font.clone().filter(|font| !same(font) && has(script))
        };
        let fonts = LetterFonts { cjk: other_font(&goal.fonts.cjk, Script::Cjk), other: other_font(&goal.fonts.other, Script::Other) };
        let shown = |wanted: Option<f64>, has: f64, near: f64| wanted.filter(|wanted| (wanted - has).abs() > near);
        let mut style = RangeStyle {
            range: span,
            bold: goal.bold.filter(|bold| *bold != line.bold),
            italic: goal.italic.filter(|italic| *italic != line.italic),
            size: shown(goal.size, size_of(block, line), 0.051),
            color: goal.color.filter(|color| !same_color(*color, line.color)),
            char_spacing: shown(goal.char_spacing, char_spacing_of(line), 0.0051),
            scale: shown(goal.scale, scale_of(line), 1.01),
            fonts,
            underline,
            strike,
            ..RangeStyle::default()
        };
        fix(line, &mut style);
        if style.is_plain() {
            continue;
        }
        match out.last_mut().filter(|last| last.range.end == style.range.start && RangeStyle { range: last.range.clone(), ..style.clone() } == **last)
        {
            Some(last) => last.range.end = style.range.end,
            None => out.push(style),
        }
    }
    if out.len() <= MOST_RANGES {
        return out;
    }
    // Too many to tell one by one: all of them get all of it.
    let paint = goal.clone();
    vec![RangeStyle {
        range: range.clone(),
        fonts: paint.fonts,
        size: paint.size,
        color: paint.color,
        bold: paint.bold,
        italic: paint.italic,
        underline,
        strike,
        char_spacing: paint.char_spacing,
        scale: paint.scale,
        ..RangeStyle::default()
    }]
}

/// Whether the paragraph can only be changed as a whole, and in its font: text that is turned or goes from right to left.
fn only_whole(block: &TextBlock, lines: &[TextLine], draft: &str) -> bool {
    draft.chars().any(crate::bidi::is_hebrew) || !block.lines.iter().filter_map(|i| lines.get(*i)).all(TextLine::upright)
}

/// What of `paint` the paragraph `block` can take, and what it can't.
fn fitting(doc: &Document, block: &TextBlock, paint: &TextPaint) -> (TextPaint, Vec<FormatNote>) {
    let (mut paint, mut notes) = (paint.clone(), Vec::new());
    for font in [&mut paint.fonts.cjk, &mut paint.fonts.other] {
        if matches!(font, Some(FontSource::Document { font, name }) if !is_font(doc, font, name)) {
            *font = None;
            note(&mut notes, FormatNote::FontGone);
        }
    }
    if block.invisible {
        if paint.underline == Some(true) || paint.strike == Some(true) {
            note(&mut notes, FormatNote::NoLinesOnScan);
        }
        (paint.underline, paint.strike) = (None, None);
    }
    (paint, notes)
}

/// The change of letters that gives those at `place` the format `paint`, on top of `base`.
fn painted_style(paragraph: &Paragraph, block: &TextBlock, place: Place<'_>, paint: &TextPaint, base: &BlockStyle) -> BlockStyle {
    if only_whole(block, &paragraph.lines, place.draft) && place.is_whole() {
        return whole_style(block, &paragraph.lines, paint, base.clone());
    }
    BlockStyle { ranges: differences(block, &paragraph.lines, (place.draft, place.range), paint, |_, _| ()), ..base.clone() }
}

/// Whether [`paint_text`] would change the page, and what it would leave out.
pub fn paints(doc: &Document, place: Place<'_>, paint: &TextPaint) -> Result<(bool, Vec<FormatNote>), EditError> {
    let paragraph = Paragraph::read(doc, place.page, place.block)?;
    let Some(block) = paragraph.block() else { return Ok((false, Vec::new())) };
    let (paint, notes) = fitting(doc, block, paint);
    if place.draft != block.editor_text || !painted_style(&paragraph, block, place, &paint, &BlockStyle::default()).is_default() {
        return Ok((true, notes));
    }
    if aligned_alone(place, &paint).is_some() && !block.invisible {
        return Ok((true, notes));
    }
    let own = paint.paragraph.filter(|_| place.is_whole() && !block.invisible).zip(set_out(doc, place.page, &paragraph));
    Ok((own.is_some_and(|(wanted, own)| !arrangement((wanted, paint.picked), own).is_default()), notes))
}

/// The alignment that was picked for the paragraphs that `place`, a part of those edited together, is in.
fn aligned_alone(place: Place<'_>, paint: &TextPaint) -> Option<Align> {
    paint.paragraph.filter(|_| paint.picked && !place.is_whole() && !place.range.is_empty())?.align
}

/// Aligns the paragraphs of `page` that letter `ahead` of it and the `count - 1` after that are in, between the sides of the box
/// they are edited in. The others in it stay as they are. `None` when these can't be told apart from them.
fn align_some(doc: &mut Document, page: usize, (ahead, count): (usize, usize), align: Align) -> Option<()> {
    let lines = text_lines(doc, page).ok()?;
    let blocks = group_blocks(&lines);
    let mut before = 0;
    let (block, skipped) = blocks.iter().find_map(|block| {
        let (first, own) = (ahead.checked_sub(before), letters(&block.editor_text));
        before += own;
        first.filter(|first| *first < own).map(|first| (block, first))
    })?;
    let text = &block.editor_text;
    let inked: Vec<usize> = text.char_indices().filter(|(_, c)| !c.is_whitespace()).map(|(at, _)| at).collect();
    let (first, last) = (*inked.get(skipped)?, *inked.get((skipped + count).min(inked.len()).checked_sub(1)?)?);
    let row = |at: usize| text.get(..at).map_or(0, |text| text.matches('\n').count());
    let rows = row(block.paragraph_in(text, first).start)..=row(block.paragraph_in(text, last).end);
    // Read alone, the rows are a paragraph of their own.
    let own: Vec<TextLine> = block.rows.get(rows)?.iter().flatten().filter_map(|i| lines.get(*i)).cloned().collect();
    let alone = group_blocks(&own);
    let [one] = alone.as_slice() else { return None };
    let [left, _, right, _] = block.rect;
    let style = BlockStyle { align: Some(align), width: Some(right - left), offset: Some([left - one.rect[0], 0.0]), ..BlockStyle::default() };
    let text = one.editor_text.clone();
    let mut trial = doc.clone();
    rewrite_block_from(&mut trial, page, own, 0, Some(&text), &style, MAX_TYPE3_GLYPHS).ok()?;
    *doc = trial;
    Some(())
}

/// Gives the letters at `place` the format `paint`, and their paragraph how it is set when all of it is painted and `paint`
/// says so; an alignment that was picked for a part is for the paragraphs that part is in. `base` is what else the paragraph is written with ([`BlockStyle::cover`]).
pub fn paint_text(doc: &mut Document, place: Place<'_>, paint: &TextPaint, base: &BlockStyle) -> Result<Reformatted, EditError> {
    let Place { page, block: at, draft, .. } = place;
    let paragraph = Paragraph::read(doc, page, at)?;
    let Some(block) = paragraph.block() else { return Ok(Reformatted::default()) };
    let (paint, notes) = fitting(doc, block, paint);
    let mut out = Reformatted { notes, ..Reformatted::default() };
    let style = painted_style(&paragraph, block, place, &paint, base);
    if style.ranges.is_empty() && !paint.fonts.is_empty() && only_whole(block, &paragraph.lines, draft) {
        note(&mut out.notes, FormatNote::FontKept);
    }
    let (ahead, count) = (paragraph.blocks.iter().take(at).map(|b| letters(&b.editor_text)).sum(), letters(draft));
    if draft != block.editor_text || style != *base {
        let edit = rewrite_block(doc, page, at, Some(draft), &style)?;
        take(&mut out, edit);
    } else if block.invisible {
        // Its letters would come out over the scan.
        return Ok(out);
    }
    if let Some(align) = aligned_alone(place, &paint) {
        let before = |at: usize| letters(draft.get(..at).unwrap_or_default());
        let (from, to) = (before(place.range.start), before(place.range.end));
        match align_some(doc, page, (ahead + from, to - from), align) {
            Some(()) => out.changed = true,
            None => note(&mut out.notes, FormatNote::ParagraphKept),
        }
        return Ok(out);
    }
    match paint.paragraph.filter(|_| place.is_whole()).map(|wanted| arrange(doc, page, (ahead, count), (wanted, paint.picked))) {
        Some(Some(arranged)) => out.changed |= arranged,
        Some(None) => note(&mut out.notes, FormatNote::ParagraphKept),
        None => {}
    }
    Ok(out)
}

/// The format of the added text `text` of `page`, to give to others.
pub fn added_paint(doc: &Document, page: usize, text: &AddedText) -> TextPaint {
    let own = text.font_resource.as_ref().and_then(|resource| {
        let resources = page_dict(doc, page).ok()?.dict.get(b"Resources").and_then(|r| doc.dict(r))?;
        let font = resources.get(b"Font").and_then(|f| doc.dict(f))?.get(resource.as_bytes())?.clone();
        let name = strip_subset_tag(&halopdf_fonts::pdf::base_font_name(doc, &doc.dict(&font)?)).to_owned();
        Some(FontSource::Document { font, name })
    });
    // A document font has its own style.
    let styled = own.is_none();
    let fonts = own.map_or_else(|| LetterFonts { cjk: None, other: Some(FontSource::Standard(text.family)) }, LetterFonts::all);
    TextPaint {
        fonts,
        size: Some(text.size),
        color: Some(text.color),
        bold: styled.then_some(text.bold),
        italic: styled.then_some(text.italic),
        char_spacing: Some(text.char_spacing),
        paragraph: Some(ParagraphPaint { align: Some(text.align), ..ParagraphPaint::default() }),
        ..TextPaint::default()
    }
}

/// The added text `text` of `page` with the format `paint`, and what it can't take of it. It has one format for all letters.
pub fn painted_added(doc: &Document, page: usize, text: &AddedText, paint: &TextPaint) -> (AddedText, Vec<FormatNote>) {
    let (mut out, mut notes) = (text.clone(), Vec::new());
    let first = text.text.chars().find_map(script).unwrap_or(Script::Other);
    match paint.fonts.of(first) {
        Some(FontSource::Standard(family)) => (out.family, out.font_resource) = (*family, None),
        Some(FontSource::Document { font, name }) => {
            let fonts = page_dict(doc, page).ok().and_then(|p| p.dict.get(b"Resources").and_then(|r| doc.dict(r)));
            let fonts = fonts.and_then(|r| r.get(b"Font").and_then(|f| doc.dict(f))).unwrap_or_default();
            let shows = |font: &Object| {
                let metrics = doc.dict(font).map(|font| Metrics::from_dict(doc, &font));
                metrics
                    .is_some_and(|m| text.text.chars().filter(|c| !matches!(c, '\n' | '\r')).all(|c| m.encode(c.encode_utf8(&mut [0; 4])).is_some()))
            };
            let resource = fonts.iter().find(|(_, own)| *own == font).filter(|_| is_font(doc, font, name) && shows(font));
            if let Some((resource, _)) = resource {
                out.font_resource = Some(String::from_utf8_lossy(resource).into_owned());
                (out.bold, out.italic) = (false, false);
            } else {
                (out.family, out.font_resource) = (super::fallback::source_family(name), None);
                note(&mut notes, FormatNote::NearestFont);
            }
        }
        Some(FontSource::File(_) | FontSource::Page(_)) | None => {}
    }
    out.size = paint.size.unwrap_or(out.size);
    if let Some(color) = paint.color {
        out.set_color(color);
    }
    if out.font_resource.is_none() {
        out.bold = paint.bold.unwrap_or(out.bold);
        out.italic = paint.italic.unwrap_or(out.italic);
    }
    out.char_spacing = paint.char_spacing.unwrap_or(out.char_spacing);
    if let Some(align) = paint.paragraph.and_then(|paragraph| paragraph.align) {
        out.align = align;
        out.aligns.clear();
    }
    if paint.underline == Some(true) || paint.strike == Some(true) {
        note(&mut notes, FormatNote::NoLinesOnAdded);
    }
    (out, notes)
}

fn note(notes: &mut Vec<FormatNote>, what: FormatNote) {
    if !notes.contains(&what) {
        notes.push(what);
    }
}

fn take(out: &mut Reformatted, edit: LineEdit) {
    out.changed = true;
    out.substituted = edit.substituted;
    if edit.style_kept {
        note(&mut out.notes, FormatNote::StyleKept);
    }
}

/// `paint` for a paragraph that is written in one style, but for the font.
fn whole_style(block: &TextBlock, lines: &[TextLine], paint: &TextPaint, base: BlockStyle) -> BlockStyle {
    let own = block.format_of(lines, &block.editor_text, 0..block.editor_text.len());
    let turned = |wanted: Option<bool>, has: Option<bool>| wanted.filter(|wanted| has != Some(*wanted));
    let moved = |wanted: Option<f64>, has: Option<f64>, near: f64| wanted.filter(|wanted| has.is_none_or(|has| (wanted - has).abs() > near));
    BlockStyle {
        size: moved(paint.size, own.size, 0.051),
        color: paint.color.filter(|color| own.color.is_none_or(|own| !same_color(*color, own))),
        bold: turned(paint.bold, own.bold),
        italic: turned(paint.italic, own.italic),
        underline: turned(paint.underline, own.underline),
        strike: turned(paint.strike, own.strike),
        char_spacing: moved(paint.char_spacing, own.char_spacing, 0.0051),
        scale: moved(paint.scale, own.scale, 1.01),
        ..base
    }
}

/// What to ask for so that a paragraph set as `own` is set as `wanted`, which was `picked` or else taken from other text.
fn arrangement((wanted, picked): (ParagraphPaint, bool), own: ParagraphPaint) -> BlockStyle {
    let align = wanted.align.filter(|align| match (*align, own.align) {
        (wanted, own) if picked => own != Some(wanted),
        // A row alone starts where it stands, and may be of a paragraph that would be justified.
        (Align::Left, None) => false,
        (Align::Left, Some(Align::Justify)) => wanted.line_spacing.is_some(),
        (wanted, own) => own != Some(wanted),
    });
    let near = |a: f64, b: f64| (a - b).abs() < 0.03;
    let line_spacing = wanted.line_spacing.filter(|wanted| own.line_spacing.is_some_and(|own| !near(*wanted, own)));
    BlockStyle { align, line_spacing, paragraph_spacing: wanted.spacing, ..BlockStyle::default() }
}

/// Sets the paragraph of `page` that has letter `ahead` of it and the `count - 1` after that as `wanted`. Whether that changed
/// it; `None` when it can't be, and the page is as it was.
fn arrange(doc: &mut Document, page: usize, (ahead, count): (usize, usize), wanted: (ParagraphPaint, bool)) -> Option<bool> {
    let blocks = text_blocks(doc, page).ok()?;
    let mut before = 0;
    let found = blocks.iter().position(|block| {
        let own = letters(&block.editor_text);
        before += own;
        own > 0 && before > ahead
    });
    let at = found.filter(|at| blocks.get(*at).is_some_and(|block| letters(&block.editor_text) >= count))?;
    let paragraph = Paragraph::read(doc, page, at).ok()?;
    let block = paragraph.block()?;
    let style = arrangement(wanted, set_out(doc, page, &paragraph)?);
    if style.is_default() {
        return Some(false);
    }
    let mut trial = doc.clone();
    rewrite_block(&mut trial, page, at, Some(&block.editor_text), &style).ok()?;
    *doc = trial;
    Some(true)
}

/// How the letters of a paragraph look without a format of their own: in the font and the size most of them have.
struct Plain {
    goal: TextPaint,
    /// The families most letters of each script are in, which has no plain font on the page when the font given isn't one.
    cjk: String,
    other: String,
}

impl Plain {
    fn of(doc: &Document, page: usize, block: &TextBlock, lines: &[TextLine], draft: &str) -> Self {
        let runs = runs(block, lines, draft, &(0..draft.len()));
        let scripts = scripts(draft);
        // How many letters of a script are in each run.
        let counted = |script: Option<Script>| {
            let mut out = Vec::new();
            for (span, line) in &runs {
                let text = draft.get(span.clone()).unwrap_or_default();
                let own = |(at, c): &(usize, char)| !c.is_whitespace() && script.is_none_or(|s| script_at(&scripts, span.start + at) == s);
                let count = text.char_indices().filter(own).count();
                if count > 0 {
                    out.push((count, *line));
                }
            }
            out
        };
        let all = counted(None);
        let size = most(all.iter().map(|(count, line)| (((size_of(block, line) * 10.0).round() as i64), *count)));
        let (cjk, cjk_family) = plain_font(doc, page, &counted(Some(Script::Cjk)));
        let (other, other_family) = plain_font(doc, page, &counted(Some(Script::Other)));
        let own = all.iter().map(|(count, line)| (line.color, *count));
        let of_page = lines.iter().filter(|line| line.origin.state.render_mode != 3).map(|line| (line.color, letters(&line.text)));
        let goal = TextPaint {
            fonts: LetterFonts { cjk, other },
            size: size.map(|size| size as f64 / 10.0),
            color: Some(plain_color(own, of_page)),
            bold: Some(false),
            italic: Some(false),
            underline: Some(false),
            strike: Some(false),
            char_spacing: Some(0.0),
            scale: Some(100.0),
            ..TextPaint::default()
        };
        Plain { goal, cjk: cjk_family, other: other_family }
    }

    /// What clearing changes in `range` of `draft`.
    fn ranges(&self, block: &TextBlock, lines: &[TextLine], draft: &str, range: &Range<usize>) -> Vec<RangeStyle> {
        differences(block, lines, (draft, range), &self.goal, |line, style| {
            // A letter keeps the font it is in when that is of the family most are in: only its weight and slant go.
            let family = family_key(&line.base_font);
            for (font, most) in [(&mut style.fonts.cjk, &self.cjk), (&mut style.fonts.other, &self.other)] {
                if family == *most && !line.bold && !line.italic {
                    *font = None;
                }
            }
            style.on_row = line.rise().abs() > 0.01;
            // What says nothing else is not to be written again for that alone.
            style.own_family = !RangeStyle { own_family: false, ..style.clone() }.is_plain();
        })
    }
}

/// The value that weighs the most; of two as heavy, the first.
fn most<T: Ord>(all: impl Iterator<Item = (T, usize)>) -> Option<T> {
    let mut by: BTreeMap<T, (usize, usize)> = BTreeMap::new();
    for (at, (value, weight)) in all.enumerate() {
        by.entry(value).or_insert((0, at)).0 += weight;
    }
    by.into_iter().max_by_key(|(_, (weight, at))| (*weight, std::cmp::Reverse(*at))).map(|(value, _)| value)
}

/// The font most of the letters in `runs` are in: a plain one of that family if the paragraph has one. And the family.
fn plain_font(doc: &Document, page: usize, runs: &[(usize, &TextLine)]) -> (Option<FontSource>, String) {
    let Some(family) = most(runs.iter().map(|(count, line)| (family_key(&line.base_font), *count))) else { return (None, String::new()) };
    let own = || runs.iter().filter(|(_, line)| family_key(&line.base_font) == family);
    // Letters an outline makes bold are in a plain font.
    let plain = |line: &TextLine| (!line.bold || line.thickened()) && (!line.italic || line.leaning().is_some());
    let name = |plain_only: bool| most(own().filter(|(_, line)| !plain_only || plain(line)).map(|(count, line)| (line.font.clone(), *count)));
    let font = name(true).or_else(|| name(false));
    let line = font.and_then(|font| own().find(|(_, line)| line.font == font));
    (line.and_then(|(_, line)| font_of(doc, page, line)), family)
}

/// The colour text without a colour of its own has: the paragraph's or else the page's most common one, when it is a black, a
/// dark gray, or a white that is meant for a dark ground; or else black.
fn plain_color(own: impl Iterator<Item = ([f64; 3], usize)>, of_page: impl Iterator<Item = ([f64; 3], usize)>) -> [f64; 3] {
    let byte = |color: [f64; 3]| color.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    let most_common = |all: &mut dyn Iterator<Item = ([f64; 3], usize)>| {
        let all: Vec<([f64; 3], usize)> = all.collect();
        let color = most(all.iter().map(|(color, count)| (byte(*color), *count)))?;
        all.into_iter().map(|(own, _)| own).find(|own| byte(*own) == color)
    };
    let plain = |color: &[f64; 3]| {
        let (low, high) = color.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), v| (low.min(*v), high.max(*v)));
        high - low < 0.06 && (high < 0.42 || low > 0.9)
    };
    let (mut own, mut of_page) = (own, of_page);
    most_common(&mut own).filter(plain).or_else(|| most_common(&mut of_page).filter(plain)).unwrap_or_default()
}

/// The change that takes the format off the letters at `place`.
fn cleared_style(doc: &Document, paragraph: &Paragraph, block: &TextBlock, place: Place<'_>) -> BlockStyle {
    let Place { page, draft, range, .. } = place;
    let plain = Plain::of(doc, page, block, &paragraph.lines, draft);
    if only_whole(block, &paragraph.lines, draft) && place.is_whole() {
        return whole_style(block, &paragraph.lines, &plain.goal, BlockStyle::default());
    }
    BlockStyle { ranges: plain.ranges(block, &paragraph.lines, draft, range), ..BlockStyle::default() }
}

/// Whether [`clear_format`] would change the page.
pub fn clears(doc: &Document, place: Place<'_>) -> Result<bool, EditError> {
    let paragraph = Paragraph::read(doc, place.page, place.block)?;
    let Some(block) = paragraph.block().filter(|block| !block.invisible) else { return Ok(false) };
    Ok(place.draft != block.editor_text || !cleared_style(doc, &paragraph, block, place).is_default())
}

/// Takes the format off the letters at `place`: bold, italic, lines along them, colour, spacing and scale go, and the font and
/// the size become those most letters of the paragraph have. Letters whose own font is bold take the plain one of its family,
/// and stay as they are when there is none ([`FormatNote::StyleKept`]).
pub fn clear_format(doc: &mut Document, place: Place<'_>) -> Result<Reformatted, EditError> {
    let Place { page, block: at, draft, .. } = place;
    let paragraph = Paragraph::read(doc, page, at)?;
    let mut out = Reformatted::default();
    let Some(block) = paragraph.block().filter(|block| !block.invisible) else { return Ok(out) };
    let style = cleared_style(doc, &paragraph, block, place);
    if draft == block.editor_text && style.is_default() {
        return Ok(out);
    }
    let mut trial = doc.clone();
    take(&mut out, rewrite_block(&mut trial, page, at, Some(draft), &style)?);
    // Letters that keep their own bold may have had nothing else to lose.
    out.changed = !out.notes.contains(&FormatNote::StyleKept) || looks(&text_lines(&trial, page)?) != looks(&paragraph.lines);
    if out.changed {
        *doc = trial;
    }
    Ok(out)
}

/// How a letter looks: the letter, its font, its size, colour, spacing and scale, its weight and slant, and the lines along it.
type Look = (char, String, [i64; 6], [bool; 2], super::Decor);

/// How each letter of a page looks.
fn looks(lines: &[TextLine]) -> Vec<Look> {
    let look = |line: &TextLine| {
        let round = |v: f64| (v * 100.0).round() as i64;
        let [r, g, b] = line.color.map(round);
        let numbers = [round(line.size), r, g, b, round(char_spacing_of(line)), round(scale_of(line) / 100.0)];
        let (name, style) = (strip_subset_tag(&line.base_font).to_owned(), [line.bold, line.italic]);
        let decor = line.decor.clone();
        let own = move |(i, c): (usize, char)| (c, name.clone(), numbers, style, decor.get(i).copied().unwrap_or_default());
        line.text.chars().enumerate().filter(|(_, c)| !c.is_whitespace()).map(own).collect::<Vec<_>>()
    };
    lines.iter().flat_map(look).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_go_with_the_letters_before_them() {
        fn of(text: &str) -> Vec<(&str, bool)> {
            scripts(text).into_iter().map(|(at, script)| (&text[at..], script == Script::Cjk)).collect()
        }
        assert_eq!(
            of("用 Word 编辑—文档，2026"),
            [("用 Word 编辑—文档，2026", true), ("Word 编辑—文档，2026", false), ("编辑—文档，2026", true), ("2026", false)]
        );
        assert_eq!(of("— a"), [("— a", false)]);
        assert_eq!(of(""), [("", false)]);
    }

    #[test]
    fn rows_tell_how_they_are_aligned() {
        let rows = |ends: &[(f64, f64)]| ends.iter().map(|(left, right)| [*left, 0.0, *right, 10.0]).collect::<Vec<_>>();
        for (name, ends, align) in [
            ("even ends", vec![(94.0, 500.2), (70.0, 500.0), (70.0, 499.9), (70.0, 200.0)], Align::Justify),
            ("ragged", vec![(70.0, 480.0), (70.0, 500.0), (70.0, 200.0)], Align::Left),
            ("two rows say nothing of justifying", vec![(70.0, 500.0), (70.0, 200.0)], Align::Left),
            ("right", vec![(170.0, 500.0), (70.0, 500.0), (300.0, 500.0)], Align::Right),
        ] {
            assert_eq!(edges(&rows(&ends), 12.0), align, "{name}");
        }
    }

    #[test]
    fn plain_text_is_black_gray_or_white() {
        let (red, gray, white, pale) = ([0.8, 0.0, 0.0], [0.2; 3], [1.0; 3], [0.7; 3]);
        let of = |own: &[([f64; 3], usize)], page: &[([f64; 3], usize)]| plain_color(own.iter().copied(), page.iter().copied());
        assert_eq!(of(&[(red, 5), (gray, 9)], &[(red, 99)]), gray, "the paragraph's");
        assert_eq!(of(&[(red, 9)], &[(gray, 50), (red, 9)]), gray, "a red paragraph takes the page's");
        assert_eq!(of(&[(red, 9)], &[(red, 9)]), [0.0; 3], "black where all is red");
        assert_eq!(of(&[(white, 9)], &[([0.0; 3], 90)]), white, "white text stands on a dark ground");
        assert_eq!(of(&[(pale, 9)], &[(gray, 90)]), gray);
    }
}
