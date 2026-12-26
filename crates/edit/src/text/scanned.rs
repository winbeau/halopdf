//! The text of a scanned page: invisible words (an OCR layer) over a picture. An edit changes the
//! words here, and lays a picture of the changed words over the scan.

use std::collections::{BTreeSet, HashMap};

use halopdf_geom::Tilted;

use super::interp::{Carry, interpret};
use super::lines::{content_streams, joined, page_dict, rewritten_contents, show_side_effects, splice, text_lines, word_lines};
use super::regions::{self, Anchor, group_blocks};
use super::scan_patches::{self, Patch};
use super::{Document, EditError, Matrix, Object, Op, TextLine, coincident_ops, reopen_text_object};
use crate::Dict;

/// One word of an OCR layer.
#[derive(Clone, Debug, PartialEq)]
pub struct OcrWord {
    pub text: String,
    /// Its box in user space.
    pub rect: [f64; 4],
    /// Its own box in user space, which lies as it reads; `rect` is upright around it.
    pub at: Tilted,
    /// The way it reads, as a unit vector in user space.
    pub direction: [f64; 2],
    /// The paragraph's text has no space between the word before it in its row and this one.
    pub joined: bool,
}

/// How the row of paragraph `block` of `page` is held when its text gets longer or shorter, if the rows near it tell. `slope`: how
/// much the lines of the page fall, down to across.
pub fn scanned_anchor(doc: &Document, page: usize, block: usize, slope: f64) -> Result<Option<Anchor>, EditError> {
    let lines = text_lines(doc, page)?;
    let blocks = group_blocks(&lines);
    let Some(block) = blocks.get(block).filter(|b| b.invisible) else { return Ok(None) };
    let own = block.lines.first().and_then(|i| lines.get(*i));
    let Some(own) = own.filter(|own| !own.upright()) else { return Ok(regions::scanned_anchor(&lines, block, slope)) };
    // Rows that run another way are looked at with the page turned so that they are level. What doesn't run as they do
    // stays as it is, and so isn't.
    let way = own.direction();
    let turned: Vec<TextLine> = lines.iter().map(|line| line.turned_level(way)).collect();
    Ok(regions::scanned_anchor(&turned, block, 0.0))
}

/// How far apart the directions of rows of one text may be (the sine of the angle).
const SAME_WAY: f64 = 0.035;

impl TextLine {
    /// The line on a page turned so that text running `way` is level, when it does; else as it is.
    fn turned_level(&self, way: (f64, f64)) -> TextLine {
        let own = self.direction();
        let mut line = self.clone();
        if own.0 * way.0 + own.1 * way.1 < 0.0 || (own.1 * way.0 - own.0 * way.1).abs() > SAME_WAY {
            if line.upright() {
                // Level text isn't beside it in any column.
                line.origin.tm = Matrix(line.origin.tm).then(&Matrix([0.0, 1.0, -1.0, 0.0, 0.0, 0.0])).0;
            }
            return line;
        }
        let turned = |at: Tilted| {
            let to = |[x, y]: [f64; 2]| [x * way.0 + y * way.1, y * way.0 - x * way.1];
            let middle = to(at.centre());
            [middle[0] - 0.5 * at.size[0], middle[1] - 0.5 * at.size[1], middle[0] + 0.5 * at.size[0], middle[1] + 0.5 * at.size[1]]
        };
        line.ink = self.ink.iter().map(|ink| turned(self.boxed(*ink))).collect();
        line.rect = turned(self.tilted());
        line.origin.tm = Matrix(self.origin.tm).then(&Matrix(self.origin.ctm)).then(&Matrix([own.0, -own.1, own.1, own.0, 0.0, 0.0])).0;
        line.origin.ctm = Matrix::IDENTITY.0;
        line
    }

    /// The box of a word of the line, which lies as the line does, inside `around`, the upright box around it.
    fn boxed(&self, around: [f64; 4]) -> Tilted {
        let line = self.tilted();
        let [x, y] = line.along.map(f64::abs);
        let (wide, high) = (around[2] - around[0], around[3] - around[1]);
        // As high as the line; how long it is shows best on the side it runs along most.
        let long = if x >= y { (wide - line.size[1] * y) / x } else { (high - line.size[1] * x) / y };
        let middle = line.own([0.5 * (around[0] + around[2]), 0.5 * (around[1] + around[3])]);
        line.part([middle[0] - 0.5 * long, middle[1] - 0.5 * line.size[1], middle[0] + 0.5 * long, middle[1] + 0.5 * line.size[1]])
    }
}

