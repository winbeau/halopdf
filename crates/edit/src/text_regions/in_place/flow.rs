//! Sharing the letters of changed rows out over the rows of their paragraph, as they were shown: a row with no room for its
//! last words gives them to the row it goes on in, and one that got much shorter takes the first words of that.

use std::collections::HashSet;

use super::super::cells::Anchor;
use super::super::reflow::spread;
use super::{Item, LEAST_SPACE, Row, breaks, fit, word_gaps};

/// How much shorter than its column a row is, in ems, that takes words from the next one: less is left as it is, so that a
/// small change stays one.
const SHORT: f64 = 2.0;

/// The narrowest letters are made to keep a row inside its cell.
const NARROWEST: f64 = 0.7;

/// A row as it is to be.
#[derive(Clone, Default)]
pub(super) struct Line {
    pub(super) text: Vec<char>,
    pub(super) items: Vec<Item>,
    /// The row of the page whose place it takes. `None` for one put in below the line before.
    pub(super) place: Option<usize>,
    /// It starts elsewhere in the text than a row did: how many spaces stand in the break before it.
    pub(super) opens: Option<usize>,
}

impl Line {
    /// Row `place` of the page, which stays as it is.
    fn of_page(place: usize) -> Line {
        Line { place: Some(place), ..Line::default() }
    }

    /// Where its ink starts and ends.
    pub(super) fn ink(&self) -> Option<(f64, f64)> {
        Some((self.items.iter().find(|i| !i.blank)?.from, self.items.iter().rfind(|i| !i.blank)?.to))
    }

    fn shift(&mut self, by: f64) {
        self.items.iter_mut().for_each(|item| (item.from, item.to) = (item.from + by, item.to + by));
    }

    fn starting_at(mut self, start: f64) -> Line {
        if let Some((from, _)) = self.ink() {
            self.shift(start - from);
        }
        self
    }

    /// The part before character `at`, without the `spaces` it ends with, and the rest.
    fn cut(self, at: usize, spaces: usize) -> (Line, Line) {
        let Line { mut text, items, place, opens } = self;
        let rest = text.split_off(at.min(text.len()));
        text.truncate(at.saturating_sub(spaces));
        let (mut head, mut tail): (Vec<Item>, Vec<Item>) = items.into_iter().partition(|item| item.at < at);
        // The spaces a row ends with are in the break after it.
        while spaces > 0 && head.last().is_some_and(|item| item.blank) {
            head.pop();
        }
        tail.iter_mut().for_each(|item| item.at -= at);
        (Line { text, items: head, place, opens }, Line { text: rest, items: tail, place: None, opens: Some(spaces) })
    }

    /// As many of its words as end before `edge`, and the rest. `None` when not even the first does.
    fn split(self, edge: f64) -> Option<(Line, Line)> {
        let end = |at: usize| self.items.iter().rfind(|item| item.at < at && !item.blank).map(|item| item.to);
        let fits = |(at, _): &(usize, usize)| end(*at).is_some_and(|end| end <= edge + 0.5);
        let (at, spaces) = breaks(&self.text).into_iter().take_while(fits).last()?;
        Some(self.cut(at, spaces))
    }

    /// This, and `next` after it: `spaces` stood in the break between them, and are as wide as `space` says each, which has the
    /// glyph for one, if the font does.
    fn followed_by(mut self, mut next: Line, spaces: usize, (space, glyph): (f64, Option<(Vec<u8>, f64)>), words: &Words) -> Line {
        if spaces == 0 && words.hyphenated(&self.text, &next.text) {
            self.text.pop();
            self.items.retain(|item| item.at < self.text.len());
        }
        let pen = self.items.last().map_or(0.0, |item| item.to);
        let from = next.items.first().map_or(0.0, |item| item.from);
        next.shift(pen + space * spaces as f64 - from);
        if let Some(((bytes, wide), last)) = glyph.zip(self.items.last().cloned()) {
            let blank = |i: usize| {
                let from = pen + space * i as f64;
                Item { bytes: bytes.clone(), font: None, blank: true, from, to: from + wide, at: self.text.len() + i, ..last.clone() }
            };
            let blanks: Vec<Item> = (0..spaces).map(blank).collect();
            self.items.extend(blanks);
        }
        self.text.extend(std::iter::repeat_n(' ', spaces));
        let before = self.text.len();
        next.items.iter_mut().for_each(|item| item.at += before);
        self.items.append(&mut next.items);
        self.text.append(&mut next.text);
        self
    }

