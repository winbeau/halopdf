//! Filling the rows of a paragraph again when its letters get wider or narrower. The breaks a page has between the rows of
//! one paragraph are part of its layout, not of its text: from the row that changed on the text goes on over them, until a
//! row starts where one started before. The rows from there on are as they were, only as much further down as the ones
//! above have grown.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use super::super::rewrite::centred_reach;
use super::grouping::is_centred;
use super::styled::{Origins, StyledChar, Wrapped, source_baseline, wrap_styled_rows};
use super::{BlockStyle, Dict, EditError, Object, Op, TextBlock, TextLine};

/// The least width of a column, in ems, whose rows tell by where they end that they go on: lists and verses are narrower.
const LEAST_COLUMN: f64 = 8.0;

/// The share of the way between two baselines that is the lower row's: letters rise that much more than they hang down.
const RISE: f64 = 0.8;

/// How far apart the ends of rows of letters of `size` may be that are stretched to one edge.
fn even_within(size: f64) -> f64 {
    (0.06 * size).max(0.6)
}

/// How far apart the baselines of two rows are, for letters of these sizes, as a multiple of the line spacing.
pub(super) fn height(above: f64, below: f64) -> f64 {
    (1.0 - RISE) * above + RISE * below
}

/// Whether `c` is as wide as it is high, as Chinese, Japanese and Korean letters are.
pub(in crate::text) fn is_wide(c: char) -> bool {
    matches!(u32::from(c), 0x1100..=0x11FF | 0x2E80..=0xD7FF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0x20000..)
}

/// How much of a word stands at the end of a row on its own, by the room its letters take: a wide one counts as two.
fn share(piece: &str, word: &str) -> f64 {
    let room = |text: &str| text.chars().map(|c| if is_wide(c) { 2.0 } else { 1.0 }).sum::<f64>();
    room(piece) / room(word).max(1.0)
}

/// How many spaces a break between the rows `above` and `below` takes the place of, where the page doesn't say: none in
/// writing that has no spaces between words, nor where the row ends with one.
pub(in crate::text) fn spaces_between(above: &str, below: &str) -> usize {
    let (Some(last), Some(first)) = (above.chars().next_back(), below.chars().next()) else { return 0 };
    let thai = |c: char| matches!(c, '\u{0e01}'..='\u{0e5b}');
    let parted = !crate::linebreak::breaks(&String::from_iter([last, first])).is_empty();
    usize::from(!(last.is_whitespace() || first.is_whitespace() || last == '-' || parted || thai(last) || thai(first)))
}

/// The most that two letters of a row are set apart to fill it, in ems: more reads as a space between them.
const MOST_APART: f64 = 0.18;

/// How far apart the letters of `row` are set to take up `free` more: after each of its characters. That is at the spaces
/// between its words, and in writing that has none between any two letters. `size` is that of a character, in the unit of
/// `free`.
pub(super) fn spread(row: &[char], free: f64, size: impl Fn(usize) -> f64) -> Vec<f64> {
    let mut out = vec![0.0; row.len()];
    let inked = |c: &char| !c.is_whitespace();
    let (Some(first), Some(last)) = (row.iter().position(inked), row.iter().rposition(inked)) else { return out };
    let mark = |c: char| matches!(u32::from(c), 0x3099 | 0x309A | 0xFE00..=0xFE0F);
    if free.abs() < 1e-3 * row.len() as f64 {
        // What numbers in the page are rounded to.
        return out;
    }
    let (mut spaces, mut letters) = (Vec::new(), Vec::new());
    for (i, pair) in row.windows(2).enumerate().take(last).skip(first) {
        let &[a, b] = pair else { continue };
        if a.is_whitespace() {
            spaces.push(i);
        } else if !b.is_whitespace() && !mark(b) && (is_wide(a) || is_wide(b)) {
            letters.push(i);
        }
    }
    let each = free / (spaces.len() + letters.len()).max(1) as f64;
    let mut left = free;
    for i in letters {
        let own = each.min(MOST_APART * size(i));
        left -= own;
        if let Some(slot) = out.get_mut(i) {
            *slot = own;
        }
    }
    let each = left / spaces.len().max(1) as f64;
    for i in spaces {
        if let Some(slot) = out.get_mut(i) {
            *slot = each;
        }
    }
    out
}

