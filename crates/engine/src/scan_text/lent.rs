//! Letters a line can borrow from the rest of its page. A line in a typeface nobody here has shows
//! only some letters; other lines in the same type show more, and a real letter beats a drawn one.
//!
//! A letter of another type is worse than a drawn one, so a line lends only after the letters both
//! lines have were compared and are the same, give or take what the scan does to one letter printed
//! twice. Each line is compared with the one being edited, never with another lender.

use super::pixels::{Field, length, sub};
use super::{Letter, On, Row, ScanText, middle, widths};

/// How far apart two pictures of a letter are (of its ink) when nothing on the line says how
/// alike its letters are printed; and the least and most that is allowed whatever the line says.
/// Found on pairs of typefaces printed, blurred and compressed: the same type is about 0.06 apart,
/// a type like it 0.25, the same type 5% larger 0.17.
const ALIKE: f64 = 0.09;
const LEAST: f64 = 0.07;
const MOST: f64 = 0.13;
/// How much further apart than the line's own repeated letters another line's may be.
const LEEWAY: f64 = 1.35;
/// The same for the least alike fifth of the letters.
const OUTLIERS: f64 = 1.4;
/// Fewer letters than this in common say too little.
const COMMON: usize = 2;
/// The most lines read, and the most characters in them.
const LINES: usize = 6;
const CHARS: usize = 400;

/// Whether `c`'s shape tells typefaces apart.
fn telling(c: char) -> bool {
    c.is_alphanumeric() && !"lI1i|一".contains(c)
}

/// The letter's ink alone, 1 where it is solid, softened a little so that where on the pixels it
/// fell says less.
fn ink(letter: &Letter, row: &Row) -> Field {
    const ROOM: usize = 3;
    let full: f32 = letter.tone.colour().unwrap_or(row.colour).iter().sum();
    let w = letter.w.max(1);
    let mut out = Field::new(letter.w + 2 * ROOM, letter.taken.len() / w + 2 * ROOM);
    for (i, taken) in letter.taken.iter().enumerate() {
        out.add((i % w + ROOM) as i64, (i / w + ROOM) as i64, (taken.iter().sum::<f32>() / full.max(0.05)).max(0.0));
    }
    out.blurred([0.5; 2])
}

/// `field` read between its pixels.
fn between(field: &Field, x: f64, y: f64) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = ((x - ix) as f32, (y - iy) as f32);
    let (ix, iy) = (ix as i64, iy as i64);
    let row = |y: i64| field.at(ix, y) * (1.0 - fx) + field.at(ix + 1, y) * fx;
    row(iy) * (1.0 - fy) + row(iy + 1) * fy
}

/// The middle of the ink.
fn centre(field: &Field) -> [f64; 2] {
    let w = field.w.max(1);
    let sum = field.v.iter().enumerate().fold([0.0; 3], |s, (i, v)| {
        let v = f64::from(*v);
        [s[0] + v * (i % w) as f64, s[1] + v * (i / w) as f64, s[2] + v]
    });
    [sum[0] / sum[2].max(1e-6), sum[1] / sum[2].max(1e-6)]
}

/// How far apart `a` and `b` are where they lie on each other best, as a share of their ink, and
/// how far `b` has to be moved for that.
fn compare(a: &Field, b: &Field) -> (f64, [f64; 2]) {
    let total = |f: &Field| f.v.iter().map(|v| f64::from(*v)).sum::<f64>();
    let ink = 0.5 * (total(a) + total(b));
    let w = a.w.max(1);
    let off = |by: [f64; 2]| {
        let differs = |(i, v): (usize, &f32)| f64::from((v - between(b, (i % w) as f64 - by[0], (i / w) as f64 - by[1])).abs());
        a.v.iter().enumerate().map(differs).sum::<f64>() / ink.max(1e-6)
    };
    let (from, to) = (centre(b), centre(a));
    let mut at = [to[0] - from[0], to[1] - from[1]];
    let mut best = off(at);
    let mut step = 0.5;
    while step > 0.1 {
        let tries = [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]].map(|d| [at[0] + d[0] * step, at[1] + d[1] * step]);
        match tries.map(|t| (off(t), t)).into_iter().min_by(|a, b| a.0.total_cmp(&b.0)) {
            Some((d, t)) if d < best => (best, at) = (d, t),
            _ => step *= 0.5,
        }
    }
    (best, at)
}

