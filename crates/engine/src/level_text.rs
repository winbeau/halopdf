//! A paragraph that runs along a slant, up the page or upside down is changed and looked at as level text is: on a copy of the
//! document whose page is turned until the paragraph runs level. A turn in front of the page's content does that, and is taken
//! away afterwards: what was written anew is in the space the content always had.
//!
//! Text over a scan is only looked at that way. It is changed in the picture of its page (`scan_text`).

use halopdf_cos::{Dict, Document as Cos, Object, Stream};
use halopdf_edit::text::TextEditLayout;
use halopdf_edit::{BlockStyle, TextBlock, TextLine};
use halopdf_geom::Tilted;

use crate::error::EditError;

/// How the user space of a page is turned about its origin for one of its paragraphs to run level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextTurn {
    /// The way the paragraph runs on the page, one long.
    along: [f64; 2],
}

impl Default for TextTurn {
    /// That of level text: none.
    fn default() -> Self {
        TextTurn { along: [1.0, 0.0] }
    }
}

impl TextTurn {
    /// That of text in `frame`, a box in the page's user space. Text less than a twentieth of a degree off runs level.
    pub fn of(frame: &Tilted) -> Self {
        let [x, y] = frame.along.map(|v| if v.abs() < 1e-9 { 0.0 } else { v });
        if (x - 1.0).abs() < 1e-3 && y.abs() < 1e-3 { TextTurn::default() } else { TextTurn { along: [x, y] } }
    }

    /// Whether the page stays as it is.
    pub fn is_none(&self) -> bool {
        *self == TextTurn::default()
    }

    /// Whether the text runs along a side of the page, or level.
    fn is_square(&self) -> bool {
        self.along.iter().any(|v| v.abs() < 1e-3)
    }

    /// Where a point of the page is on the turned page.
    pub fn to_level(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let [cos, sin] = self.along;
        [x * cos + y * sin, y * cos - x * sin]
    }

    /// Where a point of the turned page is on the page.
    pub fn to_page(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let [cos, sin] = self.along;
        [x * cos - y * sin, x * sin + y * cos]
    }

    /// Where a box of the page that its text runs along is on the turned page: left, bottom, right, top.
    pub fn level_rect(&self, frame: &Tilted) -> [f64; 4] {
        let [left, top] = self.to_level(frame.origin);
        [left, top - frame.size[1], left + frame.size[0], top]
    }

    /// Where `rect` of the turned page (left, bottom, right, top) is on the page.
    pub fn placed(&self, [left, bottom, right, top]: [f64; 4]) -> Tilted {
        let [cos, sin] = self.along;
        Tilted { origin: self.to_page([left, top]), along: [cos, sin], down: [sin, -cos], size: [right - left, top - bottom] }
    }
}

/// A paragraph that doesn't run level, as it reads on its page turned: every box in it, and in the lines of the page, is one of
/// the turned page.
#[derive(Clone, Debug)]
pub struct LevelText {
    pub block: TextBlock,
    pub lines: Vec<TextLine>,
    pub turn: TextTurn,
    /// How it is set there. Not for text over a scan.
    pub form: Option<halopdf_edit::ParagraphForm>,
}

/// A document with a page turned for one of its paragraphs.
pub(crate) struct Level {
    pub(crate) cos: Cos,
    page: usize,
    /// The number of the paragraph on the turned page.
    pub(crate) block: usize,
    pub(crate) turn: TextTurn,
    /// The part of the turned page that is shown, along the paragraph and across it.
    shown: [f64; 4],
    /// The page's own entries that the turned one has others for.
    own: Vec<(&'static [u8], Option<Object>)>,
    /// The streams of the page's content.
    content: Vec<Object>,
}

impl Level {
    /// The page of `own`, one of the paragraphs of `page`, turned for it. `None` for level text, and where the paragraph can't
    /// be told from the others then.
    pub(crate) fn of(doc: &Cos, page: usize, own: &TextBlock) -> Option<Level> {
        let turn = TextTurn::of(&own.frame);
        if turn.is_none() {
            return None;
        }
        let shown = shown(turn, own, halopdf_model::page_at(doc, page)?.crop(doc));
        let mut level = Level::turned(doc, page, turn, shown)?;
        let same = |block: &TextBlock| block.lines == own.lines && block.editor_text == own.editor_text;
        level.block = halopdf_edit::text_blocks(&level.cos, page).ok()?.iter().position(same)?;
        Some(level)
    }

    /// `page` turned by `turn`, with `shown` of it in view.
    fn turned(doc: &Cos, page: usize, turn: TextTurn, shown: [f64; 4]) -> Option<Level> {
        let known = halopdf_model::page_at(doc, page)?;
        let contents = known.dict.get(b"Contents")?;
        let content = match &*doc.resolve(contents) {
            Object::Array(streams) => streams.clone(),
            Object::Stream(_) => vec![contents.clone()],
            _ => return None,
        };
        let page_object = doc.get(known.obj);
        let before = page_object.as_dict()?;
        let own = [b"Contents".as_slice(), b"MediaBox", b"CropBox"].map(|key| (key, before.get(key).cloned())).into();
        let mut cos = doc.clone();
        let area = Object::Array(shown.map(Object::Real).to_vec());
        let streams = std::iter::once(Object::Stream(turning(turn))).chain(content.iter().cloned()).collect();
        cos.update_dict(known.obj, |page| {
            page.set(b"Contents".to_vec(), Object::Array(streams));
            page.set(b"MediaBox".to_vec(), area.clone());
            page.set(b"CropBox".to_vec(), area);
        })
        .ok()?;
        Some(Level { cos, page, block: 0, turn, shown, own, content })
    }