/// The words of paragraph `block` of `page`, by row. `None` when the paragraph isn't invisible
/// text over a picture, or its words can't be told apart.
pub fn ocr_words(doc: &Document, page: usize, block: usize) -> Result<Option<Vec<Vec<OcrWord>>>, EditError> {
    let joined = text_lines(doc, page)?;
    let blocks = group_blocks(&joined);
    let Some(target) = blocks.get(block).filter(|b| b.invisible) else { return Ok(None) };
    let words = word_lines(doc, page)?;
    let mut rows = Vec::with_capacity(target.rows.len());
    for row in &target.rows {
        let ops: BTreeSet<usize> = row.iter().filter_map(|i| joined.get(*i)).flat_map(|line| line.ops.iter().copied()).collect();
        let mut found = Vec::new();
        for line in words.iter().filter(|line| line.ops.first().is_some_and(|op| ops.contains(op))) {
            if line.visual_order || line.text.chars().any(crate::bidi::is_rtl) {
                return Ok(None);
            }
            found.extend(split(line));
        }
        let way = found.first().map_or([1.0, 0.0], |w: &OcrWord| w.at.along);
        found.sort_by(|a, b| {
            let along = |w: &OcrWord| w.at.origin[0] * way[0] + w.at.origin[1] * way[1];
            along(a).total_cmp(&along(b))
        });
        rows.push(found);
    }
    // Words set close together read as one: what counts is that the letters are the paragraph's.
    let mut rest = target.editor_text.as_str();
    for row in &mut rows {
        for (i, word) in row.iter_mut().enumerate() {
            let next = rest.trim_start();
            word.joined = i > 0 && next.len() == rest.len();
            let Some(after) = next.strip_prefix(word.text.as_str()) else { return Ok(None) };
            rest = after;
        }
    }
    Ok(rest.trim().is_empty().then_some(rows))
}

/// A run's words, each in its own box.
fn split(line: &TextLine) -> Vec<OcrWord> {
    let texts: Vec<&str> = line.text.split_whitespace().collect();
    let (x, y) = line.direction();
    let own = if line.ink.len() == texts.len() { Some(&line.ink) } else { None };
    let total: usize = line.text.chars().count();
    let mut start = 0;
    texts
        .iter()
        .enumerate()
        .map(|(i, text)| {
            // Without boxes of their own, words share the run's by how many characters they have.
            let at = line.text.get(start..).and_then(|rest| rest.find(text)).map_or(start, |n| start + n);
            start = at + text.len();
            let before = line.text.get(..at).map_or(0, |t| t.chars().count()) as f64 / total.max(1) as f64;
            let after = line.text.get(..start).map_or(total, |t| t.chars().count()) as f64 / total.max(1) as f64;
            let own = own.and_then(|own| own.get(i)).copied();
            let (rect, at) = if line.upright() {
                let [x0, y0, x1, y1] = line.rect;
                let rect = own.unwrap_or([x0 + before * (x1 - x0), y0, x0 + after * (x1 - x0), y1]);
                (rect, Tilted::level_up(rect))
            } else {
                let whole = line.tilted();
                let at = own.map_or_else(
                    || whole.part([before * whole.size[0], 0.0, after * whole.size[0], whole.size[1]]),
                    |around| line.boxed(around),
                );
                (at.bounds(), at)
            };
            OcrWord { text: (*text).to_owned(), rect, at, direction: [x, y], joined: false }
        })
        .collect()
}

