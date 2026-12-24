//! Where a row of text that stands by itself is held: a number at the right edge of its column, a heading over its middle, a
//! name at its left. The page doesn't say so; the rules of a table around the row do, and the rows above and below it.

use halopdf_cos::Document;

use super::TextLine;

/// How far apart two entries of a row are at least, in ems: words are closer.
pub(super) const APART: f64 = 0.9;

/// The point of a row that stays where it is when the row gets longer or shorter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Left,
    Middle,
    Right,
}

/// The vertical rules on a page, as `(x, bottom, top)`.
pub(super) struct Rules(Vec<(f64, f64, f64)>);

impl Rules {
    pub(super) fn of(doc: &Document, page: usize) -> Rules {
        let rules = crate::rules::page_rules(doc, page).unwrap_or_default();
        Rules(rules.into_iter().filter(|r| r[3] - r[1] > 2.0 * (r[2] - r[0]).max(1.0)).map(|r| (0.5 * (r[0] + r[2]), r[1], r[3])).collect())
    }

    /// The rules left and right of what is in `ink`, when it stands between two.
    pub(super) fn around(&self, ink: [f64; 4]) -> Option<(f64, f64)> {
        let (x, y) = (0.5 * (ink[0] + ink[2]), 0.5 * (ink[1] + ink[3]));
        let beside = || self.0.iter().filter(|(_, bottom, top)| *bottom - 0.5 <= y && y <= *top + 0.5).map(|r| r.0);
        let left = beside().filter(|at| *at < x).fold(f64::NEG_INFINITY, f64::max);
        let right = beside().filter(|at| *at > x).fold(f64::INFINITY, f64::min);
        (left.is_finite() && right.is_finite()).then_some((left, right))
    }
}

/// How the row in `ink`, of letters of `size`, is held: as the rows near it that end, start or have their middle where it does,
/// though they are longer or shorter. In a cell those are the ones between the same two `rules`.
pub(super) fn anchor(ink: [f64; 4], size: f64, rules: &Rules, others: &[[f64; 4]]) -> Option<Anchor> {
    held(ink, size, (0.06 * size).max(0.35), rules, others)
}

/// How the one row of paragraph `block` of a scanned page is held, by the recognized rows near it: where these end is only
/// known as exactly as they were read. `None` when nothing says so. `slope`: how much the lines of the page fall, down to
/// across; the edges of its columns lean as much.
pub fn scanned_anchor(lines: &[TextLine], block: &super::TextBlock, slope: f64) -> Option<Anchor> {
    let [row] = block.rows.as_slice() else { return None };
    let own = |i: usize| row.contains(&i);
    let ink = ink_boxes(lines, &|i| !own(i)).into_iter().reduce(super::union)?;
    leaning(ink, &ink_boxes(lines, &own), slope)
}

/// How the row in `ink` is held by `others`, on a page whose lines fall by `slope`.
fn leaning(ink: [f64; 4], others: &[[f64; 4]], slope: f64) -> Option<Anchor> {
    let size = ink[3] - ink[1];
    // Words right beside it: it is a part of a line that was recognized in pieces, and starts after them.
    let beside = |r: &[f64; 4]| r[1].max(ink[1]) < r[3].min(ink[3]) - 0.5 * size && (r[0] - ink[2]).max(ink[0] - r[2]) < 0.9 * size;
    if others.iter().any(beside) {
        return None;
    }
    let level = |r: &[f64; 4]| {
        let by = slope * 0.5 * (r[1] + r[3] - ink[1] - ink[3]);
        [r[0] - by, r[1], r[2] - by, r[3]]
    };
    held(ink, size, 0.15 * size, &Rules(Vec::new()), &others.iter().map(level).collect::<Vec<_>>())
}

/// [`anchor`], where rows that start or end within `same` of one another do so at one place.
fn held(ink: [f64; 4], size: f64, same: f64, rules: &Rules, others: &[[f64; 4]]) -> Option<Anchor> {
    /// How many rows up and down still are of the same column.
    const NEAR: f64 = 12.0;
    /// A row this long isn't an entry of a column.
    const LONG: f64 = 12.0;
    let cell = rules.around(ink);
    let apart = 0.3 * size;
    let (wide, high) = (|r: &[f64; 4]| r[2] - r[0], |r: &[f64; 4]| r[3] - r[1]);
    let level = |r: &[f64; 4]| r[1] < ink[3] - 0.3 * size && r[3] > ink[1] + 0.3 * size;
    let near = |r: &&[f64; 4]| (r[1] - ink[1]).abs() < NEAR * size && !level(r);
    let column = |r: &&[f64; 4]| match (cell, cell.and_then(|_| rules.around(**r))) {
        (Some(own), Some(other)) => (own.0 - other.0).abs() < 1.0 && (own.1 - other.1).abs() < 1.0 && r[0] > own.0 - 1.0 && r[2] < own.1 + 1.0,
        (own, _) => own.is_none(),
    };
    let long = cell.is_none() && wide(&ink) > LONG * size;
    let (mut left, mut right, mut centre) = (0usize, 0usize, 0usize);
    for r in others.iter().filter(near).filter(column) {
        let (from, to) = (ink[0] - r[0], r[2] - ink[2]);
        let alike = high(r).min(high(&ink)) > 0.75 * high(r).max(high(&ink));
        left += usize::from(from.abs() < same && to.abs() > apart);
        // A row that fills its column ends where the others do, also when it is set in.
        right += usize::from(alike && to.abs() < same && from.abs() > if long { 4.0 * size } else { apart });
        // One that is as far in on both sides as a long row is in the middle of a page; of short ones it takes two to tell.
        let inside = from > 2.0 * size && to > 2.0 * size && wide(r) > LONG * size;
        centre += if (from - to).abs() > 2.0 * same || from.abs() < apart { 0 } else { 1 + usize::from(inside) };
    }
    if left + right > 0 {
        return Some(if right > left { Anchor::Right } else { Anchor::Left });
    }
    if centre > 1 {
        return Some(Anchor::Middle);
    }
    let (start, end) = cell.map(|(left, right)| (ink[0] - left, right - ink[2]))?;
    Some(if (start - end).abs() < (0.1 * size).max(1.0) && start.min(end) > 0.4 * size {
        Anchor::Middle
    } else if end < 0.5 * start && end < 1.2 * size {
        Anchor::Right
    } else {
        Anchor::Left
    })
}