/// The row's letters with ink of their own.
fn letters(row: &Row) -> impl Iterator<Item = &Letter> {
    row.chars.iter().filter_map(|old| old.letter.as_ref().filter(|l| l.w > 0 && l.clean))
}

/// How far `b`'s letters have to be moved to have their origins where `a`'s have, when both rows
/// are the same type in the same size.
fn same_type(a: &Row, b: &Row) -> Option<[f64; 2]> {
    if (b.em.down / a.em.down - 1.0).abs() > 0.08 {
        return None;
    }
    let mut mine: Vec<(char, Vec<(&Letter, Field)>)> = Vec::new();
    for letter in letters(a).filter(|l| telling(l.c)) {
        match mine.iter_mut().find(|(c, _)| *c == letter.c) {
            // Two of each say how alike the line's own are.
            Some((_, own)) if own.len() < 2 => own.push((letter, ink(letter, a))),
            Some(_) => {}
            None => mine.push((letter.c, vec![(letter, ink(letter, a))])),
        }
    }
    let own = mine.iter().filter_map(|(_, two)| Some(compare(&two.first()?.1, &two.get(1)?.1).0)).collect();
    let limit = middle(own).map_or(ALIKE, |d| (LEEWAY * d).clamp(LEAST, MOST));
    let mut apart = Vec::new();
    let (mut across, mut down) = (Vec::new(), Vec::new());
    for (_, own) in &mine {
        let theirs = letters(b).filter(|l| own.first().is_some_and(|(o, _)| o.c == l.c)).take(2);
        let theirs: Vec<(&Letter, Field)> = theirs.map(|l| (l, ink(l, b))).collect();
        let pairs = own.iter().flat_map(|a| theirs.iter().map(move |b| (a, b)));
        let nearest = pairs.map(|(a, b)| (compare(&a.1, &b.1), a.0, b.0)).min_by(|x, y| x.0.0.total_cmp(&y.0.0));
        let Some(((d, by), a, b)) = nearest else { continue };
        apart.push(d);
        // Where the ink is from the origin, in either row.
        let from = |l: &Letter| [l.x as f64 - l.pen[0], l.y as f64 - l.pen[1]];
        let (a, b) = (from(a), from(b));
        across.push(a[0] + by[0] - b[0]);
        down.push(a[1] + by[1] - b[1]);
    }
    if apart.len() < COMMON {
        return None;
    }
    apart.sort_by(f64::total_cmp);
    let at = |share: f64| apart.get((share * (apart.len() - 1) as f64).round() as usize).copied().unwrap_or(f64::MAX);
    (at(0.5) < limit && at(0.8) < OUTLIERS * limit).then_some(())?;
    Some([middle(across)?, middle(down)?])
}

impl Row {
    fn has(&self, c: char) -> bool {
        self.chars.iter().any(|o| o.c == c)
    }

    /// Take from `other` the letters it has and this row lacks, if they are the same type.
    fn borrow(&mut self, other: &Row) {
        let Some(by) = same_type(self, other) else { return };
        let more: Vec<Letter> =
            letters(other).filter(|l| !self.has(l.c)).map(|l| Letter { pen: [l.pen[0] - by[0], l.pen[1] - by[1]], ..l.clone() }).collect();
        self.lent.extend(more);
        self.heed(widths::gaps(&other.chars));
    }
}

impl ScanText {
    /// Whether [`Self::with_lent`] may find anything.
    pub(super) fn borrows(&self) -> bool {
        self.rows.iter().any(Row::foreign)
    }