/// Put `content` (operators drawing in user space) in the place of paragraph `block`'s text, which
/// goes. The text around it stays where it is, and in the same reading order.
pub fn replace_ocr_block(doc: &mut Document, page: usize, block: usize, content: &[u8]) -> Result<(), EditError> {
    let lines = text_lines(doc, page)?;
    let blocks = group_blocks(&lines);
    let target = blocks.get(block).ok_or_else(|| EditError::Invalid("the paragraph no longer exists".into()))?;
    if !target.invisible {
        return Err(EditError::Invalid("the paragraph isn't text over a scan".into()));
    }
    let targets: Vec<&TextLine> = target.lines.iter().filter_map(|i| lines.get(*i)).collect();
    targets.iter().try_for_each(|line| line.ensure_editable())?;
    let first = targets
        .iter()
        .filter_map(|line| Some((*line.ops.first()?, *line)))
        .min_by_key(|(op, _)| *op)
        .ok_or_else(|| EditError::Invalid("the paragraph has no text".into()))?;
    // Copies of the text that show (what an edit drew over the scan) aren't this layer's.
    let hidden: Vec<TextLine> = lines.iter().filter(|line| line.origin.state.render_mode == 3).cloned().collect();
    let mut drops = coincident_ops(&hidden, &targets);
    drops.extend(targets.iter().flat_map(|line| line.ops.iter().copied()));
    let (at, lead) = first;
    let origin = &lead.origin;
    let back = halopdf_content::Matrix(origin.ctm).invert().ok_or_else(|| EditError::Invalid("the paragraph is drawn with no size".into()))?;
    let n = halopdf_content::num;
    let mut put = vec![Op::new("ET", vec![]), Op::new("q", vec![]), Op::new("cm", back.0.iter().map(|v| n(*v)).collect())];
    put.extend(halopdf_content::parse(content).ops);
    put.push(Op::new("Q", vec![]));
    put.extend(reopen_text_object(origin.tlm, origin.tm, origin.state.font.as_ref().map(|f| f.1), origin.state.scale));
    let p = page_dict(doc, page)?;
    let res = p.dict.get(b"Resources").and_then(|r| doc.resolve(r).as_dict().cloned()).unwrap_or_default();
    let streams = content_streams(doc, &p.dict)?;
    let pieces = joined(&streams);
    let ops = pieces.parse().ops;
    let shown = interpret(doc, &ops, &res, &mut HashMap::new(), &mut Carry::new(), None, None)?;
    let mut patches: HashMap<usize, Vec<Op>> = HashMap::new();
    for s in shown.into_iter().filter(|s| drops.contains(&s.op)) {
        let mut left = ops.get(s.op).map(show_side_effects).unwrap_or_default();
        let denominator = s.state.size * s.state.scale;
        let adjustment = -1000.0 * s.advance / denominator;
        if denominator != 0.0 && adjustment.is_finite() {
            left.push(Op::new("TJ", vec![Object::Array(vec![n(adjustment)])]));
        }
        patches.insert(s.op, left);
    }
    let old = patches.remove(&at).unwrap_or_default();
    put.extend(old);
    patches.insert(at, put);
    let data = splice(&pieces, &ops, |i| patches.remove(&i).map_or((Vec::new(), true), |v| (v, false)));
    let contents = rewritten_contents(doc, &streams, data)?;
    crate::place::add_resources(doc, &p, None, Some(content))?;
    doc.update_dict(p.obj, |d| d.set(b"Contents".to_vec(), contents))?;
    Ok(())
}

/// Marks the content that lays a changed piece of a scan over it: part of the scan, not a picture
/// to select on its own.
pub(crate) const PATCH_TAG: &str = "ScanText";