/// The boxes of the ink of `lines`, but for those `without` names. The pieces of a row that was drawn in several are one.
pub(super) fn ink_boxes(lines: &[TextLine], without: &dyn Fn(usize) -> bool) -> Vec<[f64; 4]> {
    let ink = |line: &TextLine| {
        let along = line.ink.iter().fold((f64::MAX, f64::MIN), |e, r| (e.0.min(r[0]), e.1.max(r[2])));
        if along.0 <= along.1 { [along.0, line.rect[1], along.1, line.rect[3]] } else { line.rect }
    };
    let mut out: Vec<[f64; 4]> = Vec::new();
    let mut last: Option<&TextLine> = None;
    for (_, line) in lines.iter().enumerate().filter(|(i, line)| !without(*i) && line.upright()) {
        let goes_on = last.is_some_and(|prev| (line.rect[0] - prev.rect[2]).abs() < 0.2 * line.size && super::grouping::run_on(prev, line));
        match out.last_mut().filter(|_| goes_on) {
            Some(row) => *row = super::union(*row, ink(line)),
            None => out.push(ink(line)),
        }
        last = Some(line);
    }
    out
}

/// The boxes of the entries of `lines`, but for those `without` names: what is further apart than words of a text are. Runs of
/// other fonts beside one another, as numbers among Chinese letters are, are of one entry.
pub(super) fn entry_boxes(lines: &[TextLine], without: &dyn Fn(usize) -> bool) -> Vec<[f64; 4]> {
    let own = lines.iter().enumerate().filter(|(i, line)| !without(*i) && line.upright());
    entries(own.flat_map(|(_, line)| line.ink.iter().map(|ink| ([ink[0], line.rect[1], ink[2], line.rect[3]], line.size))).collect())
}

/// The entries that `words` make up, each with the size of its letters.
fn entries(mut words: Vec<([f64; 4], f64)>) -> Vec<[f64; 4]> {
    let middle = |r: &[f64; 4]| 0.5 * (r[1] + r[3]);
    words.sort_by(|a, b| middle(&b.0).total_cmp(&middle(&a.0)));
    let level = |a: &([f64; 4], f64), b: &([f64; 4], f64)| (middle(&a.0) - middle(&b.0)).abs() < 0.3 * a.1.max(b.1);
    let mut out: Vec<[f64; 4]> = Vec::new();
    for row in words.chunk_by_mut(level) {
        row.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
        let mut last: Option<[f64; 4]> = None;
        for (word, size) in row.iter() {
            match last.as_mut().filter(|last| word[0] - last[2] < APART * size) {
                Some(last) => *last = super::union(*last, *word),
                None => out.extend(last.replace(*word)),
            }
        }
        out.extend(last);
    }
    out
}