    /// Sets its words `space` apart, whatever a row they come from was stretched by.
    fn even(&mut self, em: f64, space: f64) {
        let mut gaps = word_gaps(&self.items, em).into_iter().peekable();
        let mut moved = 0.0;
        for (i, item) in self.items.iter_mut().enumerate() {
            moved += gaps.next_if(|(at, _)| *at == i).map_or(0.0, |(_, gap)| space - gap);
            (item.from, item.to) = (item.from + moved, item.to + moved);
        }
    }

    /// Sets its words, or in writing without spaces its letters, a little further apart to end at `edge`. `space` is how far apart
    /// words are otherwise.
    fn stretch(&mut self, edge: f64, em: f64, space: f64) {
        /// The most a gap between words may get wider by, in ems: more than that isn't one row for a reader.
        const WIDEST: f64 = 1.0;
        self.even(em, space);
        let Some((_, end)) = self.ink() else { return };
        let apart = spread(&self.text, edge - end, |_| em);
        let widest = self.text.iter().zip(&apart).filter(|(c, _)| c.is_whitespace()).map(|(_, by)| *by).fold(0.0, f64::max);
        if edge <= end || widest > WIDEST * em {
            return;
        }
        let mut by = apart.iter();
        let (mut moved, mut at) = (0.0, 0);
        for item in &mut self.items {
            moved += by.by_ref().take(item.at.saturating_sub(at)).sum::<f64>();
            at = at.max(item.at);
            (item.from, item.to) = (item.from + moved, item.to + moved);
        }
    }
}

/// The words of the page, to tell a hyphen that only ends a row from one of the word.
pub(super) struct Words(HashSet<String>);

impl Words {
    pub(super) fn of<'t>(texts: impl Iterator<Item = &'t str>) -> Words {
        let word = |word: &str| word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        Words(texts.flat_map(str::split_whitespace).filter(|own| own.contains('-')).map(word).collect())
    }

    /// Whether `above` ends with a hyphen that is there only because its last word goes on in `below`.
    fn hyphenated(&self, above: &[char], below: &[char]) -> bool {
        let Some((&'-', head)) = above.split_last() else { return false };
        let inside = head.last().is_some_and(|c| c.is_lowercase()) && below.first().is_some_and(|c| c.is_lowercase());
        let start = above.iter().rposition(|c| c.is_whitespace()).map_or(0, |at| at + 1);
        let word: String = above.iter().skip(start).chain(below.iter().take_while(|c| !c.is_whitespace())).collect();
        inside && !self.0.contains(&word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase())
    }
}

/// The column that rows which go on in the next one fill.
pub(super) struct Column {
    /// The middle of its rows, when they are centred, and where the widest of them starts.
    pub(super) middle: Option<(f64, f64)>,
    /// Where they end, and how far past that one may stick out when they end unevenly.
    pub(super) end: f64,
    pub(super) slack: f64,
    /// They are stretched to end at one edge.
    pub(super) stretched: bool,
}

/// What a row that stands by itself may take of the baseline.
pub(super) struct Held {
    pub(super) anchor: Anchor,
    pub(super) start: f64,
    pub(super) end: f64,
    /// A rule or other text is there: it is narrowed before it goes over that.
    pub(super) tight: bool,
}