/// Lay a picture (`pixels`, `width` × `height`) over `page`, its unit square mapped by `matrix`. It takes the
/// place of what earlier changes laid there ([`scan_patches`]). Its pixels are RGB; or RGBA, and then the page shows where the
/// alpha is 0 ([`scan_patches::patch_parts`]).
pub fn lay_scan_patch(doc: &mut Document, page: usize, (width, height): (u32, u32), pixels: &[u8], matrix: [f64; 6]) -> Result<(), EditError> {
    let (count, len) = (u64::from(width) * u64::from(height), pixels.len() as u64);
    if len == 0 || (len != count * 3 && len != count * 4) || !matrix.iter().all(|v| v.is_finite()) {
        return Err(EditError::Invalid("the picture of the changed text is damaged".into()));
    }
    let p = page_dict(doc, page)?;
    crate::place::check_on_top(doc, &p)?;
    let (width, height) = (width as usize, height as usize);
    let parts = scan_patches::patch_parts((width, height), pixels);
    if parts.is_empty() {
        return Ok(());
    }
    let rgb = if len == count * 4 { pixels.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect() } else { pixels.to_vec() };
    let mut patch = Patch { width, height, rgb, matrix, space: scan_colours(doc, page, matrix), parts };
    patch.plain_where_hidden();
    let patch = scan_patches::take_earlier(doc, page, patch)?;
    let p = page_dict(doc, page)?;
    let mut image = Dict::new();
    image.set(b"Type".to_vec(), Object::name("XObject"));
    image.set(b"Subtype".to_vec(), Object::name("Image"));
    image.set(b"Width".to_vec(), Object::Int(patch.width as i64));
    image.set(b"Height".to_vec(), Object::Int(patch.height as i64));
    image.set(b"ColorSpace".to_vec(), patch.space.clone());
    image.set(b"BitsPerComponent".to_vec(), Object::Int(8));
    let image = doc.add(Object::Stream(halopdf_cos::Stream::flate(image, &patch.rgb)));
    let mut res = p.dict.get(b"Resources").map(|r| doc.resolve(r)).and_then(|r| r.as_dict().cloned()).unwrap_or_default();
    let mut all = res.get(b"XObject").map(|x| doc.resolve(x)).and_then(|x| x.as_dict().cloned()).unwrap_or_default();
    let name = (0..=all.len()).map(|k| format!("PCScan{k}")).find(|n| all.get(n.as_bytes()).is_none()).unwrap_or_else(|| "PCScan".into());
    all.set(name.as_bytes().to_vec(), Object::Ref(image));
    res.set(b"XObject".to_vec(), Object::Dict(all));
    doc.update_dict(p.obj, |d| d.set(b"Resources".to_vec(), Object::Dict(res)))?;
    let p = page_dict(doc, page)?;
    crate::place::place_tagged(doc, &p, PATCH_TAG, halopdf_content::serialize_ops(&patch.ops(&name)), false).map(drop)
}

/// The colour space of the scan under a patch when it is an sRGB profile, which the patch's
/// colours are in: both then print and show alike. Otherwise plain RGB.
fn scan_colours(doc: &Document, page: usize, matrix: [f64; 6]) -> Object {
    let plain = || Object::name("DeviceRGB");
    let at = [matrix[4] + 0.5 * (matrix[0] + matrix[2]), matrix[5] + 0.5 * (matrix[1] + matrix[3])];
    let images = crate::page_images(doc, page).unwrap_or_default();
    let under = images.iter().filter(|i| !i.is_form && i.rect[0] <= at[0] && at[0] <= i.rect[2] && i.rect[1] <= at[1] && at[1] <= i.rect[3]);
    let area = |r: [f64; 4]| (r[2] - r[0]) * (r[3] - r[1]);
    let Some(scan) = under.max_by(|a, b| area(a.rect).total_cmp(&area(b.rect))).and_then(|i| i.object) else { return plain() };
    let scan = doc.get(scan);
    let Some(space) = scan.as_dict().and_then(|d| d.get(b"ColorSpace")).cloned() else { return plain() };
    let resolved = doc.resolve(&space);
    let Some([kind, profile]) = resolved.as_array().and_then(|a| a.get(..2)) else { return plain() };
    let is_srgb = matches!(&*doc.resolve(kind), Object::Name(n) if n.as_slice() == b"ICCBased")
        && matches!(&*doc.resolve(profile), Object::Stream(s) if s.dict.int(b"N") == Some(3)
            && doc.with_direct_parms(s).decoded_strict_within(16 << 20).is_ok_and(|bytes| names_srgb(&bytes)));
    if is_srgb { space } else { plain() }
}

/// Whether an ICC profile calls itself sRGB, in ASCII or UTF-16.
fn names_srgb(profile: &[u8]) -> bool {
    let wide: Vec<u8> = b"sRGB".iter().flat_map(|b| [0, *b]).collect();
    profile.windows(4).any(|w| w == b"sRGB") || profile.windows(8).any(|w| w == wide.as_slice())
}
