//! Where a row of text that stands by itself is held: a number at the right edge of its column, a heading over its middle, a
//! name at its left. The page doesn't say so; the rules of a table around the row do, and the rows above and below it.

use halopdf_cos::Document;

use super::TextLine;

/// The point of a row that stays where it is when the row gets longer or shorter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Anchor {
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
/// though they are longer or shorter. `cell` is what [`Rules::around`] it are.
pub(super) fn anchor(ink: [f64; 4], size: f64, cell: Option<(f64, f64)>, others: &[[f64; 4]]) -> Option<Anchor> {
    /// How many rows up and down still are of the same column.
    const NEAR: f64 = 12.0;
    /// A row this long isn't an entry of a column.
    const LONG: f64 = 12.0;
    let (same, apart) = ((0.06 * size).max(0.35), 0.3 * size);
    let middle = |r: &[f64; 4]| 0.5 * (r[0] + r[2]);
    let level = |r: &[f64; 4]| r[1] < ink[3] - 0.3 * size && r[3] > ink[1] + 0.3 * size;
    let near = |r: &&[f64; 4]| (r[1] - ink[1]).abs() < NEAR * size && !level(r);
    let in_cell = |r: &&[f64; 4]| cell.is_none_or(|(left, right)| left < middle(r) && middle(r) < right);
    let long = cell.is_none() && ink[2] - ink[0] > LONG * size;
    let (mut left, mut centre, mut right) = (0usize, 0usize, 0usize);
    for r in others.iter().filter(near).filter(in_cell) {
        let (from, to, mid) = ((r[0] - ink[0]).abs(), (r[2] - ink[2]).abs(), (middle(r) - middle(&ink)).abs());
        left += usize::from(from < same && to > apart);
        // A row that fills its column ends where the others do, also when it is set in.
        right += usize::from(to < same && from > if long { 4.0 * size } else { apart });
        centre += usize::from(mid < same && from > apart && to > apart);
    }
    if left + right + centre > 0 {
        return Some(if left >= right && left >= centre {
            Anchor::Left
        } else if right >= centre {
            Anchor::Right
        } else {
            Anchor::Middle
        });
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

/// The boxes of the ink of `lines`, but for those `without` names.
pub(super) fn ink_boxes(lines: &[TextLine], without: &dyn Fn(usize) -> bool) -> Vec<[f64; 4]> {
    let ink = |line: &TextLine| {
        let along = line.ink.iter().fold((f64::MAX, f64::MIN), |e, r| (e.0.min(r[0]), e.1.max(r[2])));
        if along.0 <= along.1 { [along.0, line.rect[1], along.1, line.rect[3]] } else { line.rect }
    };
    lines.iter().enumerate().filter(|(i, line)| !without(*i) && line.upright()).map(|(_, line)| ink(line)).collect()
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
        let numbers = [row(160.0, 40.0, 1.0), row(170.0, 30.0, 2.0)];
        assert_eq!(anchor(row(165.0, 35.0, 3.0), 10.0, None, &numbers), Some(Anchor::Right));
        let names = [row(100.0, 40.0, 1.0), row(100.0, 70.0, 2.0)];
        assert_eq!(anchor(row(100.0, 25.0, 3.0), 10.0, None, &names), Some(Anchor::Left));
        let titles = [row(90.0, 120.0, 1.0), row(120.0, 60.0, 2.0)];
        assert_eq!(anchor(row(130.0, 40.0, 3.0), 10.0, None, &titles), Some(Anchor::Middle));
        assert_eq!(anchor(row(130.0, 40.0, 30.0), 10.0, None, &titles), None, "too far from them");
        // The first row of a paragraph, set in, that fills it: it ends where the others do.
        let full = [row(100.0, 400.0, 1.0), row(100.0, 400.0, 2.0)];
        assert_eq!(anchor(row(120.0, 380.0, 3.0), 10.0, None, &full), None);
        assert_eq!(anchor(row(420.0, 80.0, 3.0), 10.0, None, &full), Some(Anchor::Right), "a date under a letter");
    }

    #[test]
    fn alone_in_its_cell_a_row_is_held_by_the_room_beside_it() {
        let held = |x: f64, wide: f64| anchor(row(x, wide, 1.0), 10.0, Some((100.0, 200.0)), &[]);
        assert_eq!(held(103.0, 40.0), Some(Anchor::Left));
        assert_eq!(held(157.0, 40.0), Some(Anchor::Right));
        assert_eq!(held(130.0, 40.0), Some(Anchor::Middle));
        assert_eq!(held(103.0, 94.0), Some(Anchor::Left), "it fills the cell");
    }
}
