//! A draft of a paragraph as applying it will leave it: where each of its characters goes, and the paragraph alone, to be
//! drawn over a page without it. What is seen while typing is then what the page has once the draft is applied.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use super::blocks::{BlockStyle, TextBlock};
use super::editor::{Rewritten, TextEditLayout, rewritten};
use super::interp::{Carry, Shown, interpret};
use super::lines::{content_streams, joined, page_dict, show_side_effects, text_lines};
use super::{Dict, Document, EditError, Object, Op, TextLine, coincident_ops, decor, group_blocks, serialize_ops};

/// A row of a draft, with characters of the draft from left to right.
#[derive(Clone, Debug, PartialEq)]
pub struct DraftRow {
    /// Its characters in the draft, without the line break it ends at.
    pub chars: Range<usize>,
    /// Where each of them starts and ends (user space).
    pub cells: Vec<[f64; 2]>,
    /// Where it starts, and how far down and up its letters reach.
    pub left: f64,
    pub bottom: f64,
    pub top: f64,
}

/// A paragraph with a draft in it.
pub struct TextDraft {
    pub layout: TextEditLayout,
    /// The rows of the draft from top to bottom. None when its letters can't be told apart, or don't stand upright one after
    /// another.
    pub rows: Vec<DraftRow>,
    /// The document with the draft applied, which has the fonts that `resources` names.
    pub document: Document,
    /// What draws the paragraph and nothing else of the page.
    pub content: Vec<u8>,
    pub resources: Dict,
}

/// Paragraph `block` of `page` with `text` in it, formatted by `style`. `doc` stays as it is.
pub fn text_draft(doc: &Document, page: usize, block: usize, text: &str, style: &BlockStyle) -> Result<TextDraft, EditError> {
    let lines = text_lines(doc, page)?;
    let blocks = group_blocks(&lines);
    let source = blocks.get(block).ok_or_else(|| EditError::Invalid(format!("page {} has no paragraph {}", page + 1, block + 1)))?;
    let Rewritten { document, lines: now, own } = rewritten(doc, page, &lines, source, block, text, style)?;
    let layout = TextEditLayout::of((doc, page), source, &lines, &now, &own);
    let p = page_dict(&document, page)?;
    let mut resources = p.dict.get(b"Resources").and_then(|r| document.dict(r)).unwrap_or_default();
    let ops = joined(&content_streams(&document, &p.dict)?).parse().ops;
    let properties = resources.get(b"Properties").and_then(|o| document.dict(o)).unwrap_or_default();
    let mut carry = Carry::new();
    carry.cells = true;
    let shown = interpret(&document, &ops, &resources, &mut HashMap::new(), &mut carry, None, Some(&properties))?;
    let targets: Vec<&TextLine> = own.iter().filter_map(|i| now.get(*i)).collect();
    let rows = rows(&targets, &shown, text, source, &lines).unwrap_or_default();
    let mut kept: HashSet<usize> = targets.iter().flat_map(|line| line.ops.iter().copied()).collect();
    kept.extend(coincident_ops(&now, &targets));
    let marks: HashSet<usize> = targets.iter().flat_map(|line| line.marks.iter().cloned().flatten()).collect();
    let content = serialize_ops(&alone(&ops, &shown, &kept, &marks));
    // Pictures and forms aren't drawn, and layers are the page's.
    for name in [b"XObject".as_slice(), b"Properties"] {
        resources.remove(name);
    }
    Ok(TextDraft { layout, rows, document, content, resources })
}

/// The operators `ops` without what they paint, but for the text of those in `kept` and the lines in `marks`.
fn alone(ops: &[Op], shown: &[Shown], kept: &HashSet<usize>, marks: &HashSet<usize>) -> Vec<Op> {
    let by_op: HashMap<usize, &Shown> = shown.iter().map(|s| (s.op, s)).collect();
    let mut out = Vec::with_capacity(ops.len());
    for (i, op) in ops.iter().enumerate() {
        match op.op.as_slice() {
            b"Tj" | b"TJ" | b"'" | b"\"" if !kept.contains(&i) => {
                // One that only moves the pen shows nothing.
                let Some(s) = by_op.get(&i) else {
                    out.push(op.clone());
                    continue;
                };
                out.extend(show_side_effects(op));
                // What comes after it in its text object is where it was.
                let by = -1000.0 * s.advance / (s.state.size * s.state.scale);
                if by.is_finite() && by != 0.0 {
                    out.push(Op::new("TJ", vec![Object::Array(vec![halopdf_content::num(by)])]));
                }
            }
            b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"S" | b"s" if !marks.contains(&i) => out.push(Op::new("n", Vec::new())),
            b"Do" | b"sh" | b"BMC" | b"BDC" | b"EMC" | b"MP" | b"DP" => {}
            _ if op.inline.is_some() => {}
            _ => out.push(op.clone()),
        }
    }
    out
}