/// Where the rows of a paragraph are along and across their baselines, and which of them only go on from the one above.
pub(in crate::text) struct Layout {
    /// For each row, whether it goes on from the one above, and over how many spaces.
    wraps: Vec<Option<usize>>,
    /// Where each row starts, and where a row may end.
    left: Vec<f64>,
    right: f64,
    /// The middle of rows that are centred, and how wide such a row may be.
    centre: Option<(f64, f64)>,
    /// How wide a row may be of those that end at one edge and start where they happen to: they are aligned to the right.
    to_right: Option<f64>,
    baselines: Vec<f64>,
    /// The size of the largest letters of each row.
    sizes: Vec<f64>,
    /// The step from one baseline to the next, as a multiple of what the sizes of the letters ask for.
    spacing: f64,
    /// Whether the rows that the text goes on after are stretched to end at one edge. `None` when there are too few of them
    /// to tell.
    even: Option<bool>,
    /// Where the first of those rows ends.
    full: Option<f64>,
    /// The rows are too short to tell by where they end that a paragraph does.
    narrow: bool,
    /// The rows with another after them that goes on could end no further than here, or its first word would be on them.
    most: f64,
    /// The rows that an edit said go on from the one above.
    marked: Vec<bool>,
    /// An edit said how wide its rows may be.
    told: bool,
}

