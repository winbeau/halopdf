//! Tables whose grid the page draws.
//!
//! The lines say where the columns and rows are, whatever the text in the cells does: a heading in
//! the middle of its column, an empty cell, a cell over two columns. Tables without lines are found
//! from how their text lines up ([`super::layout::tables`]).

use super::layout::{Block, Cell, MAX_COLS, Table};

/// A rule at most this thick (points) is a line, not a filled area.
const THICK: f64 = 3.0;
/// Lines this close (points) are one line of the grid, or touch.
const NEAR: f64 = 3.0;
/// Lines looked at on one page: more is a drawing, and comparing them all would take long.
const MAX_RULES: usize = 2_000;
const MAX_CELLS: usize = 5_000;

/// One line: where it is across its direction, and from where to where it runs.
#[derive(Clone, Copy)]
struct Line {
    at: f64,
    from: f64,
    to: f64,
}

impl Line {
    fn covers(&self, at: f64, along: f64) -> bool {
        (self.at - at).abs() <= NEAR && self.from - 1.0 <= along && along <= self.to + 1.0
    }
}

/// The tables `rules` draw around `blocks`, each with the blocks in it.
pub(crate) fn drawn_tables(blocks: &[Block], rules: &[[f64; 4]]) -> Vec<(Table, Vec<usize>)> {
    let usable = |r: &&[f64; 4]| r.iter().all(|v| v.is_finite()) && (r[2] - r[0] <= THICK) != (r[3] - r[1] <= THICK);
    let rules: Vec<[f64; 4]> = rules.iter().filter(usable).copied().collect();
    if rules.len() < 4 || rules.len() > MAX_RULES {
        return Vec::new();
    }
    groups(&rules).iter().filter_map(|group| table_in(blocks, group)).collect()
}

/// The rules in groups that touch each other.
fn groups(rules: &[[f64; 4]]) -> Vec<Vec<[f64; 4]>> {
    let touch = |a: &[f64; 4], b: &[f64; 4]| a[0] - NEAR <= b[2] && b[0] - NEAR <= a[2] && a[1] - NEAR <= b[3] && b[1] - NEAR <= a[3];
    let mut left = rules.to_vec();
    let mut out = Vec::new();
    while let Some(first) = left.pop() {
        let mut group = vec![first];
        let mut at = 0;
        while let Some(rule) = group.get(at).copied() {
            let (joined, rest): (Vec<_>, Vec<_>) = left.into_iter().partition(|r| touch(&rule, r));
            group.extend(joined);
            left = rest;
            at += 1;
        }
        out.push(group);
    }
    out
}

/// The distinct places of `lines`, in ascending order, with `ends` where the crossing lines reach past
/// them: a grid open at a side.
fn places(lines: &[Line], ends: [f64; 2]) -> Vec<f64> {
    let mut at: Vec<f64> = lines.iter().map(|l| l.at).collect();
    at.sort_by(f64::total_cmp);
    at.dedup_by(|a, b| (*a - *b).abs() <= NEAR);
    if at.first().is_some_and(|first| ends[0] < first - 2.0 * NEAR) {
        at.insert(0, ends[0]);
    }
    if at.last().is_some_and(|last| ends[1] > last + 2.0 * NEAR) {
        at.push(ends[1]);
    }
    at
}