/// A letter of the paragraph as it is drawn: where it starts and ends, and the row it is on.
struct Letter {
    is: char,
    cell: [f64; 2],
    row: usize,
}

/// The rows of `draft`, which `targets` show. `None` when they show other letters, or in another order.
fn rows(targets: &[&TextLine], shown: &[Shown], draft: &str, source: &TextBlock, lines: &[TextLine]) -> Option<Vec<DraftRow>> {
    if targets.iter().any(|line| !line.upright()) || source.rotation.abs() >= 0.5 || draft.chars().any(crate::bidi::is_rtl) {
        return None;
    }
    let by_op: HashMap<usize, &Shown> = shown.iter().map(|s| (s.op, s)).collect();
    let own: Vec<TextLine> = targets.iter().map(|line| (*line).clone()).collect();
    // From top to bottom, and each from left to right.
    let mut boxes: Vec<(Vec<usize>, [f64; 4])> = group_blocks(&own)
        .into_iter()
        .flat_map(|block| block.rows)
        .filter_map(|row| Some((row.clone(), row.iter().filter_map(|i| own.get(*i)).map(|l| l.rect).reduce(super::union)?)))
        .collect();
    boxes.sort_by(|a, b| {
        let level = (a.1[1] + a.1[3] - b.1[1] - b.1[3]).abs() < 0.5 * (a.1[3] - a.1[1]).min(b.1[3] - b.1[1]);
        if level { a.1[0].total_cmp(&b.1[0]) } else { (b.1[1] + b.1[3]).total_cmp(&(a.1[1] + a.1[3])) }
    });
    let mut letters: Vec<Letter> = Vec::new();
    let mut places: Vec<[f64; 4]> = Vec::new();
    for (row, rect) in boxes {
        match places.last_mut().filter(|last| rect[1].max(last[1]) < rect[3].min(last[3]) - 0.5 * (rect[3] - rect[1]).min(last[3] - last[1])) {
            Some(last) => *last = super::union(*last, rect),
            None => places.push(rect),
        }
        for s in row.iter().filter_map(|i| own.get(*i)).flat_map(|line| &line.ops).filter_map(|op| by_op.get(op)) {
            let cells = decor::cells(s);
            let inked = s.text.chars().zip(cells).filter(|(c, _)| !c.is_whitespace());
            letters.extend(inked.map(|(is, (from, to))| Letter { is, cell: [from, to], row: places.len() - 1 }));
        }
    }
    let chars: Vec<char> = draft.chars().collect();
    let found = matched(&chars, &letters)?;
    if letters.is_empty() {
        // Nothing is left of it: its place is where the first row was.
        let first = source.rows.first()?.iter().filter_map(|i| lines.get(*i)).map(|l| l.rect).reduce(super::union)?;
        places = vec![first];
    }
    Some(Rows { chars: &chars, letters: &letters, found: &found, places: &places, out: Vec::new() }.fill())
}

/// Which of `letters` each of `chars` is; spaces and breaks are none. `None` when they aren't the same ones.
fn matched(chars: &[char], letters: &[Letter]) -> Option<Vec<Option<usize>>> {
    let mut at = 0;
    let found = chars.iter().enumerate().map(|(i, c)| {
        if c.is_whitespace() {
            return Some(None);
        }
        if letters.get(at).is_some_and(|letter| letter.is == *c) {
            at += 1;
            return Some(Some(at - 1));
        }
        // A hyphen that parted a word at the end of a row goes when the word is whole again.
        (*c == '-' && chars.get(i + 1) == Some(&'\n')).then_some(None)
    });
    let found = found.collect::<Option<Vec<_>>>()?;
    (at == letters.len()).then_some(found)
}