impl Layout {
    /// `None` when the paragraph's text can't be told apart row by row.
    pub(in crate::text) fn of(block: &TextBlock, lines: &[TextLine], crop: [f64; 4]) -> Option<Layout> {
        let texts: Vec<&str> = block.editor_text.split('\n').collect();
        let rows: Vec<Vec<&TextLine>> = block.rows.iter().map(|row| row.iter().filter_map(|i| lines.get(*i)).collect()).collect();
        if texts.len() != rows.len() || rows.iter().any(Vec::is_empty) {
            return None;
        }
        let ends = |row: &Vec<&TextLine>| {
            let ink = |l: &TextLine| {
                let inked = l.upright().then(|| l.ink.iter().fold((f64::MAX, f64::MIN), |e, r| (e.0.min(r[0]), e.1.max(r[2]))));
                inked.filter(|(from, to)| from <= to).unwrap_or((l.frame_rect()[0], l.frame_rect()[2]))
            };
            row.iter().map(|l| ink(l)).fold((f64::MAX, f64::MIN), |a, b| (a.0.min(b.0), a.1.max(b.1)))
        };
        let extents: Vec<(f64, f64)> = rows.iter().map(ends).collect();
        let left: Vec<f64> = extents.iter().map(|e| e.0).collect();
        // A row an edit wrapped says how wide it might have been. The first one goes on from none.
        let told: Vec<f64> = rows.iter().skip(1).filter_map(|row| row.first()).map(|l| l.row_width.map_or(0.0, |width| width * l.size)).collect();
        let wide_told = told.iter().any(|wide| *wide > 0.0);
        let might = left.iter().skip(1).zip(&told).map(|(left, wide)| left + wide);
        let mut right = extents.iter().map(|e| e.1).chain(might).fold(f64::MIN, f64::max);
        let first = rows.first()?.first()?;
        let size = first.size;
        let centre = (first.upright() && is_centred(block, lines, 0.5 * (crop[0] + crop[2]), size)).then(|| {
            let widest = extents.iter().map(|e| e.1 - e.0).chain(told.iter().copied()).fold(0.0, f64::max);
            let alone = if rows.len() == 1 { 2.0 * centred_reach(block, lines, crop, [0.0, 0.0]) } else { 0.0 };
            (0.5 * (block.rect[0] + block.rect[2]), widest.max(alone))
        });
        let to_right = (centre.is_none() && first.upright() && aligned_right(&extents, size)).then(|| {
            let least = left.iter().copied().fold(f64::MAX, f64::min);
            told.iter().copied().fold(extents.iter().map(|e| e.1).fold(f64::MIN, f64::max) - least, f64::max)
        });
        // How wide a row might have been says where its edge is only when it starts at the other one.
        if to_right.is_some() {
            right = extents.iter().map(|e| e.1).fold(f64::MIN, f64::max);
        } else if let Some((middle, widest)) = centre.filter(|_| rows.len() > 1) {
            right = middle + 0.5 * widest;
        }
        if rows.len() == 1 && first.upright() {
            // A row alone grows as far as the page's margin.
            right = right.max(crop[2] - 36.0);
        }
        let mut most = f64::INFINITY;
        let wraps: Vec<Option<usize>> = (0..rows.len())
            .map(|r| {
                let (above, below) = (r.checked_sub(1)?, rows.get(r)?.first()?);
                if below.soft_break || below.hard_break {
                    return below.soft_break.then_some(below.soft_gap);
                }
                let spaces = spaces_between(texts.get(above)?, texts.get(r)?);
                // As much of the row as can't stand on the one above: it had no room there, or a paragraph ends.
                let word = texts.get(r)?.split_whitespace().next()?;
                let piece = crate::linebreak::pieces(word).first().copied()?;
                let whole = texts.get(r)?.trim();
                let (own, next) = (extents.get(above)?, extents.get(r)?);
                // Its first word, which may be drawn in several pieces.
                let first =
                    below.ink.iter().map(|ink| (ink[0], ink[2])).reduce(|a, b| if b.0 - a.1 < 0.15 * below.size { (a.0, a.1.max(b.1)) } else { a });
                let need = first
                    .filter(|_| below.upright() && below.text.starts_with(word))
                    .map_or_else(|| (next.1 - next.0) * share(piece, whole), |ink| (ink.1 - ink.0) * share(piece, word));
                // Other programs keep Latin letters and Chinese ones a little apart.
                let between = below.size * if spaces > 0 || !word.is_ascii() == texts.get(above)?.is_ascii() { 0.25 } else { 0.05 };
                let room = centre.map_or(right - own.0, |(_, widest)| widest);
                let wraps = room >= LEAST_COLUMN * below.size && own.1 - own.0 + need + between > room;
                if wraps {
                    most = most.min(own.1 + need + between);
                }
                wraps.then_some(spaces)
            })
            .collect();
        let marked = rows.iter().map(|row| row.first().is_some_and(|line| line.soft_break)).collect();
        let sizes: Vec<f64> = rows
            .iter()
            .map(|row| {
                let inked = row.iter().filter(|l| !l.text.trim().is_empty()).map(|l| l.size).fold(0.0, f64::max);
                if inked > 0.0 { inked } else { row.first().map_or(size, |l| l.size) }
            })
            .collect();
        let baselines: Vec<f64> = (0..rows.len()).map(|r| source_baseline(block, lines, r)).collect::<Option<_>>()?;
        let spacing = (1..rows.len())
            .filter_map(|r| Some((baselines[r - 1] - baselines[r]) / height(*sizes.get(r - 1)?, *sizes.get(r)?)))
            .filter(|v| *v > 0.0)
            .fold(f64::INFINITY, f64::min);
        let spacing = if spacing.is_finite() { spacing } else { 1.2 };
        let narrow = centre.map_or(right - left.iter().copied().fold(f64::MAX, f64::min), |(_, widest)| widest)
            < LEAST_COLUMN * sizes.iter().copied().fold(size, f64::max);
        // The rows with another after them that goes on, by where they end, and where those start.
        let goes_on = |r: &usize| wraps.get(*r).is_some_and(Option::is_some);
        let ends: Vec<f64> = (1..rows.len()).filter(goes_on).filter_map(|r| extents.get(r - 1)).map(|e| e.1).collect();
        let starts: Vec<f64> = (1..rows.len()).filter(goes_on).filter_map(|r| left.get(r)).copied().collect();
        let apart = |at: &[f64]| at.iter().copied().fold(f64::MIN, f64::max) - at.iter().copied().fold(f64::MAX, f64::min);
        // An edit that stretched its rows says so.
        let told = rows.iter().filter_map(|row| row.first()).any(|line| line.stretched);
        let even = if centre.is_some() || !first.upright() {
            Some(false)
        } else if told {
            Some(true)
        } else {
            (ends.len() > 1).then(|| apart(&ends) < even_within(size) && apart(&starts) < 0.5 * size)
        };
        let full = ends.first().copied();
        // Rows that reach the edge say where it is better than the numbers beside them.
        let last = ends.iter().copied().fold(f64::MIN, f64::max);
        let right = if even == Some(true) && (right - last).abs() < even_within(size) { last } else { right };
        Some(Layout { wraps, left, right, centre, to_right, baselines, sizes, spacing, even, full, narrow, most, marked, told: wide_told })
    }