fn table_in(blocks: &[Block], rules: &[[f64; 4]]) -> Option<(Table, Vec<usize>)> {
    let upright = |r: &&[f64; 4]| r[2] - r[0] <= THICK;
    let vertical: Vec<Line> = rules.iter().filter(upright).map(|r| Line { at: (r[0] + r[2]) / 2.0, from: r[1], to: r[3] }).collect();
    let level: Vec<Line> = rules.iter().filter(|r| !upright(r)).map(|r| Line { at: (r[1] + r[3]) / 2.0, from: r[0], to: r[2] }).collect();
    let reach = |lines: &[Line]| lines.iter().fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], l| [a.min(l.from), b.max(l.to)]);
    let xs = places(&vertical, reach(&level));
    // Rows from the top down.
    let mut ys = places(&level, reach(&vertical));
    ys.reverse();
    let (columns, rows) = (xs.len().checked_sub(1)?, ys.len().checked_sub(1)?);
    if !(2..=MAX_COLS).contains(&columns) || rows < 2 || rows.saturating_mul(columns) > MAX_CELLS {
        return None;
    }
    let middle = |edges: &[f64], i: usize| edges.get(i).zip(edges.get(i + 1)).map_or(0.0, |(a, b)| (a + b) / 2.0);
    // Whether a line stands left of column `c` in row `r`, and over row `r` in column `c`.
    let drawn = |lines: &[Line], at: &[f64], along: &[f64], n: usize| -> Vec<Vec<bool>> {
        (0..n).map(|i| at.iter().map(|a| lines.iter().any(|l| l.covers(*a, middle(along, i)))).collect()).collect()
    };
    let (besides, overs) = (drawn(&vertical, &xs, &ys, rows), drawn(&level, &ys, &xs, columns));
    let beside = |r: usize, c: usize| besides.get(r).and_then(|row| row.get(c)).copied().unwrap_or(false);
    let over = |r: usize, c: usize| overs.get(c).and_then(|column| column.get(r)).copied().unwrap_or(false);
    // The first column of the cell that column `c` belongs to in row `r`.
    let start = |r: usize, c: usize| (0..=c).rev().find(|&k| k == 0 || beside(r, k)).unwrap_or(0);
    // The first row of the cell that row `r` belongs to in column `c`.
    let head = |r: usize, c: usize| (0..=r).rev().find(|&k| k == 0 || over(k, c)).unwrap_or(0);

    let (left, right) = (*xs.first()?, *xs.last()?);
    let (top, bottom) = (*ys.first()?, *ys.last()?);
    let mut text: Vec<Vec<Vec<usize>>> = vec![vec![Vec::new(); columns]; rows];
    let mut used = Vec::new();
    for (i, b) in blocks.iter().enumerate() {
        let (x, y) = ((b.rect[0] + b.rect[2]) / 2.0, (b.rect[1] + b.rect[3]) / 2.0);
        if b.text.trim().is_empty() || !(left < x && x < right && bottom < y && y < top) {
            continue;
        }
        let r = ys.iter().skip(1).position(|edge| y > *edge)?;
        let c = start(r, xs.iter().skip(1).position(|edge| x < *edge)?);
        let end = (c + 1..columns).find(|&k| beside(r, k)).unwrap_or(columns);
        // Text over a line of the grid isn't in a cell: this is no table, or not one that is understood.
        if b.rect[0] < xs.get(c)? - NEAR || b.rect[2] > xs.get(end)? + NEAR {
            return None;
        }
        text.get_mut(head(r, c))?.get_mut(c)?.push(i);
        used.push(i);
    }
    // Lines with little in them are a chart's grid or a drawing.
    let filled = text.iter().flatten().filter(|cell| !cell.is_empty()).count();
    let full_rows = text.iter().filter(|row| row.iter().any(|cell| !cell.is_empty())).count();
    let full_columns = (0..columns).filter(|&c| text.iter().any(|row| row.get(c).is_some_and(|cell| !cell.is_empty()))).count();
    if full_rows < 2 || full_columns < 2 || filled * 3 < rows * columns {
        return None;
    }
    let cells = |r: usize| {
        let mut out = Vec::new();
        let mut c = 0;
        while c < columns {
            let end = (c + 1..columns).find(|&k| beside(r, k)).unwrap_or(columns);
            out.push(cell(blocks, text.get(r).and_then(|row| row.get(c)).map_or(&[], Vec::as_slice), end - c));
            c = end;
        }
        out
    };
    let ruled = [
        (0..columns).all(|c| over(0, c)),
        (0..rows).all(|r| beside(r, 0)),
        (0..columns).all(|c| over(rows, c)),
        (0..rows).all(|r| beside(r, columns)),
    ];
    let rows = (0..rows).map(cells).collect();
    let mut cols = xs;
    cols.pop();
    Some((Table { rect: [left, bottom, right, top], cols, rows, ruled: Some(ruled) }, used))
}