/// What there is to know for sharing out the rows of a paragraph.
pub(super) struct Flow<'f, 'a> {
    /// How many spaces the break before each row stands for, when the row only goes on from the one above.
    pub(super) soft: &'f [Option<usize>],
    pub(super) read: &'f dyn Fn(usize) -> Option<Row<'a>>,
    pub(super) column: Column,
    pub(super) held: &'f dyn Fn(usize) -> Option<Held>,
    /// How an entry of a row is held in its column, by where its ink starts and ends.
    pub(super) entry: &'f dyn Fn(usize, (f64, f64)) -> Option<Anchor>,
    /// Where a row put in below each row starts.
    pub(super) below: &'f dyn Fn(usize) -> f64,
    pub(super) words: Words,
}

impl<'a> Flow<'_, 'a> {
    /// The rows of the paragraph once what changes in `rows` is shared out. Rows it takes to more than those that change are
    /// read, and `narrow` says how much narrower the letters of a row get. `None` when a word is wider than the column.
    pub(super) fn share_out(&self, rows: &mut [Option<Row<'a>>], narrow: &mut [f64]) -> Option<Vec<Line>> {
        let mut out: Vec<Line> = Vec::with_capacity(rows.len());
        // What the row above had no room for, and whether the row gave its first words to that.
        let mut over: Option<Line> = None;
        let mut gave = None;
        for r in 0..rows.len() {
            if over.is_some() {
                self.ensure(rows, r).then_some(())?;
            }
            let Some(mut line) = rows.get_mut(r)?.as_mut().map(|row| std::mem::take(&mut row.line)) else {
                out.push(Line::of_page(r));
                continue;
            };
            if line.items.is_empty() {
                // All of it went up.
                continue;
            }
            line.place = Some(r);
            let goes_on = self.goes_on(rows, r);
            let row = rows.get(r)?.as_ref()?;
            let wraps = |row: usize| self.soft.get(row).copied().flatten().is_some();
            if !wraps(r) && !wraps(r + 1) {
                self.place_alone(line, r, row, narrow.get_mut(r)?, &mut out);
                continue;
            }
            let (em, size, came, changes) = (row.em, (row.em, row.space), over.is_some(), row.changed);
            let mut first = row.first;
            if let Some(above) = over.take() {
                let (opens, spaces) = (above.opens, self.soft.get(r).copied().flatten().unwrap_or(0));
                let glyph = above.items.last().and_then(|last| rows.get(last.source)?.as_ref()?.blank(last.show));
                line = Line {
                    place: Some(r),
                    opens,
                    ..above.starting_at(self.column.middle.map_or(row.was.0, |(_, start)| start)).followed_by(
                        line,
                        spaces,
                        (row.space, glyph),
                        &self.words,
                    )
                };
                first = 0;
            }
            // A row that stuck out may go on to.
            let mut end = if came { self.column.end } else { self.column.end.max(row.was.1) };
            if let Some((_, start)) = self.column.middle {
                line = line.starting_at(start);
                end = self.column.end.max(start + row.was.1 - row.was.0);
            }
            if fit(&mut line.items, first, em, (end, self.column.slack)) {
                let other = changes || came || gave == Some(r);
                let stretched = goes_on && other && self.column.stretched && self.column.end - line.ink()?.1 > 0.15 * em;
                if stretched {
                    line.even(em, row.space);
                }
                let short = changes && !came && self.column.end - line.ink()?.1 > SHORT * em;
                if goes_on && (short || gave == Some(r)) {
                    let last;
                    (gave, last) = self.pull(&mut line, r, rows);
                    if gave.is_some() && !last {
                        self.push(line, size, &mut out);
                        continue;
                    }
                }
                // One of justified text that has other words reaches the edge again, though none of the next one has room on it:
                // the paragraph would no longer look justified, and what is changed next wouldn't be.
                if stretched {
                    self.push(line, size, &mut out);
                } else {
                    out.push(self.held_in(line));
                }
                continue;
            }
            let (kept, rest) = line.split(self.column.end)?;
            self.push(kept, size, &mut out);
            if goes_on {
                over = Some(rest);
            } else {
                self.below(rest, r, size, &mut out)?;
            }
        }
        Some(out)
    }

    /// Whether row `r` can be read, which it then is.
    fn ensure(&self, rows: &mut [Option<Row<'a>>], r: usize) -> bool {
        let Some(row) = rows.get_mut(r) else { return false };
        if row.is_none() {
            *row = (self.read)(r);
        }
        row.is_some()
    }

    /// Whether the text of row `r` goes on in the next one, which can take words of it or give some.
    fn goes_on(&self, rows: &mut [Option<Row<'a>>], r: usize) -> bool {
        self.soft.get(r + 1).copied().flatten().is_some() && self.ensure(rows, r + 1)
    }

    /// A row that is full, or as full as its words let it be.
    fn push(&self, mut line: Line, (em, space): (f64, f64), out: &mut Vec<Line>) {
        if self.column.stretched {
            line.stretch(self.column.end, em, space);
        }
        out.push(self.held_in(line));
    }

    /// `line` over the middle of its column, if the rows are centred.
    fn held_in(&self, mut line: Line) -> Line {
        if let Some(((middle, _), (start, end))) = self.column.middle.zip(line.ink()) {
            line.shift(middle - 0.5 * (start + end));
        }
        line
    }

    /// Puts `rest` in rows of its own below row `r`.
    fn below(&self, rest: Line, r: usize, size: (f64, f64), out: &mut Vec<Line>) -> Option<()> {
        let start = self.column.middle.map_or_else(|| (self.below)(r), |(_, start)| start);
        let mut rest = rest.starting_at(start);
        while rest.ink()?.1 > self.column.end + 0.5 {
            let (kept, more) = rest.split(self.column.end)?;
            self.push(kept, size, out);
            rest = more.starting_at(start);
        }
        out.push(self.held_in(rest));
        Some(())
    }

    /// Takes the first words of the rows below row `r` that `line` has room for. The row that gave the last of them, and whether
    /// the paragraph ends with them.
    fn pull(&self, line: &mut Line, r: usize, rows: &mut [Option<Row<'a>>]) -> (Option<usize>, bool) {
        let mut gave = None;
        let mut from = r + 1;
        // Those of the last break inside a row that words were taken up to.
        let mut between = None;
        loop {
            // The spaces that stood between.
            let Some(spaces) = self.soft.get(from).copied().flatten().map(|own| between.unwrap_or(own)) else { return (gave, true) };
            let glyph = line.items.last().and_then(|last| rows.get(last.source)?.as_ref()?.blank(last.show));
            let Some(row) = rows.get_mut(from).and_then(Option::as_mut) else { return (gave, false) };
            let (at, after) = breaks(&row.line.text).first().copied().unwrap_or((row.line.text.len(), 0));
            let (piece, rest) = row.line.clone().cut(at, after);
            let longer = line.clone().followed_by(piece, spaces, (row.space, glyph), &self.words);
            if longer.ink().is_none_or(|ink| ink.1 > self.column.end + 0.5) {
                return (gave, false);
            }
            *line = longer;
            (gave, between) = (Some(from), Some(after));
            let empty = rest.ink().is_none();
            row.line = if empty { Line::default() } else { rest.starting_at(row.was.0) };
            if empty {
                (from, between) = (from + 1, None);
                self.ensure(rows, from);
            }
        }
    }

    /// Puts each entry of row `r` where its column holds it, so that those after one that changes stay. Whether there are such
    /// columns, and the entries have room in them.
    fn keep_columns(&self, line: &mut Line, r: usize, row: &Row<'a>) -> bool {
        let mut moves = Vec::with_capacity(row.cells.len());
        let mut columns = false;
        for (c, (start, end)) in row.cells.iter().copied().enumerate() {
            let own = || line.items.iter().filter(|item| item.cell == c && !item.blank);
            let Some((from, to)) = own().next().zip(own().next_back()).map(|(first, last)| (first.from, last.to)) else {
                moves.push(0.0);
                continue;
            };
            let (wide, anchor) = (to - from, (self.entry)(r, (start, end)));
            columns |= anchor.is_some();
            let at = match anchor.unwrap_or(Anchor::Left) {
                Anchor::Left => start,
                Anchor::Right => end - wide,
                Anchor::Middle => 0.5 * (start + end - wide),
            };
            // Clear of the entries beside it.
            let gap = 0.4 * row.em;
            let least = c.checked_sub(1).and_then(|c| row.cells.get(c)).map_or(f64::NEG_INFINITY, |cell| cell.1 + gap).min(start);
            let most = row.cells.get(c + 1).map_or(f64::INFINITY, |cell| cell.0 - gap).max(end);
            if wide > most - least {
                return false;
            }
            moves.push(at.min(most - wide).max(least) - from);
        }
        if columns {
            for item in &mut line.items {
                let by = moves.get(item.cell).copied().unwrap_or(0.0);
                (item.from, item.to) = (item.from + by, item.to + by);
            }
        }
        columns
    }

    /// Puts row `r`, which stands by itself, where it is held.
    fn place_alone(&self, mut line: Line, r: usize, row: &Row<'a>, narrow: &mut f64, out: &mut Vec<Line>) {
        if row.cells.len() > 1 && self.keep_columns(&mut line, r, row) {
            out.push(line);
            return;
        }
        let Some((held, (start, end))) = (self.held)(r).zip(line.ink()) else {
            out.push(line);
            return;
        };
        let (was, wide) = (row.was, end - start);
        // As much room as it had it has.
        let (least, most) = (held.start.min(was.0), held.end.max(was.1));
        let from = |wide: f64| match held.anchor {
            Anchor::Left => start,
            Anchor::Right => was.1 - wide,
            Anchor::Middle => {
                let from = 0.5 * (was.0 + was.1 - wide);
                if held.tight && wide <= most - least { from.clamp(least, most - wide) } else { from }
            }
        };
        let inside = |wide: f64| from(wide) >= least - 0.5 && from(wide) + wide <= most + 0.5;
        if inside(wide) {
            line.shift(from(wide) - start);
            out.push(line);
            return;
        }
        if held.anchor == Anchor::Left && fit(&mut line.items, row.first, row.em, (most, 0.0)) {
            out.push(line);
            return;
        }
        let room = match held.anchor {
            Anchor::Left => most - start,
            Anchor::Right => was.1 - least,
            Anchor::Middle => most - least,
        };
        if held.tight && room >= NARROWEST * wide {
            *narrow = room / wide;
            let place = |at: f64| from(room) + (at - start) * *narrow;
            line.items.iter_mut().for_each(|item| (item.from, item.to) = (place(item.from), place(item.to)));
            out.push(line);
            return;
        }
        // Rows as wide as there is room, each held as the one was.
        let left = if held.anchor == Anchor::Left { start } else { least };
        let edge = left + room.max(row.em);
        let mut rest = line.clone().starting_at(left);
        let mut lines = Vec::new();
        while rest.ink().is_some_and(|ink| ink.1 > edge + 0.5) {
            let Some((kept, more)) = rest.split(edge) else {
                // A word is wider than the room there is: it goes over what is beside it.
                line.shift(from(wide) - start);
                out.push(line);
                return;
            };
            lines.push(kept);
            rest = more.starting_at(if held.anchor == Anchor::Left { (self.below)(r) } else { left });
        }
        lines.push(rest);
        for mut own in lines {
            if let Some((start, end)) = own.ink().filter(|_| held.anchor != Anchor::Left) {
                own.shift(from(end - start) - start);
            }
            out.push(own);
        }
    }
}

/// How much narrower the word gaps of `items` can get, with how much each could give.
pub(super) fn spare(items: &[Item], em: f64) -> Vec<(usize, f64)> {
    word_gaps(items, em).into_iter().map(|(i, gap)| (i, (gap - LEAST_SPACE * em).max(0.0))).collect()
}