    /// Whether the rows of `block`, which this is of, are stretched to end at one edge. Where they are too few to tell, as in a
    /// paragraph of two rows, the page's other paragraphs with the same edges do. `lines` are the page's.
    pub(in crate::text) fn stretched(&self, block: &TextBlock, lines: &[TextLine], crop: [f64; 4]) -> bool {
        self.even.unwrap_or_else(|| {
            let (Some(end), size) = (self.full, self.sizes.first().copied().unwrap_or(1.0)) else { return false };
            let like = |other: &TextBlock| other.rows.len() > 2 && (other.rect[0] - block.rect[0]).abs() < 0.5 * size && other.rect[2] > end - size;
            super::group_blocks(lines).iter().filter(|other| like(other)).any(|other| {
                let layout = Layout::of(other, lines, crop);
                layout.is_some_and(|layout| layout.even == Some(true) && layout.full.is_some_and(|own| (own - end).abs() < even_within(size)))
            })
        })
    }

    /// Whether row `row` of `block`, which this is of, starts a paragraph after another one, as far as the page tells: the one
    /// above ends early for a reader too ([`TextBlock::wraps`]).
    pub(in crate::text) fn starts_paragraph(&self, block: &TextBlock, row: usize) -> bool {
        let ends = |above: usize| block.editor_text.match_indices('\n').nth(above).is_some_and(|(at, _)| !block.wraps.contains(&at));
        let told = !self.narrow && self.centre.is_none() && self.wraps.get(row).is_some_and(Option::is_none);
        told && row.checked_sub(1).is_some_and(ends)
    }

    /// Whether row `row` goes on from the one above for a reader too, and over how many spaces: its letters are as large, and
    /// it isn't set in like the first row of the next paragraph.
    /// `hangs`: the row above opens with the mark of a list, and what goes on from it is set in.
    pub(super) fn goes_on(&self, row: usize, hangs: bool) -> Option<usize> {
        let above = row.checked_sub(1)?;
        let spaces = self.wraps.get(row).copied().flatten()?;
        if self.marked.get(row).copied().unwrap_or(false) {
            return Some(spaces);
        }
        let (size, over) = (*self.sizes.get(row)?, *self.sizes.get(above)?);
        let set_in = !hangs && self.centre.is_none() && self.left.get(row)? - self.left.get(above)? > 1.2 * size;
        ((size - over).abs() < 0.15 * size.max(over) && !set_in).then_some(spaces)
    }

    /// Whether an edit said how wide its rows may be.
    pub(super) fn is_told(&self) -> bool {
        self.told
    }

    /// How far a row that another one goes on after may reach, beyond where such rows end now.
    pub(super) fn most(&self) -> f64 {
        self.most
    }