/// Puts the characters of a draft in rows.
struct Rows<'r> {
    chars: &'r [char],
    letters: &'r [Letter],
    /// The letter each character is.
    found: &'r [Option<usize>],
    /// The boxes of the rows of letters.
    places: &'r [[f64; 4]],
    out: Vec<DraftRow>,
}

impl Rows<'_> {
    fn fill(mut self) -> Vec<DraftRow> {
        let mut at = 0;
        // The row of letters that was last filled.
        let mut above: Option<usize> = None;
        while at < self.chars.len() {
            let Some(letter) = self.found.get(at).copied().flatten().and_then(|i| self.letters.get(i)) else {
                let end = (at..self.chars.len()).find(|i| self.found.get(*i).is_some_and(Option::is_some));
                let next = end.and_then(|end| self.found.get(end).copied().flatten()).and_then(|i| self.letters.get(i));
                self.between(at..end.unwrap_or(self.chars.len()), above, next.map(|letter| (letter.row, letter.cell[0])));
                at = end.unwrap_or(self.chars.len());
                continue;
            };
            if above != Some(letter.row) {
                // Spaces before it may have begun its row.
                if self.out.last().is_none_or(|row| row.chars.end != at || !self.is_at(row, letter.row)) {
                    self.begin(at, letter.row);
                }
                above = Some(letter.row);
            }
            self.push(letter.cell);
            at += 1;
        }
        if self.out.is_empty() {
            self.begin(0, 0);
        }
        self.out
    }

    fn place(&self, row: usize) -> [f64; 4] {
        self.places.get(row).or(self.places.last()).copied().unwrap_or([0.0; 4])
    }

    fn is_at(&self, row: &DraftRow, place: usize) -> bool {
        (row.bottom - self.place(place)[1]).abs() < 1e-6
    }

    /// A row at the place of the row of letters `row`, which starts with character `at`.
    fn begin(&mut self, at: usize, row: usize) {
        let [left, bottom, _, top] = self.place(row);
        self.out.push(DraftRow { chars: at..at, cells: Vec::new(), left, bottom, top });
    }

    fn push(&mut self, cell: [f64; 2]) {
        if let Some(row) = self.out.last_mut() {
            row.cells.push(cell);
            row.chars.end += 1;
        }
    }

    /// The end of the last row.
    fn pen(&self) -> f64 {
        self.out.last().map_or(0.0, |row| row.cells.last().map_or(row.left, |cell| cell[1]))
    }

    /// Characters `range`, which show nothing: between row `above` and the next letter, which is in row `next.0` and starts
    /// at `next.1`.
    fn between(&mut self, range: Range<usize>, above: Option<usize>, next: Option<(usize, f64)>) {
        if let (Some(above), Some((row, start))) = (above, next)
            && above == row
        {
            // On one row, they share what is between its letters.
            let (from, each) = (self.pen(), (start - self.pen()) / range.len().max(1) as f64);
            (0..range.len()).for_each(|i| self.push([from + each * i as f64, from + each * (i + 1) as f64]));
            return;
        }
        let breaks: Vec<usize> = range.clone().filter(|i| self.chars.get(*i) == Some(&'\n')).collect();
        // Rows without letters stand between the two, or go on below the last.
        let empty = breaks.len().saturating_sub(usize::from(above.is_some() && next.is_some()));
        let [_, bottom, _, top] = self.place(above.or(next.map(|(row, _)| row)).unwrap_or(0));
        let step = match (above, next) {
            (Some(_), Some((row, _))) => (bottom - self.place(row)[1]) / (empty + 1) as f64,
            _ => 1.2 * (top - bottom),
        };
        let wide = 0.25 * (top - bottom);
        let mut at = range.start;
        if above.is_none() {
            // The first letter's row is the last of these.
            let left = next.map_or(self.place(0)[0], |(_, start)| start);
            let up = step * breaks.len() as f64;
            self.out.push(DraftRow { chars: at..at, cells: Vec::new(), left, bottom: bottom + up, top: top + up });
        }
        for (n, end) in breaks.iter().copied().chain(std::iter::once(range.end)).enumerate() {
            let last = n == breaks.len();
            for _ in at..end {
                let pen = self.pen();
                self.push([pen, pen + if last && next.is_some() { 0.0 } else { wide }]);
            }
            if last {
                break;
            }
            at = end + 1;
            let from = self.out.last().map_or([0.0; 3], |row| [row.left, row.bottom, row.top]);
            let below = match next {
                Some((row, _)) if n + 1 == breaks.len() => {
                    let [left, bottom, _, top] = self.place(row);
                    [left, bottom, top]
                }
                _ => [from[0], from[1] - step, from[2] - step],
            };
            self.out.push(DraftRow { chars: at..at, cells: Vec::new(), left: below[0], bottom: below[1], top: below[2] });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Letters 10 wide on rows 20 apart: one row for each of `rows`, where a space takes 5.
    fn laid(rows: &[&str]) -> (Vec<Letter>, Vec<[f64; 4]>) {
        let (mut letters, mut places) = (Vec::new(), Vec::new());
        for (row, text) in rows.iter().enumerate() {
            let bottom = 100.0 - 20.0 * row as f64;
            let mut pen = 50.0;
            for is in text.chars() {
                let wide = if is == ' ' { 5.0 } else { 10.0 };
                if is != ' ' {
                    letters.push(Letter { is, cell: [pen, pen + wide], row });
                }
                pen += wide;
            }
            places.push([50.0, bottom, pen, bottom + 12.0]);
        }
        (letters, places)
    }

    /// What `draft` is in rows when the page shows `rows`: each row's characters, where it starts and ends and its bottom.
    fn filled(draft: &str, rows: &[&str]) -> Vec<(String, f64, f64, f64)> {
        let (letters, places) = laid(rows);
        let chars: Vec<char> = draft.chars().collect();
        let found = matched(&chars, &letters).expect("the same letters");
        let out = Rows { chars: &chars, letters: &letters, found: &found, places: &places, out: Vec::new() }.fill();
        assert!(out.windows(2).all(|r| r[0].chars.end <= r[1].chars.start), "{out:?}");
        let text = |row: &DraftRow| chars[row.chars.clone()].iter().collect::<String>();
        let end = |row: &DraftRow| row.cells.last().map_or(row.left, |cell| cell[1]);
        out.iter().map(|row| (text(row), row.left, end(row), row.bottom)).collect()
    }

    #[test]
    fn characters_go_where_their_letters_are() {
        let row = |text: &str, end: f64, bottom: f64| (text.to_owned(), 50.0, end, bottom);
        assert_eq!(filled("ab cd\nef", &["ab cd", "ef"]), [row("ab cd", 95.0, 100.0), row("ef", 70.0, 80.0)]);
        // The rows are others than the draft's breaks: a word went on below, and one came up.
        assert_eq!(filled("ab cd\nef", &["ab", "cd ef"]), [row("ab ", 70.0, 100.0), row("cd\nef", 95.0, 80.0)]);
        assert_eq!(filled("ab-\ncd", &["abcd"]), [row("ab-\ncd", 90.0, 100.0)], "the hyphen goes");
        // Letters on two rows without a space between.
        assert_eq!(filled("中文字", &["中文", "字"]), [row("中文", 70.0, 100.0), row("字", 60.0, 80.0)]);
    }

    #[test]
    fn rows_without_letters_have_a_place_too() {
        let row = |text: &str, end: f64, bottom: f64| (text.to_owned(), 50.0, end, bottom);
        assert_eq!(filled("ab\n\ncd", &["ab", "", "cd"]), [row("ab", 70.0, 100.0), row("", 50.0, 80.0), row("cd", 70.0, 60.0)]);
        let below = filled("ab\n", &["ab"]);
        assert_eq!((below.len(), below[1].0.as_str()), (2, ""));
        assert!((below[1].3 - (100.0 - 1.2 * 12.0)).abs() < 1e-9, "{below:?}");
        assert_eq!(filled("ab  ", &["ab"])[0].2, 76.0, "spaces typed last move the caret");
        let above = filled("\nab", &["ab"]);
        assert_eq!((above.len(), above[1].0.as_str(), above[1].3), (2, "ab", 100.0));
        assert!(above[0].3 > 100.0, "{above:?}");
    }

    #[test]
    fn other_letters_than_the_drafts_are_told() {
        let (letters, _) = laid(&["ab"]);
        assert!(matched(&['a', 'c'], &letters).is_none() && matched(&['a'], &letters).is_none());
    }
}