    /// `style` as it is on the turned page.
    pub(crate) fn style(&self, style: &BlockStyle) -> BlockStyle {
        BlockStyle { offset: style.offset.map(|by| self.turn.to_level(by)), ..style.clone() }
    }

    /// The document with its page as it was, but for what was written anew since.
    fn back(mut self) -> Result<Cos, EditError> {
        let lost = || EditError::Invalid("the page of the turned text could not be put back".into());
        let page = halopdf_model::page_at(&self.cos, self.page).ok_or_else(lost)?;
        let mut streams = match page.dict.get(b"Contents").map(|contents| self.cos.resolve(contents)).as_deref() {
            Some(Object::Array(streams)) if !streams.is_empty() => streams.clone(),
            _ => return Err(lost()),
        };
        let first = self.cos.resolve(&streams.remove(0));
        let Object::Stream(first) = &*first else { return Err(lost()) };
        let turn = turning(self.turn);
        if *first != turn {
            // Something was written behind the turn, which stays without it.
            let (all, turn) = (first.decoded().map_err(|_| lost())?, turn.decoded().map_err(|_| lost())?);
            let rest = all.strip_prefix(turn.as_slice()).ok_or_else(lost)?;
            let rest = self.cos.add(Object::Stream(Stream::flate(Dict::default(), rest)));
            streams.insert(0, Object::Ref(rest));
        }
        let changed = (streams != self.content).then(|| match <[Object; 1]>::try_from(streams) {
            Ok([one]) => one,
            Err(several) => Object::Array(several),
        });
        let own = self.own;
        self.cos
            .update_dict(page.obj, |page| {
                for (key, value) in own {
                    match value {
                        Some(value) => page.set(key.to_vec(), value),
                        None => drop(page.remove(key)),
                    }
                }
                if let Some(contents) = changed {
                    page.set(b"Contents".to_vec(), contents);
                }
            })
            .map_err(|_| lost())?;
        Ok(self.cos)
    }

    /// How a draft of the paragraph lies, `layout`, without what a turned page can't tell: the boxes of what lies another way are
    /// upright on it, and larger than that.
    pub(crate) fn told(&self, mut layout: TextEditLayout) -> TextEditLayout {
        layout.over_drawing &= self.turn.is_square();
        layout.over_text = self.comes_over_text(&layout);
        layout.over_above &= layout.over_text;
        layout
    }