    /// Whether all rows but the first of a paragraph start at one edge.
    pub(super) fn starts_even(&self) -> bool {
        let body: Vec<f64> =
            (0..self.left.len()).filter(|r| self.wraps.get(*r).is_some_and(Option::is_some)).filter_map(|r| self.left.get(r)).copied().collect();
        let size = self.sizes.first().copied().unwrap_or(1.0);
        self.centre.is_none() && self.to_right.is_none() && body.first().is_none_or(|first| body.iter().all(|left| (left - first).abs() < 0.5 * size))
    }

    /// Where the rows may end.
    pub(super) fn right(&self) -> f64 {
        self.right
    }

    /// The layout with rows that may end at `right`.
    pub(super) fn ending_at(self, right: f64) -> Layout {
        Layout { right, ..self }
    }

    /// The line breaks of `draft`, which the paragraph's text became, that only go on to the next row: by their index among
    /// its characters, how many spaces each takes the place of.
    pub(in crate::text) fn wraps_in(&self, block: &TextBlock, draft: &str) -> HashMap<usize, usize> {
        let (old, new): (Vec<char>, Vec<char>) = (block.editor_text.chars().collect(), draft.chars().collect());
        // The row each break of the text comes before.
        let rows: HashMap<usize, usize> = old.iter().enumerate().filter(|(_, c)| **c == '\n').zip(1..).map(|((i, _), row)| (i, row)).collect();
        let origins = Origins::new(&old, &new);
        let breaks = new.iter().enumerate().filter(|(_, c)| **c == '\n');
        breaks.filter_map(|(i, _)| Some((i, self.wraps.get(*rows.get(&origins.of(i)?)?).copied().flatten()?))).collect()
    }

    /// `draft` as running text, with a line break only where a paragraph ends.
    pub(in crate::text) fn running(&self, block: &TextBlock, draft: &str) -> String {
        let wraps = self.wraps_in(block, draft);
        let mut out = String::with_capacity(draft.len());
        for (i, c) in draft.chars().enumerate() {
            match wraps.get(&i) {
                Some(spaces) => out.extend(std::iter::repeat_n(' ', *spaces)),
                None => out.push(c),
            }
        }
        out
    }

    /// Where the rows below the first of the paragraph that row `row` is in start.
    pub(in crate::text) fn body(&self, row: usize) -> f64 {
        let own = self.left.get(row).copied().unwrap_or(0.0);
        let goes_on = |row: usize| self.wraps.get(row).copied().flatten().is_some();
        if goes_on(row + 1) {
            return self.left.get(row + 1).copied().unwrap_or(own);
        }
        let least = self.left.iter().copied().fold(own, f64::min);
        let size = self.sizes.get(row).copied().unwrap_or(0.0);
        // The one row of a paragraph starts where its first rows do.
        if !goes_on(row) && own - least < 4.0 * size { least } else { own }
    }

    /// The first row of the paragraph that row `row` is in.
    fn first_of(&self, row: usize) -> usize {
        (0..=row).rev().find(|row| self.wraps.get(*row).is_none_or(Option::is_none)).unwrap_or(0)
    }

    pub(in crate::text) fn left(&self, row: usize) -> f64 {
        self.left.get(row).copied().unwrap_or(0.0)
    }

    /// How wide the rows below a paragraph's first are at most.
    pub(in crate::text) fn width(&self) -> f64 {
        self.room(self.body(0))
    }

    /// The space row `row` has above it beside what its letters ask for.
    fn apart(&self, row: usize) -> f64 {
        let pair = |of: &[f64]| Some((*of.get(row.checked_sub(1)?)?, *of.get(row)?));
        let apart = pair(&self.baselines).zip(pair(&self.sizes)).map_or(0.0, |((a, b), (above, below))| a - b - self.spacing * height(above, below));
        apart.max(0.0)
    }

    /// How wide a row that starts at `left` may be.
    pub(super) fn room(&self, left: f64) -> f64 {
        self.centre.map(|(_, widest)| widest).or(self.to_right).unwrap_or(self.right - left)
    }