/// A cell of the blocks at `members`, from the top down: each a paragraph, or beside the last on its
/// line.
fn cell(blocks: &[Block], members: &[usize], span: usize) -> Cell {
    let mut inside: Vec<&Block> = members.iter().filter_map(|i| blocks.get(*i)).collect();
    inside.sort_by(|a, b| b.rect[3].total_cmp(&a.rect[3]).then(a.rect[0].total_cmp(&b.rect[0])));
    let Some(first) = inside.first() else {
        return Cell { text: String::new(), size: 11.0, bold: false, italic: false, color: [0.0; 3], span, face: Default::default() };
    };
    let mut text = String::new();
    let mut line: Option<&Block> = None;
    for b in &inside {
        if let Some(last) = line {
            let beside = last.rect[3].min(b.rect[3]) - last.rect[1].max(b.rect[1]) > 0.5 * (last.rect[3] - last.rect[1]).min(b.rect[3] - b.rect[1]);
            text.push(if beside { ' ' } else { '\n' });
        }
        text.push_str(b.text.trim());
        line = Some(b);
    }
    Cell { text, size: first.size, bold: first.bold, italic: first.italic, color: first.color, span, face: first.face }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(text: &str, x: f64, y: f64) -> Block {
        Block {
            text: text.into(),
            rect: [x, y, x + 10.0 * text.chars().count() as f64, y + 12.0],
            size: 10.0,
            bold: false,
            italic: false,
            color: [0.0; 3],
            rotation: 0.0,
            space_around: [false; 2],
            face: Default::default(),
        }
    }

    /// The lines of a grid with columns at `xs` and rows at `ys`, one for each side of each cell.
    fn grid(xs: &[f64], ys: &[f64]) -> Vec<[f64; 4]> {
        let mut out = Vec::new();
        for y in ys {
            out.extend(xs.windows(2).map(|w| [w[0], y - 0.5, w[1], y + 0.5]));
        }
        for x in xs {
            out.extend(ys.windows(2).map(|w| [x - 0.5, w[0], x + 0.5, w[1]]));
        }
        out
    }

    fn texts(table: &Table) -> Vec<Vec<(&str, usize)>> {
        table.rows.iter().map(|row| row.iter().map(|c| (c.text.as_str(), c.span)).collect()).collect()
    }

    const XS: [f64; 4] = [100.0, 200.0, 320.0, 450.0];
    const YS: [f64; 4] = [300.0, 330.0, 360.0, 390.0];

    /// A heading in the middle of its column belongs to the table, though it lines up with nothing.
    #[test]
    fn the_lines_say_where_the_cells_are() {
        let blocks = [
            block("类别", 140.0, 370.0),
            block("册次", 250.0, 370.0),
            block("同比", 375.0, 370.0),
            block("文学", 105.0, 340.0),
            block("312407", 205.0, 340.0),
            block("5%", 325.0, 340.0),
            block("科技", 105.0, 310.0),
            block("12%", 325.0, 310.0),
            block("表后的一段", 100.0, 270.0),
        ];
        let found = drawn_tables(&blocks, &grid(&XS, &YS));
        let [(table, used)] = &found[..] else { panic!("one table: {found:?}") };
        assert_eq!(
            texts(table),
            [[("类别", 1), ("册次", 1), ("同比", 1)], [("文学", 1), ("312407", 1), ("5%", 1)], [("科技", 1), ("", 1), ("12%", 1)],]
        );
        assert_eq!(used.len(), 8, "the paragraph under it isn't part of it");
        assert_eq!((table.cols.as_slice(), table.rect, table.ruled), (&XS[..3], [100.0, 300.0, 450.0, 390.0], Some([true; 4])));
    }

    /// A cell over two columns, one over two rows, and two paragraphs in a cell.
    #[test]
    fn joined_cells_have_no_line_between_them() {
        let mut lines = grid(&XS, &YS);
        lines.retain(|r| !((r[0] - 199.5).abs() < 0.1 && r[1] == 360.0) && !(r[1] == 329.5 && r[0] == 100.0));
        let blocks = [
            block("合并标题", 150.0, 370.0),
            block("年", 375.0, 370.0),
            block("两行", 105.0, 325.0),
            block("一", 205.0, 347.0),
            block("二", 205.0, 333.0),
            block("三", 205.0, 310.0),
        ];
        let found = drawn_tables(&blocks, &lines);
        assert_eq!(
            texts(&found[0].0),
            [vec![("合并标题", 2), ("年", 1)], vec![("两行", 1), ("一\n二", 1), ("", 1)], vec![("", 1), ("三", 1), ("", 1)]]
        );
    }

    /// The grid of a chart, a frame around text, and text across the lines are no tables.
    #[test]
    fn other_lines_are_left_alone() {
        assert!(drawn_tables(&[block("7", 105.0, 340.0)], &grid(&XS, &YS)).is_empty(), "nearly empty");
        assert!(drawn_tables(&[block("框里的字", 105.0, 340.0)], &grid(&[100.0, 450.0], &[300.0, 390.0])).is_empty(), "a frame");
        let across: Vec<Block> = (0..3).map(|i| block("一行很长的文字压过了竖线", 105.0, 310.0 + 30.0 * f64::from(i))).collect();
        assert!(drawn_tables(&across, &grid(&XS, &YS)).is_empty(), "text over the lines");
        let many = vec![[0.0, 0.0, 1.0, 50.0]; MAX_RULES + 1];
        assert!(drawn_tables(&across, &many).is_empty());
        let broken = [[f64::NAN; 4], [0.0, 0.0, f64::INFINITY, 1.0], [5.0, 5.0, 1.0, 1.0], [0.0; 4], [1.0; 4]];
        assert!(drawn_tables(&across, &broken).is_empty());
    }
}