    /// The phrase with the letters that the rest of the page has of its type. `None` when nothing
    /// is found.
    pub(super) fn with_lent(&self, on: &On, block: usize) -> Option<ScanText> {
        let On { cos, page, .. } = *on;
        let blocks = halopdf_edit::text_blocks(cos, page).ok()?;
        let size = blocks.get(block)?.size;
        let row = |text: &str, wanted: bool| {
            let mut found: Vec<char> =
                text.chars().filter(|c| c.is_alphanumeric() && self.rows.iter().any(|r| r.foreign() && r.has(*c)) == wanted).collect();
            found.sort_unstable();
            found.dedup();
            found
        };
        // Where rows cross, one that runs another way or is in another ink has nothing to lend.
        let sight = on.sight.filter(|_| self.frame.is_some() || !self.mixes.is_empty());
        let row_of = |block: usize| {
            let (sight, k) = sight.and_then(|sight| Some((sight, sight.rows.iter().position(|row| row.block == block)?)))?;
            Some((sight.rows[k].at, sight.row_inks().get(k).copied().flatten()))
        };
        let own = row_of(block);
        let of_its_kind = |other: usize| {
            let (Some((at, ink)), Some((there, other))) = (own, row_of(other)) else { return true };
            let same_way = if super::kinds::slanted(&at) { super::kinds::alike(&at, &there) } else { !super::kinds::slanted(&there) };
            same_way && ink.zip(other).is_none_or(|(a, b)| length(sub(a, b)) < 0.3 * length(a).max(length(b)))
        };
        // Those with the most letters the phrase lacks first; among these, the nearest.
        let mut lenders: Vec<(usize, usize, usize)> = blocks
            .iter()
            .enumerate()
            .filter(|(i, b)| *i != block && b.invisible && b.size > 0.6 * size && b.size < 1.7 * size)
            .filter(|(i, _)| of_its_kind(*i))
            .filter(|(_, b)| row(&b.editor_text, true).into_iter().filter(|c| telling(*c)).count() >= COMMON)
            .map(|(i, b)| (row(&b.editor_text, false).len(), i, b.editor_text.chars().count()))
            .filter(|(new, _, _)| *new > 0)
            .collect();
        lenders.sort_by_key(|(new, i, _)| (std::cmp::Reverse(*new), i.abs_diff(block)));
        let mut chars = 0;
        let few = lenders.into_iter().take(LINES).take_while(|(.., long)| {
            chars += long;
            chars <= CHARS
        });
        let few: Vec<usize> = few.map(|(_, lender, _)| lender).collect();
        // Among marks and slanted lines, which are many, only the letters' own likeness is asked for.
        let known = self.rows.iter().find(|r| r.foreign()).and_then(|r| r.face.clone()).filter(|_| self.frame.is_some() || !self.mixes.is_empty());
        // Side by side, each on its share of the threads.
        let each = (super::crew::threads() / few.len().max(1)).max(1);
        let on = &On { copies: false, ..*on };
        let read =
            |lender: usize| crate::guard(|| super::crew::with_threads(each, || ScanText::read_as(on, lender, known.clone()).ok())).ok().flatten();
        let read = &read;
        let others: Vec<ScanText> = std::thread::scope(|scope| {
            let all: Vec<_> = few.iter().map(|lender| scope.spawn(move || read(*lender))).collect();
            all.into_iter().filter_map(|one| one.join().ok().flatten()).collect()
        });
        let mut out = self.clone();
        // Letters are lent as they are, never resized.
        for other in others.iter().filter(|other| (other.scale / self.scale - 1.0).abs() <= 1e-3) {
            for row in out.rows.iter_mut().filter(|r| r.foreign()) {
                other.rows.iter().for_each(|o| row.borrow(o));
            }
        }
        if out.rows.iter().all(|r| r.lent.is_empty()) {
            return None;
        }
        out.rows = out.rows.into_iter().map(Row::measured).collect();
        Some(out)
    }
}