    /// Where the rows end when they are aligned to the right.
    pub(super) fn right_edge(&self) -> Option<f64> {
        self.to_right.map(|_| self.right)
    }
}

/// Whether rows of letters of `size` that take up `extents` are aligned to the right: they end at one edge, and start where they
/// happen to. A first row that is set in over others that start at one edge says nothing of that.
fn aligned_right(extents: &[(f64, f64)], size: f64) -> bool {
    let apart = |at: &mut dyn Iterator<Item = f64>| {
        let (low, high) = at.fold((f64::MAX, f64::MIN), |(low, high), at| (low.min(at), high.max(at)));
        high - low
    };
    let Some(((first, _), rest)) = extents.split_first() else { return false };
    let set_in =
        apart(&mut rest.iter().map(|e| e.0)) < 0.5 * size && rest.first().is_some_and(|(left, _)| (0.0..4.0 * size).contains(&(first - left)));
    !set_in && extents.len() > 1 && apart(&mut extents.iter().map(|e| e.1)) < 0.1 * size && apart(&mut extents.iter().map(|e| e.0)) > 0.5 * size
}

/// An empty marker before a row of a rewritten paragraph. `/PCHard` is a newline that was already in
/// the text. `/PCSoft` (`soft`) is a wrap and rejoins when the box widens, with `/N` the exact number of
/// separator characters it consumed (0 for a Chinese, Japanese or Thai word split), so a rejoin restores
/// what was actually there instead of guessing a single space (#2529). `/W` is the width the row could
/// have had, in ems of its first letters: the letters of all rows may end short of it. `/J` says that the rows of the
/// paragraph are stretched to end at one edge (`stretched`). Neither is a paragraph region, so the lines stay in one scope.
pub(in crate::text) fn row_break_marker(soft: Option<usize>, width: f64, stretched: bool) -> [Op; 2] {
    let mut properties = Dict::new();
    if let Some(gap) = soft {
        properties.set(b"N".to_vec(), Object::Int(i64::try_from(gap).unwrap_or(i64::MAX)));
    }
    properties.set(b"W".to_vec(), halopdf_content::num(width));
    if stretched {
        properties.set(b"J".to_vec(), Object::Bool(true));
    }
    let name = if soft.is_some() { "PCSoft" } else { "PCHard" };
    [Op::new("BDC", vec![Object::name(name), Object::Dict(properties)]), Op::new("EMC", vec![])]
}

/// Whether `style` changes how wide letters are.
pub(in crate::text) fn changes_widths(style: &BlockStyle) -> bool {
    let whole = style.size.is_some() || style.char_spacing.is_some() || style.scale.is_some() || style.resource.is_some();
    whole || style.family.is_some() || style.bold.is_some() || style.italic.is_some() || style.ranges.iter().any(changes_letters)
}

pub(super) fn changes_letters(range: &super::RangeStyle) -> bool {
    let set = range.size.is_some() || range.char_spacing.is_some() || range.scale.is_some() || range.resource.is_some();
    set || range.family.is_some() || range.bold.is_some() || range.italic.is_some() || !range.fonts.is_empty()
}

/// A draft with some of its line breaks gone.
pub(super) struct Filled {
    pub(super) chars: Vec<StyledChar>,
    /// The character of the draft each is, but for spaces put in place of a break.
    pub(super) from: Vec<Option<usize>>,
    /// The line of the draft each line starts with.
    pub(super) lines: Vec<usize>,
    /// The breaks left that only go on to the next row, and how many spaces each takes the place of.
    pub(super) wraps: HashMap<usize, usize>,
}

impl Filled {
    /// The draft as it is.
    pub(super) fn draft(chars: Vec<StyledChar>, wraps: HashMap<usize, usize>) -> Filled {
        let lines = chars.iter().filter(|c| c.0 == '\n').count() + 1;
        Filled { from: (0..chars.len()).map(Some).collect(), lines: (0..lines).collect(), chars, wraps }
    }
}