    /// Whether a draft that lies as `layout` tells is over text that the paragraph wasn't over. One that lies over text already,
    /// as a watermark does, is meant to.
    fn comes_over_text(&self, layout: &TextEditLayout) -> bool {
        let (Some(now), Ok(lines)) = (layout.draft_rect, halopdf_edit::text_lines(&self.cos, self.page)) else { return false };
        let Some(own) = halopdf_edit::text_blocks(&self.cos, self.page).ok().and_then(|blocks| blocks.into_iter().nth(self.block)) else {
            return false;
        };
        let (was, now) = (Tilted::level_up(layout.source_rect), Tilted::level_up(now));
        // By more than the little that rows set close do, which is little of the smaller of the two.
        let row = own.lines.iter().filter_map(|i| lines.get(*i)).map(|line| line.tilted().size[1]).fold(f64::INFINITY, f64::min);
        let letters = |line: &TextLine| line.tilted().grown(-1.0, -0.35 * line.tilted().size[1].min(row));
        let others = lines.iter().enumerate().filter(|(i, line)| !own.lines.contains(i) && !line.text.trim().is_empty());
        let others: Vec<Tilted> = others.map(|(_, line)| letters(line)).filter(|other| other.size[0] > 0.0).collect();
        !others.iter().any(|other| was.overlaps(other)) && others.iter().any(|other| now.overlaps(other))
    }
}

/// The turn in front of the page's content.
fn turning(turn: TextTurn) -> Stream {
    let [cos, sin] = turn.along;
    Stream::flate(Dict::default(), format!("{cos:.12} {:.12} {sin:.12} {cos:.12} 0 0 cm\n", -sin).as_bytes())
}

/// The part of the page, whose crop box is `crop`, that is there for paragraph `own` to go on in, on the page turned by `turn`:
/// as far as its middle runs over the page, along it and across it.
fn shown(turn: TextTurn, own: &TextBlock, [left, bottom, right, top]: [f64; 4]) -> [f64; 4] {
    let corners = [[left, bottom], [right, bottom], [right, top], [left, top]].map(|corner| turn.to_level(corner));
    let middle = turn.to_level(own.frame.centre());
    // Where the sides of the page are at the middle, along `axis`.
    let ends = |axis: usize| {
        let across = 1 - axis;
        let sides = corners.iter().zip(corners.iter().cycle().skip(1));
        let met = sides.filter_map(|(a, b)| {
            let share = (middle[across] - a[across]) / (b[across] - a[across]);
            (0.0..=1.0).contains(&share).then(|| a[axis] + share * (b[axis] - a[axis]))
        });
        let [from, to] = met.fold([f64::INFINITY, f64::NEG_INFINITY], |[from, to], at| [from.min(at), to.max(at)]);
        // Off the page, all of it.
        let all = || corners.iter().fold([f64::INFINITY, f64::NEG_INFINITY], |[from, to], c| [from.min(c[axis]), to.max(c[axis])]);
        if to > from { [from, to] } else { all() }
    };
    let ([x0, x1], [y0, y1]) = (ends(0), ends(1));
    [x0, y0, x1, y1]
}

/// Paragraph `block` of `page` that doesn't run level and isn't over a scan, on the page turned for it.
fn level_of(doc: &Cos, page: usize, block: usize) -> Option<Level> {
    let own = halopdf_edit::text_blocks(doc, page).ok()?.into_iter().nth(block).filter(|own| !own.invisible)?;
    Level::of(doc, page, &own)
}

/// Makes `change` of paragraph `block` of `page`: on the page turned for it where it doesn't run level, whose document and
/// paragraph the change is given, or on the page as it is where that can't be.
pub(crate) fn change<T>(
    doc: &mut Cos,
    (page, block): (usize, usize),
    change: impl Fn(&mut Cos, usize, Option<&Level>) -> Result<T, EditError>,
) -> Result<T, EditError> {
    let Some(level) = level_of(doc, page, block) else { return change(doc, block, None) };
    let mut turned = level.cos.clone();
    let made = change(&mut turned, level.block, Some(&level)).and_then(|made| Ok((made, Level { cos: turned, ..level }.back()?)));
    match made {
        Ok((made, back)) => {
            *doc = back;
            Ok(made)
        }
        Err(why) => {
            let mut trial = doc.clone();
            let made = change(&mut trial, block, None).map_err(|_| why)?;
            *doc = trial;
            Ok(made)
        }
    }
}

impl crate::history::Editor {
    /// Paragraph `block` of `page` on the page turned for it, where it doesn't run level and isn't over a scan.
    pub(crate) fn level(&self, page: usize, block: usize) -> Option<Level> {
        Level::of(&self.cos, page, self.text_blocks(page).ok()?.get(block).filter(|own| !own.invisible)?)
    }

    /// What `look` tells of paragraph `block` of `page`, on the page turned for it where it doesn't run level.
    pub(crate) fn look<T>(&self, page: usize, block: usize, look: impl Fn(&Cos, usize) -> T) -> T {
        match self.level(page, block) {
            Some(level) => look(&level.cos, level.block),
            None => look(&self.cos, block),
        }
    }
}

/// Writes `text` in paragraph `block` of `page`, formatted by `style`.
pub(crate) fn rewrite(doc: &mut Cos, page: usize, block: usize, text: &str, style: &BlockStyle) -> Result<(), EditError> {
    change(doc, (page, block), |doc, block, level| {
        if style.room && level.is_some() {
            return Err(EditError::Edit(halopdf_edit::EditError::Invalid("what is below can't be moved for text that is turned".into())));
        }
        let style = level.map_or_else(|| style.clone(), |level| level.style(style));
        halopdf_edit::rewrite_block(doc, page, block, Some(text), &style)?;
        Ok(())
    })
}

/// How paragraph `block` of `page` of `before` lies in `after`, that document after a change of it alone: on the page turned for
/// it where it doesn't run level.
pub(crate) fn changed_layout(before: &Cos, after: &Cos, page: usize, block: usize) -> Result<TextEditLayout, EditError> {
    let turned = level_of(before, page, block);
    if let Some(level) = &turned
        && let Some(after) = Level::turned(after, page, level.turn, level.shown)
        && let Ok(layout) = halopdf_edit::text::changed_layout(&level.cos, &after.cos, page, level.block)
    {
        return Ok(level.told(layout));
    }
    Ok(halopdf_edit::text::changed_layout(before, after, page, block)?)
}

impl crate::Document {
    /// Paragraph `block` of `page` as it reads on its page turned for it. `None` for one that runs level, and where it can't be
    /// told from the others then: such a paragraph is only changed as a whole.
    pub fn level_text(&self, page: usize, block: usize) -> Option<LevelText> {
        let editor = self.editor.as_ref()?;
        crate::guard(|| {
            let level = Level::of(&editor.cos, page, editor.text_blocks(page).ok()?.get(block)?)?;
            let block = halopdf_edit::text_blocks(&level.cos, page).ok()?.into_iter().nth(level.block)?;
            let form = if block.invisible { None } else { halopdf_edit::paragraph_form(&level.cos, page, level.block).ok() };
            Some(LevelText { block, lines: halopdf_edit::text_lines(&level.cos, page).ok()?, turn: level.turn, form })
        })
        .ok()
        .flatten()
    }
}