/// Whether two rows with the entries `a` and `b` are of one table: what is between the entries of the one with fewer is at the
/// same place in the other. Text whose words are far apart has gaps too, each where it happens to be.
pub(super) fn in_columns(a: &[[f64; 4]], b: &[[f64; 4]]) -> bool {
    let gaps = |row: &[[f64; 4]]| row.windows(2).map(|pair| (pair[0][2], pair[1][0])).collect::<Vec<_>>();
    let (a, b) = (gaps(a), gaps(b));
    let (few, many) = if a.len() < b.len() { (a, b) } else { (b, a) };
    let shared = |one: &(f64, f64)| many.iter().any(|other| one.1.min(other.1) - one.0.max(other.0) > 0.3 * (one.1 - one.0).min(other.1 - other.0));
    !few.is_empty() && few.iter().all(shared)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row of `wide` points that starts at `x`, `row` rows of 20 points down.
    fn row(x: f64, wide: f64, row: f64) -> [f64; 4] {
        [x, 700.0 - 20.0 * row, x + wide, 710.0 - 20.0 * row]
    }

    #[test]
    fn a_row_is_held_as_the_rows_of_its_column_are() {
        let held = |ink: [f64; 4], others: &[[f64; 4]]| anchor(ink, 10.0, &Rules(Vec::new()), others);
        let numbers = [row(160.0, 40.0, 1.0), row(170.0, 30.0, 2.0)];
        assert_eq!(held(row(165.0, 35.0, 3.0), &numbers), Some(Anchor::Right));
        let names = [row(100.0, 40.0, 1.0), row(100.0, 70.0, 2.0)];
        assert_eq!(held(row(100.0, 25.0, 3.0), &names), Some(Anchor::Left));
        let titles = [row(90.0, 120.0, 1.0), row(120.0, 60.0, 2.0)];
        assert_eq!(held(row(130.0, 40.0, 3.0), &titles), Some(Anchor::Middle));
        assert_eq!(held(row(130.0, 40.0, 3.0), &titles[1..]), None, "one short row can have the same middle by chance");
        assert_eq!(held(row(130.0, 40.0, 30.0), &titles), None, "too far from them");
        // The first row of a paragraph, set in, that fills it: it ends where the others do.
        let full = [row(100.0, 400.0, 1.0), row(100.0, 400.0, 2.0)];
        assert_eq!(held(row(120.0, 380.0, 3.0), &full), None);
        assert_eq!(held(row(420.0, 80.0, 3.0), &full), Some(Anchor::Right), "a date under a letter");
        assert_eq!(held(row(250.0, 100.0, 3.0), &full[..1]), Some(Anchor::Middle), "a title over a paragraph");
        let heading = [420.0, 640.0, 500.0, 658.0];
        assert_eq!(held(heading, &full), None, "letters of another size end there by chance");
    }

    #[test]
    fn alone_in_its_cell_a_row_is_held_by_the_room_beside_it() {
        let rules = Rules(vec![(100.0, 0.0, 800.0), (200.0, 0.0, 800.0)]);
        // A row outside the table has the same middle.
        let outside = [row(20.0, 206.0, 2.0), row(33.0, 180.0, 3.0)];
        let held = |x: f64, wide: f64| anchor(row(x, wide, 1.0), 10.0, &rules, &outside);
        assert_eq!(held(103.0, 40.0), Some(Anchor::Left));
        assert_eq!(held(157.0, 40.0), Some(Anchor::Right));
        assert_eq!(held(130.0, 40.0), Some(Anchor::Middle));
        assert_eq!(held(103.0, 94.0), Some(Anchor::Left), "it fills the cell");
    }

    /// The rows below stand a little further right on a page that was scanned askew.
    #[test]
    fn a_leaning_column_is_still_one() {
        let slope = -0.03;
        let at = |right: f64, wide: f64, n: f64| {
            let r = row(right - wide, wide, n);
            let by = slope * (r[1] - 700.0);
            [r[0] + by, r[1], r[2] + by, r[3]]
        };
        let others = [at(200.0, 28.0, 3.0), at(200.0, 41.0, 5.0)];
        assert_eq!(leaning(at(200.0, 35.0, 0.0), &others, slope), Some(Anchor::Right));
        assert_eq!(leaning(at(200.0, 35.0, 0.0), &others, 0.0), None, "without that, none of them end where it does");
        // A line that was recognized in pieces: this is no entry of a column.
        let pieces = [others.as_slice(), &[at(161.0, 40.0, 0.0)]].concat();
        assert_eq!(leaning(at(200.0, 35.0, 0.0), &pieces, slope), None);
    }

    #[test]
    fn rows_are_of_one_table_when_their_gaps_line_up() {
        let line = |entries: &[(f64, f64)]| entries.iter().map(|(x, wide)| row(*x, *wide, 0.0)).collect::<Vec<_>>();
        let (first, second) = (line(&[(100.0, 30.0), (180.0, 20.0), (230.0, 20.0)]), line(&[(100.0, 45.0), (175.0, 25.0), (225.0, 25.0)]));
        assert!(in_columns(&first, &second));
        assert!(in_columns(&first, &line(&[(100.0, 45.0), (175.0, 25.0)])), "an entry is missing");
        assert!(!in_columns(&line(&[(100.0, 60.0), (170.0, 200.0)]), &line(&[(100.0, 180.0), (290.0, 80.0)])), "words far apart");
        assert!(!in_columns(&line(&[(100.0, 260.0)]), &second), "a row of text");
    }

    /// Runs of a row in other fonts, a hair apart, are one entry, and what stands a column further on is another.
    #[test]
    fn runs_beside_one_another_are_one_entry() {
        let word = |x: f64, wide: f64, n: f64| (row(x, wide, n), 10.0);
        let is = entries(vec![word(100.0, 60.0, 0.0), word(100.0, 40.0, 1.0), word(162.0, 25.0, 0.0), word(300.0, 30.0, 0.0)]);
        assert_eq!(is.iter().map(|r| (r[0], r[2])).collect::<Vec<_>>(), [(100.0, 187.0), (300.0, 330.0), (100.0, 140.0)]);
    }
}