/// How the rows of a draft fill the paragraph's room.
pub(super) struct Reflow<'a> {
    layout: &'a Layout,
    /// The row of the page each line of the draft is, or else the one above it.
    rows: Vec<usize>,
    /// Whether that row is new, and has no place on the page.
    added: Vec<bool>,
}

/// The place of a row: where it starts, unless it is centred, and its baseline.
#[derive(Clone, Copy, Debug)]
pub(super) struct Placed {
    pub(super) left: f64,
    pub(super) baseline: f64,
}

impl Reflow<'_> {
    pub(super) fn new<'a>(layout: &'a Layout, sources: &[Option<usize>]) -> Reflow<'a> {
        let mut last = 0;
        let rows = sources
            .iter()
            .map(|source| {
                last = source.unwrap_or(last);
                last
            })
            .collect();
        Reflow { layout, rows, added: sources.iter().map(Option::is_none).collect() }
    }

    /// Where a row of line `line` of the draft starts: the line's first one, or one that goes on with it.
    fn left(&self, line: usize, first: bool) -> f64 {
        let row = self.rows.get(line).copied().unwrap_or(0);
        match (first, self.added.get(line).copied().unwrap_or(true)) {
            (true, false) => self.layout.left(row),
            // A paragraph begun in another is set in as that is.
            (true, true) => self.layout.left(self.layout.first_of(row)),
            (false, _) => self.layout.body(row),
        }
    }

    pub(super) fn room(&self, line: usize, first: bool) -> f64 {
        self.layout.room(self.left(line, first))
    }

    pub(super) fn centre(&self) -> Option<f64> {
        self.layout.centre.map(|(middle, _)| middle)
    }

    /// The text `chars` with the lines from each of those in `changed` on running on over the breaks in `wraps`, up to where
    /// a row starts that started a line.
    pub(super) fn fill(
        &self,
        chars: &[StyledChar],
        wraps: &HashMap<usize, usize>,
        changed: &[bool],
        measure: &dyn Fn(&[StyledChar]) -> Result<f64, EditError>,
    ) -> Result<Filled, EditError> {
        let lines = split(chars);
        let mut out = Filled { chars: Vec::new(), from: Vec::new(), lines: Vec::new(), wraps: HashMap::new() };
        let gap = |line: usize| lines.get(line).and_then(|range| wraps.get(&range.start.checked_sub(1)?)).copied();
        let mut line = 0;
        while let Some(range) = lines.get(line) {
            if line > 0 {
                let at = range.start - 1;
                out.wraps.extend(gap(line).map(|spaces| (out.chars.len(), spaces)));
                out.chars.extend(chars.get(at).cloned());
                out.from.push(Some(at));
            }
            out.lines.push(line);
            // The lines that go on from this one.
            let end = (line + 1..lines.len()).find(|next| gap(*next).is_none()).unwrap_or(lines.len());
            let mut most = if changed.get(line).copied().unwrap_or(false) { 8 } else { 1 };
            line = loop {
                let upto = end.min(line + most);
                let run = joined(chars, &lines, line..upto, &gap);
                let width = |_: usize, first: bool| self.room(line, first);
                let stopped =
                    if upto == line + 1 { None } else { wrap_styled_rows(&run.chars, &width, &|at| run.starts.contains_key(&at), measure)?.stopped };
                let (next, len) = match stopped.and_then(|at| Some((*run.starts.get(&at)?, at))) {
                    Some((next, at)) => (next, at - gap(next).unwrap_or(0)),
                    None if upto < end && most > 1 => {
                        most *= 2;
                        continue;
                    }
                    None => (upto, run.chars.len()),
                };
                out.chars.extend(run.chars.into_iter().take(len));
                out.from.extend(run.from.into_iter().take(len));
                break next;
            };
        }
        Ok(out)
    }

    /// Where the rows go: `sizes` are those of their largest letters.
    pub(super) fn place(&self, wrapped: &Wrapped, lines: &[usize], sizes: &[f64]) -> Vec<Placed> {
        let layout = self.layout;
        let size_of = |row: usize| layout.sizes.get(row).copied().unwrap_or(1.0);
        let base = |row: usize| layout.baselines.get(row).copied().unwrap_or(0.0);
        let mut out: Vec<Placed> = Vec::with_capacity(wrapped.rows.len());
        // The row of the page the row above is, if it is one.
        let mut above: Option<usize> = None;
        for (r, line) in wrapped.lines.iter().enumerate() {
            let line = lines.get(*line).copied().unwrap_or(0);
            let first = wrapped.explicit.get(r).copied().unwrap_or(false) || r == 0;
            let own = self.rows.get(line).copied().filter(|_| first && !self.added.get(line).copied().unwrap_or(true));
            let size = sizes.get(r).copied().unwrap_or(1.0);
            let baseline = match (out.last(), own) {
                // Its letters grow up from the baseline, which goes down for them.
                (None, own) => {
                    let row = own.unwrap_or(0);
                    base(row) - layout.spacing * RISE * (size - size_of(row))
                }
                (Some(last), own) => {
                    let need = height(sizes.get(r - 1).copied().unwrap_or(size), size);
                    let by = match own {
                        Some(row) if row > 0 && above == Some(row - 1) => (base(row - 1) - base(row)) * need / height(size_of(row - 1), size_of(row)),
                        Some(row) => layout.spacing * need + layout.apart(row),
                        // A paragraph that was typed is set apart by half a letter. One row doesn't tell how far rows are apart.
                        None if first => (if layout.baselines.len() > 1 { layout.spacing * need } else { 1.5 * size }) + 0.5 * size,
                        None => layout.spacing * need,
                    };
                    last.baseline - by
                }
            };
            out.push(Placed { left: self.left(line, first), baseline });
            above = own;
        }
        out
    }
}

/// The lines of `chars`, without their breaks.
pub(super) fn split(chars: &[StyledChar]) -> Vec<Range<usize>> {
    let mut start = 0;
    let mut out = Vec::new();
    for (i, _) in chars.iter().enumerate().filter(|(_, c)| c.0 == '\n') {
        out.push(start..i);
        start = i + 1;
    }
    out.push(start..chars.len());
    out
}

/// Some lines as one.
struct Run {
    chars: Vec<StyledChar>,
    from: Vec<Option<usize>>,
    /// Where each line but the first starts.
    starts: HashMap<usize, usize>,
}

fn joined(chars: &[StyledChar], lines: &[Range<usize>], which: Range<usize>, gap: &dyn Fn(usize) -> Option<usize>) -> Run {
    let mut run = Run { chars: Vec::new(), from: Vec::new(), starts: HashMap::new() };
    let first = which.start;
    for line in which {
        let Some(range) = lines.get(line) else { continue };
        if line > first {
            // Spaces are set like the letter before them.
            if let Some((_, style, font)) = run.chars.last().cloned() {
                let spaces = gap(line).unwrap_or(0);
                run.chars.extend(std::iter::repeat_n((' ', style, font), spaces));
                run.from.extend(std::iter::repeat_n(None, spaces));
            }
            run.starts.insert(run.chars.len(), line);
        }
        run.chars.extend(chars.get(range.clone()).unwrap_or_default().iter().cloned());
        run.from.extend(range.clone().map(Some));
    }
    run
}

/// Which rows can stay as the page has them, among those that `same` says are: only the ones above and below all that are
/// written again, as those go in one place among the page's operators.
pub(super) fn around(same: Vec<Option<usize>>) -> Vec<Option<usize>> {
    let first = same.iter().position(Option::is_none);
    let last = same.iter().rposition(Option::is_none);
    let between: HashSet<usize> = first.zip(last).map(|(first, last)| (first..=last).collect()).unwrap_or_default();
    same.into_iter().enumerate().map(|(i, row)| row.filter(|_| !between.contains(&i))).collect()
}
