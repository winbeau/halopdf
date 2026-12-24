//! Changing a few letters of a paragraph and nothing else. The letters around the change keep their
//! font, their codes and the distances between them: the operators that show them stay, but for the
//! change itself and the room it takes. A row that has no such room is left to the rewrites that lay
//! the paragraph out again. A line drawn along letters, or taken off, leaves all of them as they are.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use halopdf_content::{Matrix, Op};
use halopdf_cos::{Document, Object, PdfString};
use halopdf_fonts::pdf::Metrics;

use super::super::clips::{self, Edits};
use super::super::decor::{self, Span};
use super::super::fallback::stands_in;
use super::super::interp::{Carry, Shown, direction, interpret, to_frame};
use super::super::rewrite::{centred_reach, margin_reach};
use super::cells::{self, Anchor, Rules, anchor, entry_boxes, ink_boxes};
use super::grouping::opens_with_marker;
use super::reflow::Layout;
use super::styled::{NewLetters, prepare_letters};
use super::{
    BlockStyle, Decor, LineEdit, TextBlock, TextLine, coincident_ops, content_streams, group_blocks, is_centred, kept_words, page_dict,
    rewritten_contents, source_space, splice,
};

#[path = "in_place/flow.rs"]
mod flow;

use flow::{Column, Flow, Held, Line, Words, spare};

/// Text reads with a space where more than a fifth of an em is empty, so a gap that stands for one is
/// at least this wide (ems), and no word gap is narrowed past it.
const LEAST_SPACE: f64 = 0.22;

/// A change of a row: these characters of it become others.
#[derive(Clone, Debug, PartialEq)]
struct Hunk {
    old: Range<usize>,
    new: Vec<char>,
}

/// What turns the row `old` into `new`, word by word: a word is changed from its first other character
/// to its last.
fn hunks(old: &[char], new: &[char]) -> Option<Vec<Hunk>> {
    let words = |text: &[char]| {
        let mut out: Vec<Range<usize>> = Vec::new();
        for (i, c) in text.iter().enumerate() {
            let starts = i == 0 || (!c.is_whitespace() && text[i - 1].is_whitespace());
            match out.last_mut() {
                Some(word) if !starts => word.end = i + 1,
                _ => out.push(i..i + 1),
            }
        }
        out
    };
    let (from, to) = (words(old), words(new));
    let text = |text: &[char], words: &[Range<usize>]| words.iter().map(|w| text[w.clone()].to_vec()).collect::<Vec<_>>();
    let kept = kept_words(&text(old, &from), &text(new, &to))?;
    let mut out = Vec::new();
    let mut change = |was: Range<usize>, is: Range<usize>| {
        let (a, b) = (&old[was.clone()], &new[is]);
        let head = a.iter().zip(b).take_while(|(a, b)| a == b).count();
        let tail = a.iter().rev().zip(b.iter().rev()).take(a.len().min(b.len()) - head).take_while(|(a, b)| a == b).count();
        if head + tail < a.len().max(b.len()) {
            out.push(Hunk { old: was.start + head..was.end - tail, new: b[head..b.len() - tail].to_vec() });
        }
    };
    let (mut a, mut b) = (0, 0);
    for (word, stays) in from.iter().zip(&kept) {
        if let Some(is) = stays {
            change(a..word.start, b..to[*is].start);
            (a, b) = (word.end, to[*is].end);
        }
    }
    change(a..old.len(), b..new.len());
    Some(out)
}

/// A glyph of the row, as an operator shows it.
struct Glyph {
    bytes: Vec<u8>,
    /// The characters of the row's text it stands for: several for a ligature, none for a space the
    /// text doesn't have.
    chars: Range<usize>,
    blank: bool,
    /// Where it starts and ends along the baseline (user space).
    from: f64,
    to: f64,
    /// The show it is in, an index into the row's.
    show: usize,
    /// The entry of the row it is in, where the row is one of a table: entries are apart by more than words are.
    cell: usize,
}

/// What `/ActualText` says that the glyphs an operator shows are: macOS and browsers say so of each character whose font would have
/// it read as a radical that looks alike.
struct Said {
    /// The operators that open the sequence, which says it, and close it, and the last one in it that shows something.
    open: usize,
    close: usize,
    last: usize,
    /// The character each glyph is, where the operator is alone in the sequence and shows as many. Not known otherwise.
    chars: Option<Vec<char>>,
}

impl Said {
    /// Those of a page, by the operator that shows the glyphs, from its text as it is to be `read`.
    fn of(read: &[Shown], ops: &[Op], shown: &HashMap<usize, &Shown>) -> HashMap<usize, Said> {
        let mut out = HashMap::new();
        for s in read.iter().filter(|s| s.actual_text) {
            // The operators of the sequence, the last two of which open and close it.
            let Some((own, &[open, close])) = s.extra_ops.split_last_chunk::<2>() else { continue };
            let chars = || {
                // A list named in the resources may hold more, and be used again.
                ops.get(open)?.operands.get(1)?.as_dict()?;
                let metrics: &Metrics = &shown.get(&s.op)?.state.font.as_ref()?.1;
                let operand = ops.get(s.op)?.operands.last()?;
                let strings = operand.as_array().map_or(std::slice::from_ref(operand), Vec::as_slice).iter().filter_map(|piece| match piece {
                    Object::String(string) => Some(string),
                    _ => None,
                });
                let codes: Vec<_> = strings.flat_map(|string| metrics.codes(&string.bytes)).collect();
                let one = |code: u32| metrics.text_of(code).is_some_and(|text| text.chars().count() == 1);
                let chars: Vec<char> = s.text.chars().collect();
                (chars.len() == codes.len() && codes.iter().all(|(code, _)| one(*code)) && !s.logical_order).then_some(chars)
            };
            let chars = own.is_empty().then(chars).flatten();
            let last = own.iter().copied().fold(s.op, usize::max);
            for op in own.iter().chain([&s.op]) {
                out.insert(*op, Said { open, close, last, chars: chars.clone() });
            }
        }
        out
    }
}

/// A show operator of the row.
struct Show<'a> {
    shown: &'a Shown,
    line: usize,
    /// User-space units to one of text space along the baseline.
    unit: f64,
    from: f64,
    to: f64,
}

impl<'a> Show<'a> {
    fn of(shown: &'a Shown, line: usize) -> Show<'a> {
        let trm = shown.tm.then(&shown.state.ctm);
        let from = to_frame(direction(&trm), (shown.start_x, shown.baseline)).0;
        Show { shown, line, unit: trm.0[0].hypot(trm.0[1]), from, to: from }
    }

    /// Starts at `from` along the baseline, and `down` below it (user space).
    fn at(&self, from: f64, down: f64) -> Option<Op> {
        let (tm, ctm) = (self.shown.tm, self.shown.state.ctm);
        let (dx, dy) = direction(&tm.then(&ctm));
        let along = from - self.from;
        let by = Matrix([ctm.0[0], ctm.0[1], ctm.0[2], ctm.0[3], 0.0, 0.0]).invert()?.apply(along * dx + down * dy, along * dy - down * dx);
        let [a, b, c, d, e, f] = tm.0;
        Some(Op::new("Tm", [a, b, c, d, e + by.0, f + by.1].map(halopdf_content::num).to_vec()))
    }

    /// Moves the pen by `by` (user space), where letters are `narrow` times as wide.
    fn step(&self, by: f64, narrow: f64) -> Op {
        Op::new("TJ", vec![Object::Array(vec![self.number(by, narrow)])])
    }

    /// The `TJ` number that moves the pen by `by` (user space).
    fn number(&self, by: f64, narrow: f64) -> Object {
        let ts = &self.shown.state;
        halopdf_content::num((-by / self.unit * 1000.0 / (ts.size * ts.scale * narrow) * 1000.0).round() / 1000.0)
    }

    /// Sets how wide letters are to `narrow` times what they were here.
    fn scale(&self, narrow: f64) -> Op {
        Op::new("Tz", vec![halopdf_content::num((self.shown.state.scale * narrow * 1e5).round() / 1e3)])
    }
}

/// The row's shows and glyphs, matched with its text. `None` when they don't match, so that what a
/// change of the text means for the glyphs isn't known.
fn read_row<'a>(
    row: &[usize],
    lines: &[TextLine],
    ops: &[Op],
    shown: &HashMap<usize, &'a Shown>,
    said: &HashMap<usize, Said>,
    text: &[char],
) -> Option<(Vec<Show<'a>>, Vec<Glyph>)> {
    let (mut shows, mut glyphs): (Vec<Show>, Vec<Glyph>) = (Vec::new(), Vec::new());
    let mut at = 0;
    for index in row {
        for op in &lines.get(*index)?.ops {
            let Some(s) = shown.get(op).copied() else { continue };
            let ts = &s.state;
            let metrics: &Metrics = &ts.font.as_ref()?.1;
            let mut show = Show::of(s, *index);
            let (from, unit) = (show.from, show.unit);
            if ts.vertical.is_some() || !(unit.is_finite() && unit > 1e-9) || ts.size * ts.scale <= 1e-9 || !s.extra_ops.is_empty() {
                return None;
            }
            let mut says = match said.get(op) {
                Some(said) => Some(said.chars.as_ref()?.iter()),
                None => None,
            };
            let mut pen = 0.0;
            // As the reader takes them: the operand just before the operator.
            let operand = ops.get(*op)?.operands.last()?;
            for piece in operand.as_array().map_or(std::slice::from_ref(operand), Vec::as_slice) {
                match piece {
                    Object::String(string) => {
                        let mut start = 0;
                        for (code, len) in metrics.codes(&string.bytes) {
                            let own: Vec<char> = match &mut says {
                                Some(chars) => vec![*chars.next()?],
                                None => metrics.text_of(code)?.chars().collect(),
                            };
                            let blank = own.iter().all(|c| c.is_whitespace());
                            // A space the text has and no glyph shows is a gap.
                            while !own.is_empty() && !blank && text.get(at) == Some(&' ') && own.first() != Some(&' ') {
                                at += 1;
                            }
                            let here = text.get(at..at + own.len()) == Some(&own[..]);
                            if !here && !blank {
                                return None;
                            }
                            let chars = if here { at..at + own.len() } else { at..at };
                            at = chars.end;
                            let width = metrics.width(code) * ts.size;
                            let spacing = ts.char_spacing + if metrics.is_space(code, len) { ts.word_spacing } else { 0.0 };
                            let end = pen + (width + spacing) * ts.scale;
                            glyphs.push(Glyph {
                                bytes: string.bytes.get(start..start + len)?.to_vec(),
                                chars,
                                blank,
                                from: from + pen * unit,
                                to: from + end * unit,
                                show: shows.len(),
                                cell: 0,
                            });
                            (pen, start) = (end, start + len);
                        }
                    }
                    number => pen -= number.as_f64().unwrap_or(0.0) / 1000.0 * ts.size * ts.scale,
                }
            }
            show.to = from + pen * unit;
            shows.push(show);
        }
    }
    text.get(at..)?.iter().all(|c| c.is_whitespace()).then_some((shows, glyphs))
}

/// What a hunk does to the glyphs.
struct Change {
    /// The glyphs that go, or where the new letters come between two when none does.
    gone: Range<usize>,
    /// The characters of the row's text it takes the place of.
    chars: Range<usize>,
    new: Vec<char>,
    /// The show the new letters go in.
    show: usize,
    /// The source run whose font they are looked for in.
    source: usize,
    /// The entry of the row they are in.
    cell: usize,
}

/// The glyphs a hunk replaces: whole ligatures, whose other letters are then typed again.
fn change(hunk: &Hunk, text: &[char], glyphs: &[Glyph], shows: &[Show], lines: &[TextLine]) -> Option<Change> {
    let old = &hunk.old;
    let inside = |g: &Glyph| {
        if old.is_empty() { g.chars.start < old.start && old.start < g.chars.end } else { g.chars.start < old.end && g.chars.end > old.start }
    };
    let gone = match glyphs.iter().position(inside) {
        Some(first) => first..glyphs.iter().rposition(inside)? + 1,
        None => {
            let at = glyphs.iter().position(|g| g.chars.start >= old.start && !g.chars.is_empty()).unwrap_or(glyphs.len());
            at..at
        }
    };
    let covered = glyphs.get(gone.clone())?;
    let chars = covered.first().map_or(old.start, |g| g.chars.start.min(old.start))..covered.last().map_or(old.end, |g| g.chars.end.max(old.end));
    let new = [text.get(chars.start..old.start)?, &hunk.new, text.get(old.end..chars.end)?].concat();
    // Letters typed at the end of a word belong to it, not to the word after the gap.
    let before = gone.start.checked_sub(1).and_then(|i| glyphs.get(i));
    let home = covered.first().or(before.filter(|g| g.chars.end == chars.start)).or(glyphs.get(gone.end)).or(before)?;
    // Beside letters an earlier edit drew in another font, the paragraph's own font is still the one.
    let generated = |line: usize| lines.get(line).is_none_or(stands_in);
    let own = shows.get(home.show)?.line;
    let near = |line: &usize| shows.iter().position(|s| s.line == *line).map(|at| at.abs_diff(home.show));
    let others = || shows.iter().map(|s| s.line).filter(|l| !generated(*l)).min_by_key(near);
    let source = if generated(own) { others().unwrap_or(own) } else { own };
    Some(Change { gone, chars, new, show: home.show, source, cell: home.cell })
}

/// Whether a glyph's shape depends on the letters beside it, or the text isn't written left to right.
fn contextual(text: &[char]) -> bool {
    let text: String = text.iter().collect();
    halopdf_fonts::source_shaping::required(&text) || text.chars().any(|c| crate::bidi::is_rtl(c) || matches!(u32::from(c), 0x0300..=0x036F))
}

/// What a changed row shows, in order: a glyph that stays, new letters in one font, or a space.
#[derive(Clone)]
struct Item {
    bytes: Vec<u8>,
    /// The font of new letters.
    font: Option<String>,
    blank: bool,
    /// The row of the page it is written with, and the show of it, an index into that row's.
    source: usize,
    show: usize,
    /// Where it starts and ends along the baseline (user space).
    from: f64,
    to: f64,
    /// The character of the text of its row it starts at, and that of the new text of row `source`.
    at: usize,
    own: usize,
    /// The entry of row `source` it is in.
    cell: usize,
}

/// A row of the page: how its operators show it, and what it is to show.
struct Row<'a> {
    shows: Vec<Show<'a>>,
    glyphs: Vec<Glyph>,
    line: Line,
    changed: bool,
    /// The first glyph that changes.
    first: usize,
    /// Where its ink started and ended, and that of each of its entries.
    was: (f64, f64),
    cells: Vec<(f64, f64)>,
    /// The size of its letters, and how wide a space is that no glyph shows, along the baseline.
    em: f64,
    space: f64,
}

impl Row<'_> {
    /// How the font of show `show` shows a space, if it does, and how far that moves the pen (user space).
    fn blank(&self, show: usize) -> Option<(Vec<u8>, f64)> {
        let show = self.shows.get(show)?;
        let ts = &show.shown.state;
        let metrics: &Metrics = &ts.font.as_ref()?.1;
        let bytes = metrics.encode(" ")?;
        let spacing = |code, len| ts.char_spacing + if metrics.is_space(code, len) { ts.word_spacing } else { 0.0 };
        let wide: f64 = metrics.codes(&bytes).iter().map(|(code, len)| metrics.width(*code) * ts.size + spacing(*code, *len)).sum();
        Some((bytes, wide * ts.scale * show.unit))
    }
}

/// What the rows of a paragraph are read from.
struct Source<'s, 'a> {
    block: &'s TextBlock,
    lines: &'s [TextLine],
    ops: &'s [Op],
    shown: &'s HashMap<usize, &'a Shown>,
    said: &'s HashMap<usize, Said>,
}

impl<'a> Source<'_, 'a> {
    fn members(&self, row: usize) -> Vec<&TextLine> {
        self.block.rows.get(row).into_iter().flatten().filter_map(|i| self.lines.get(*i)).collect()
    }

    /// The operators that show row `row`, and those of drawings on top of it (fake bold).
    fn shown_by(&self, row: usize) -> (HashSet<usize>, HashSet<usize>) {
        let members = self.members(row);
        (members.iter().flat_map(|l| l.ops.iter().copied()).collect(), coincident_ops(self.lines, &members))
    }

    /// Row `row`, whose text is `old`, as the page shows it. `None` when its glyphs can't be told apart, or another drawing of it
    /// would go on showing the old text.
    fn read(&self, row: usize, old: &[char], space: &dyn Fn(&Metrics) -> f64) -> Option<Row<'a>> {
        let plain = |l: &&TextLine| l.decodable && !(l.visual_order || l.logical_order || l.clips) && l.unreadable_mode.is_none();
        let (own, copies) = self.shown_by(row);
        if !self.members(row).iter().all(plain) || !copies.is_subset(&own) || contextual(old) {
            return None;
        }
        let (shows, mut glyphs) = read_row(self.block.rows.get(row)?, self.lines, self.ops, self.shown, self.said, old)?;
        let em = shows.iter().map(|s| s.shown.state.size * s.shown.state.scale * s.unit).fold(0.0, f64::max);
        let mut cells: Vec<(f64, f64)> = Vec::new();
        for g in &mut glyphs {
            if !g.blank {
                match cells.last_mut().filter(|cell| g.from - cell.1 < cells::APART * em) {
                    Some(cell) => cell.1 = g.to,
                    None => cells.push((g.from, g.to)),
                }
            }
            g.cell = cells.len().saturating_sub(1);
        }
        let was = (cells.first()?.0, cells.last()?.1);
        // As wide as the row's own, unless those are stretched.
        let natural = shows.first().and_then(|s| Some(space(&s.shown.state.font.as_ref()?.1))).unwrap_or(0.25).max(LEAST_SPACE) * em;
        let gap = Setting::of(&glyphs).gap.filter(|gap| (LEAST_SPACE * em..1.4 * natural).contains(gap));
        let items = glyphs.iter().map(|g| Item::stays(g, row, 0.0, 0)).collect();
        let line = Line { text: old.to_vec(), items, ..Line::default() };
        Some(Row { shows, line, changed: false, first: glyphs.len(), was, cells, em, space: gap.unwrap_or(natural), glyphs })
    }
}

/// Takes row `r`, whose letters are as they were, `down` with all that shows it. Whether it goes anywhere.
fn move_row(source: &Source<'_, '_>, r: usize, down: f64, edits: &mut Edits) -> Option<bool> {
    let moved = down.abs() > 1e-6;
    if moved {
        let (own, copies) = source.shown_by(r);
        own.union(&copies).try_for_each(|op| move_show(*op, source.ops, (source.shown, source.said), down, edits))?;
    }
    Some(moved)
}

/// Whether nothing but letters, and the lines drawn along them, is to change, of text that is seen.
fn only_letters(block: &TextBlock, draft: &str, style: &BlockStyle) -> bool {
    // The ranges to draw lines along count the draft's own bytes.
    let counted = !draft.contains('\r') || style.ranges.is_empty();
    let looks = BlockStyle { sources: Vec::new(), ..decor::without(style) };
    looks == BlockStyle::default() && !block.invisible && counted && super::styled::validated_ranges(draft, style).is_ok()
}

/// Rewrites only what `draft` changes, when its text can be told apart glyph by glyph. A row with no room for the change shares
/// its words out with the rows it goes on in ([`flow`]). `None` when that can't be done: nothing is changed then.
pub(in crate::text) fn rewrite_in_place(
    doc: &mut Document,
    page: usize,
    block: &TextBlock,
    lines: &[TextLine],
    draft: &str,
    style: &BlockStyle,
    max_glyphs: usize,
) -> Option<LineEdit> {
    if !only_letters(block, draft, style) {
        return None;
    }
    let draft = &draft.replace("\r\n", "\n");
    let rows = |text: &str| -> Vec<Vec<char>> { text.split('\n').map(|row| row.chars().collect()).collect() };
    let (old, new) = (rows(&block.editor_text), rows(draft));
    let decor_rows = |rows: &[Vec<char>], decor: Vec<Decor>| -> Vec<Vec<Decor>> {
        let mut decor = decor.into_iter();
        // Each row, and the break after it.
        rows.iter().map(|row| decor.by_ref().take(row.len() + 1).collect()).collect()
    };
    let was = decor_rows(&old, decor::kept(block, &block.editor_text));
    let is = decor_rows(&new, decor::wanted(block, draft, style));
    if old.len() != block.rows.len() || new.len() != old.len() {
        return None;
    }
    let p = page_dict(doc, page).ok()?;
    let mut res = p.dict.get(b"Resources").and_then(|r| doc.resolve(r).as_dict().cloned())?;
    let streams = content_streams(doc, &p.dict).ok()?;
    let pieces = crate::text::joined(&streams);
    let ops = pieces.parse().ops;
    let shown = interpret(doc, &ops, &res, &mut HashMap::new(), &mut Carry::new(), None, None).ok()?;
    let by_op: HashMap<usize, &Shown> = shown.iter().map(|s| (s.op, s)).collect();
    // As the reader takes it, with what `/ActualText` says it is, to tell the characters lines go along.
    let says = block.lines.iter().filter_map(|i| lines.get(*i)).any(|line| line.actual_text);
    let read = if says || was.iter().chain(&is).flatten().any(|d| d.any()) {
        let properties = res.get(b"Properties").and_then(|o| doc.dict(o)).unwrap_or_default();
        let mut carry = Carry::new();
        carry.cells = true;
        interpret(doc, &ops, &res, &mut HashMap::new(), &mut carry, None, Some(&properties)).ok()?
    } else {
        Vec::new()
    };
    let said = if says { Said::of(&read, &ops, &by_op) } else { HashMap::new() };
    let read: HashMap<usize, &Shown> = read.iter().map(|s| (s.op, s)).collect();
    // Sources that don't fit the text are an error, which the other rewrites give.
    super::styled::draft_sources(block, draft, style).ok()?;

    let source = Source { block, lines, ops: &ops, shown: &by_op, said: &said };
    let mut trial = doc.clone();
    let own_fonts = res.get(b"Font").and_then(|f| doc.dict(f)).unwrap_or_default();
    let mut fonts = own_fonts.clone();
    let mut substituted = None;
    let mut changed: Vec<Option<Row<'_>>> = Vec::with_capacity(old.len());
    for (r, (old, new)) in old.iter().zip(&new).enumerate() {
        let row = if old == new { None } else { Some(change_row(&source, r, (old, new), (&mut trial, &mut fonts), max_glyphs)?) };
        changed.push(row.map(|(row, stand_in)| {
            substituted = substituted.take().or(stand_in);
            row
        }));
    }
    let steps = Steps::of(block, lines)?;
    let mut narrow = vec![1.0; old.len()];
    let placed = if changed.iter().any(Option::is_some) {
        let space = |m: &Metrics| source_space(&trial, &fonts, m);
        let rooms = Rooms::of(doc, page, block, lines, p.crop(doc))?;
        let words = Words::of(lines.iter().map(|line| line.text.as_str()));
        let flow = Flow {
            soft: &rooms.soft,
            read: &|r| source.read(r, old.get(r)?, &space),
            column: rooms.column(),
            held: &|r| rooms.held(r),
            entry: &|r, cell| rooms.entry(r, cell),
            below: &|r| rooms.below(r, &steps),
            words,
        };
        flow.share_out(&mut changed, &mut narrow)?
    } else {
        (0..old.len()).map(|r| Line { place: Some(r), ..Line::default() }).collect()
    };
    let downs = steps.downs(&placed);
    let mut edits = HashMap::new();
    for (r, row) in changed.iter().enumerate() {
        let (was, is) = (was.get(r)?.get(..old.get(r)?.len())?, is.get(r)?.get(..new.get(r)?.len())?);
        let ruled = was.iter().chain(is).any(|d| d.any());
        let spans = match row {
            Some(row) => {
                let items = pieces_of(r, &placed, &downs, *steps.bases.get(r)?);
                write_row((&items, *narrow.get(r)?), row, &ops, (&by_op, &said), &mut edits)?;
                say_again(&items, row, new.get(r)?, &ops, &said, &mut edits)?;
                let span = |piece: &Piece<'_>| {
                    let (item, shown) = (piece.item, row.shows.get(piece.item.show)?.shown);
                    Some(Span { chars: item.own..item.own + 1, from: item.from, to: item.to, down: piece.down, shown })
                };
                if ruled { Some(items.iter().map(span).collect::<Option<Vec<_>>>()?) } else { None }
            }
            None => {
                let at = placed.iter().position(|line| line.place == Some(r))?;
                let down = steps.bases.get(r)? - downs.get(at)?;
                let moved = move_row(&source, r, down, &mut edits)?;
                if was != is || (moved && ruled) {
                    let mut spans = decor::spans(block, r, lines, &read, is)?;
                    spans.iter_mut().for_each(|span| span.down = down);
                    Some(spans)
                } else {
                    None
                }
            }
        };
        if let Some(spans) = spans {
            rule_row(&source.members(r), (&spans, is), &ops, &by_op, &mut edits)?;
        }
    }
    // Asked for the lines it has.
    if edits.is_empty() && old == new && (style.underline.is_some() || style.strike.is_some() || !style.ranges.is_empty()) {
        return Some(LineEdit::default());
    }
    let moves = placed.iter().zip(&downs).any(|(line, y)| line.place.and_then(|r| steps.bases.get(r)).is_none_or(|base| (base - y).abs() > 1e-6));
    if edits.is_empty() || (moves && painted_between(&ops, &edits, block, lines)) {
        return None;
    }
    if let ([_], Some(ink)) = (block.rows.as_slice(), placed.first().and_then(Line::ink))
        && meets_another(block, lines, ink)
    {
        set_off(&source.shown_by(0).0, &ops, &mut edits)?;
    }
    let new_fonts = fonts != own_fonts;
    res.set(b"Font".to_vec(), Object::Dict(fonts));
    // A row that got longer, or that went down, may need more room than the clip it is in.
    clips::for_edits(&trial, (&ops, &res), &shown, Vec::new(), &mut edits).ok()?;
    let data = splice(&pieces, &ops, |i| edits.remove(&i).unwrap_or((Vec::new(), true)));
    let contents = rewritten_contents(&mut trial, &streams, data).ok()?;
    let update = trial.update_dict(p.obj, |d| {
        d.set(b"Contents".to_vec(), contents);
        if new_fonts {
            d.set(b"Resources".to_vec(), Object::Dict(res));
        }
    });
    update.ok()?;
    *doc = trial;
    Some(LineEdit { substituted, ..LineEdit::default() })
}

/// Whether the row of `block`, which now stands in `ink` along its baseline, comes so close to other text beside it that the two would
/// be read as one row, which they weren't: a name that got longer in its cell, and the number in the next one.
fn meets_another(block: &TextBlock, lines: &[TextLine], ink: (f64, f64)) -> bool {
    /// What stands closer than this is read as one row (ems).
    const NEAR: f64 = 1.6;
    let own = |i: usize| block.lines.contains(&i);
    let Some(was) = ink_boxes(lines, &|i| !own(i)).into_iter().reduce(super::union) else { return false };
    let apart = |(from, to): (f64, f64), other: &[f64; 4]| (other[0] - to).max(from - other[2]);
    let level = |other: &&[f64; 4]| other[1].max(was[1]) < other[3].min(was[3]) - 0.5 * (was[3] - was[1]).min(other[3] - other[1]);
    let near = NEAR * block.size;
    ink_boxes(lines, &own).iter().filter(level).any(|other| apart(ink, other) < near && apart((was[0], was[2]), other) >= near)
}

/// Marks what the operators `shows` show as a paragraph of its own, when they stand in one text object.
fn set_off(shows: &HashSet<usize>, ops: &[Op], edits: &mut Edits) -> Option<()> {
    let (first, last) = (shows.iter().copied().min()?, shows.iter().copied().max()?);
    let parted = |op: &Op| matches!(op.op.as_slice(), b"BT" | b"ET" | b"q" | b"Q" | b"BMC" | b"BDC" | b"EMC");
    if ops.get(first..=last)?.iter().any(parted) {
        return Some(());
    }
    let (before, _) = edits.entry(first).or_insert((Vec::new(), true));
    before.insert(0, Op::new("BMC", vec![Object::name("P")]));
    let (after, keep) = edits.entry(last).or_insert((Vec::new(), true));
    if std::mem::replace(keep, false) {
        after.push(ops.get(last)?.clone());
    }
    after.push(Op::new("EMC", Vec::new()));
    Some(())
}

/// Row `r` with what turns its text `old` into `new` laid out where it was, and what stands in for its font in it.
fn change_row<'a>(
    source: &Source<'_, 'a>,
    r: usize,
    (old, new): (&[char], &[char]),
    (trial, fonts): (&mut Document, &mut halopdf_cos::Dict),
    max_glyphs: usize,
) -> Option<(Row<'a>, Option<String>)> {
    // An emptied row is one less, which is for the rewrites that lay the paragraph out.
    let emptied = new.iter().all(|c| c.is_whitespace());
    if emptied || contextual(new) {
        return None;
    }
    let mut row = source.read(r, old, &|m| source_space(trial, fonts, m))?;
    let (glyphs, shows, lines) = (&row.glyphs, &row.shows, source.lines);
    let hunks = hunks(old, new)?;
    // A tab or a break in the letters that change has no width of its own.
    if hunks.iter().flat_map(|h| &h.new).any(|c| *c != ' ' && (c.is_whitespace() || c.is_control())) {
        return None;
    }
    let changes: Vec<Change> = hunks.iter().map(|h| change(h, old, glyphs, shows, lines)).collect::<Option<_>>()?;
    if changes.windows(2).any(|c| c[0].gone.end > c[1].gone.start || c[0].chars.end > c[1].chars.start) {
        return None;
    }
    let typed: Vec<(&[char], usize)> = changes.iter().map(|c| (c.new.as_slice(), c.source)).collect();
    let letters = prepare_letters(trial, fonts, source.block, lines, &typed, max_glyphs).ok()?;
    let space = |m: &Metrics| source_space(trial, fonts, m);
    let items = lay_out(&changes, (glyphs, shows), &letters, &space, r)?;
    (row.changed, row.first) = (true, changes.first().map_or(0, |c| c.gone.start));
    row.line = Line { text: new.to_vec(), items, ..Line::default() };
    Some((row, letters.substituted))
}

/// An item of a row of the page where it is to be.
struct Piece<'i> {
    item: &'i Item,
    /// How much further down than the row it comes from (user space).
    down: f64,
    /// A row starts with it that didn't before: how many spaces stand in the break.
    opens: Option<usize>,
    /// It goes on in a row that starts with letters of another one.
    joins: bool,
    /// Where the letters of another operator start that go on after it in its row.
    next: Option<f64>,
}

impl Piece<'_> {
    /// Whether it is written at a place of its own, not after the letter before it.
    fn is_elsewhere(&self) -> bool {
        self.down.abs() > 1e-6 || self.opens.is_some()
    }
}

/// The items of row `r` of the page, whose baseline is at `base`, in the rows `placed`, whose baselines are at `at`.
fn pieces_of<'i>(r: usize, placed: &'i [Line], at: &[f64], base: f64) -> Vec<Piece<'i>> {
    let mut out: Vec<Piece<'i>> = Vec::new();
    for (line, y) in placed.iter().zip(at) {
        let mut above = None;
        for (i, item) in line.items.iter().enumerate() {
            let joins = above.is_some_and(|above| above != item.source);
            above = Some(item.source);
            if item.source == r {
                let next = line.items.get(i + 1).filter(|next| (next.source, next.show) != (r, item.show)).map(|next| next.from);
                out.push(Piece { item, down: base - y, opens: line.opens.filter(|_| i == 0), joins, next });
            }
        }
    }
    out
}

/// Whether something is painted between the rows of a paragraph from its first changed one on, as a
/// background for each row is: a row moved down would go under the next one's.
fn painted_between(ops: &[Op], edits: &Edits, block: &TextBlock, lines: &[TextLine]) -> bool {
    let last = block.lines.iter().filter_map(|i| lines.get(*i)).flat_map(|l| l.ops.iter().copied()).max();
    let (Some(first), Some(last)) = (edits.keys().min().copied(), last) else { return false };
    // The lines drawn along its letters go down with them.
    let own: HashSet<usize> = block.lines.iter().filter_map(|i| lines.get(*i)).flat_map(|l| l.marks.iter().cloned().flatten()).collect();
    let paints =
        |op: &Op| op.inline.is_some() || matches!(op.op.as_slice(), b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"S" | b"s" | b"sh" | b"Do");
    ops.get(first..=last).is_some_and(|between| between.iter().enumerate().any(|(i, op)| paints(op) && !own.contains(&(first + i))))
}

/// Draws the lines of a row along its characters, at `spans`, in place of those it had.
fn rule_row(
    members: &[&TextLine],
    (spans, decor): (&[Span<'_>], &[Decor]),
    ops: &[Op],
    shown: &HashMap<usize, &Shown>,
    edits: &mut Edits,
) -> Option<()> {
    for op in members.iter().flat_map(|line| line.marks.iter().cloned().flatten()) {
        edits.insert(op, (Vec::new(), false));
    }
    // After the text object the row ends in, in the space that one is in.
    let last = members.iter().flat_map(|line| &line.ops).filter(|op| shown.contains_key(op)).max()?;
    let ctm = shown.get(last)?.state.ctm;
    let end = last + ops.get(*last..)?.iter().position(|op| op.is("ET"))?;
    let drawn = decor::row_ops(spans, decor, &ctm)?;
    if !drawn.is_empty() {
        edits.entry(end).or_insert_with(|| (vec![Op::new("ET", Vec::new())], false)).0.extend(drawn);
    }
    Some(())
}

/// Where a paragraph's rows are.
struct Steps {
    /// Where each row starts along the baseline, and its baseline.
    starts: Vec<f64>,
    bases: Vec<f64>,
    /// From one row's baseline to the next.
    step: f64,
}

impl Steps {
    fn of(block: &TextBlock, lines: &[TextLine]) -> Option<Steps> {
        let first = block.rows.iter().map(|row| row.first().and_then(|i| lines.get(*i))).collect::<Option<Vec<_>>>()?;
        let rows: Vec<(f64, f64)> = first.iter().map(|l| l.frame_origin()).collect();
        let least = rows.windows(2).map(|r| r[0].1 - r[1].1).filter(|v| *v > 0.0).fold(f64::INFINITY, f64::min);
        let step = if least.is_finite() { least } else { first.first()?.wrap_leading() };
        let (starts, bases) = rows.into_iter().unzip();
        Some(Steps { starts, bases, step })
    }

    /// Where the baselines of `lines` are: as far from one another as the rows of the page whose places they take, and a step
    /// below the one above for one put in between.
    fn downs(&self, lines: &[Line]) -> Vec<f64> {
        let base = |row: usize| self.bases.get(row).copied().unwrap_or(0.0);
        let mut y = base(0);
        let below = lines.iter().enumerate().map(|(i, line)| {
            y -= match line.place {
                _ if i == 0 => 0.0,
                Some(row) => base(row.saturating_sub(1)) - base(row),
                None => self.step,
            };
            y
        });
        below.collect()
    }

    /// Where a row put in after row `row` starts: as the one below it does, for a hanging indent.
    fn start_below(&self, row: usize) -> f64 {
        self.starts.get(row + 1).or(self.starts.get(row)).copied().unwrap_or(0.0)
    }
}

/// What room a paragraph has for its rows.
struct Rooms<'r> {
    block: &'r TextBlock,
    lines: &'r [TextLine],
    layout: Option<Layout>,
    /// How many spaces the break before each row stands for, when the row only goes on from the one above.
    soft: Vec<Option<usize>>,
    /// Where its rows start and end.
    whole: (f64, f64),
    crop: [f64; 4],
    /// Whether its rows keep their middle, and how far one alone may then reach to either side of it.
    centred: bool,
    reach: f64,
    /// Its rows end at one edge, as in a justified column.
    even: bool,
    rules: Rules,
}

/// Where the ink of a line starts and ends along its baseline.
fn extent(line: &TextLine) -> (f64, f64) {
    if line.upright() && !line.ink.is_empty() {
        line.ink.iter().fold((f64::MAX, f64::MIN), |e, ink| (e.0.min(ink[0]), e.1.max(ink[2])))
    } else {
        (line.frame[0], line.frame[2])
    }
}

fn wider(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    (a.0.min(b.0), a.1.max(b.1))
}

impl<'r> Rooms<'r> {
    fn of(doc: &Document, page: usize, block: &'r TextBlock, lines: &'r [TextLine], crop: [f64; 4]) -> Option<Rooms<'r>> {
        let first = block.lines.first().and_then(|i| lines.get(*i))?;
        let centred = first.upright() && is_centred(block, lines, 0.5 * (crop[0] + crop[2]), first.size);
        let whole = block.lines.iter().filter_map(|i| lines.get(*i)).map(extent).reduce(wider)?;
        let reach = centred_reach(block, lines, crop, [0.0, 0.0]);
        // Another row of the page that ends where the widest one does shows the edge of a column.
        let ends = lines.iter().filter(|l| (extent(l).1 - whole.1).abs() < 0.5).count();
        let layout = Layout::of(block, lines, crop);
        let texts: Vec<&str> = block.editor_text.split('\n').collect();
        let hangs = |row: usize| row.checked_sub(1).and_then(|above| texts.get(above)).is_some_and(|text| opens_with_marker(text.trim_start()));
        // Rows of a table end at one edge as well, and don't go on in one another.
        let entries: Vec<Vec<[f64; 4]>> =
            block.rows.iter().map(|row| entry_boxes(&row.iter().filter_map(|i| lines.get(*i)).cloned().collect::<Vec<_>>(), &|_| false)).collect();
        let table = |row: usize| row.checked_sub(1).and_then(|above| Some(cells::in_columns(entries.get(above)?, entries.get(row)?))) == Some(true);
        let soft = |row: usize| layout.as_ref().filter(|_| !table(row)).and_then(|layout| layout.goes_on(row, hangs(row)));
        let soft = (0..block.rows.len()).map(soft).collect();
        Some(Rooms { block, lines, layout, soft, whole, crop, centred, reach, even: ends > 1, rules: Rules::of(doc, page) })
    }

    fn row(&self, r: usize) -> Vec<&'r TextLine> {
        self.block.rows.get(r).into_iter().flatten().filter_map(|i| self.lines.get(*i)).collect()
    }

    /// Up to the page's margin along the baseline of `line`.
    fn margin(&self, line: &TextLine) -> f64 {
        let ([x0, y0, x1, y1], (dx, dy)) = (self.crop, line.direction());
        let (x, y) = (line.origin.x, line.origin.baseline);
        to_frame((dx, dy), (x, y)).0 + margin_reach(x, dx, x0, x1).min(margin_reach(y, dy, y0, y1))
    }

    /// The nearest text beside row `row` from `end` on, which it must not run into.
    fn beside(&self, row: &[&TextLine], end: f64) -> Option<f64> {
        let first = row.first()?;
        let ((dx, dy), touch) = (first.direction(), 0.2 * first.size);
        let level = |l: &&TextLine| {
            let d = l.direction();
            (d.0 - dx).hypot(d.1 - dy) < 1e-3
                && l.frame[0] >= end - touch
                && l.frame[3] > first.frame[1] + touch
                && l.frame[1] < first.frame[3] - touch
        };
        let own = |l: &&TextLine| row.iter().any(|own| std::ptr::eq(*own, *l));
        self.lines.iter().filter(level).filter(|l| !own(l)).map(|l| l.frame[0] - 0.5 * first.size).reduce(f64::min)
    }

    /// The column of the rows that go on in the next one.
    fn column(&self) -> Column {
        let goes_on = |r: &usize| self.soft.get(r + 1).copied().flatten().is_some();
        let full = (0..self.block.rows.len()).filter(goes_on).flat_map(|r| self.row(r)).map(|l| extent(l).1).reduce(f64::max);
        let told = self.layout.as_ref().filter(|layout| layout.is_told()).map(Layout::right);
        // Its last row can be the longest, but not where the others would have had room for one more word.
        let most = self.layout.as_ref().map_or(f64::INFINITY, Layout::most) - 0.5;
        let end = told.unwrap_or(self.whole.1.min(most)).max(full.unwrap_or(self.whole.1));
        let size = self.block.lines.first().and_then(|i| self.lines.get(*i)).map_or(0.0, |l| l.size);
        let free = (0..self.block.rows.len()).map(|r| self.row(r)).filter_map(|row| self.beside(&row, end)).fold(end + size, f64::min);
        let slack = if self.even { 0.0 } else { (free.min(most) - end).clamp(0.0, size) };
        let stretched = !self.centred && self.layout.as_ref().is_some_and(|layout| layout.stretched(self.block, self.lines, self.crop));
        if self.centred {
            // As wide as the widest may be, wherever its middle is.
            return Column { middle: Some((0.5 * (self.whole.0 + self.whole.1), self.whole.0)), end: self.whole.1, slack: 0.0, stretched };
        }
        Column { middle: None, end, slack, stretched }
    }

    /// Where the rows end when they are about as long, which may be the edge of a narrow column.
    fn narrow_column(&self) -> Option<f64> {
        let mut wide: Vec<f64> =
            (0..self.block.rows.len()).filter_map(|r| self.row(r).iter().map(|l| extent(l)).reduce(wider)).map(|e| e.1 - e.0).collect();
        wide.sort_by(f64::total_cmp);
        let alike = wide.len() > 1 && wide.iter().rev().nth(1).zip(wide.last()).is_some_and(|(next, widest)| *next > 0.85 * widest);
        alike.then_some(self.whole.1)
    }

    /// The paragraph of several long rows next to row `row` that starts where it does, or a little further left: where its rows
    /// start and end.
    fn neighbour(&self, row: &[&TextLine]) -> Option<(f64, f64)> {
        let first = row.first()?;
        let (rect, size) = (row.iter().map(|l| l.rect).reduce(super::union)?, first.size);
        let apart = |b: &TextBlock| (b.rect[1] - rect[3]).max(rect[1] - b.rect[3]).max(0.0);
        let blocks = group_blocks(self.lines);
        let like = blocks.iter().filter(|b| b.rows.len() > 1 && b.lines != self.block.lines && b.rotation.abs() < 0.5);
        let holds = |b: &&TextBlock| (-0.5 * size..2.6 * size).contains(&(rect[0] - b.rect[0])) && b.rect[2] - b.rect[0] > 12.0 * size;
        let near = like.filter(holds).filter(|b| apart(b) < 12.0 * size).min_by(|a, b| apart(a).total_cmp(&apart(b)))?;
        Some((near.rect[0], near.rect[2]))
    }

    /// The room row `r`, which stands by itself, may take, and where it is held in it.
    fn held(&self, r: usize) -> Option<Held> {
        let row = self.row(r);
        let first = *row.first()?;
        let (start, end) = row.iter().map(|l| extent(l)).reduce(wider)?;
        let (size, margin) = (first.size, self.margin(first));
        if !first.upright() {
            return Some(Held { anchor: Anchor::Left, start, end: margin, tight: false });
        }
        let rect = row.iter().map(|l| l.rect).reduce(super::union)?;
        let ink = [start, rect[1], end, rect[3]];
        let own = |i: usize| self.block.rows.get(r).is_some_and(|row| row.contains(&i));
        let others = ink_boxes(self.lines, &own);
        let cell = self.rules.around(ink);
        let column = anchor(ink, size, &self.rules, &others);
        if let Some((left, right)) = cell {
            let pad = (start - left).min(right - end).clamp(0.3, 0.15 * size);
            return Some(Held { anchor: column.unwrap_or(Anchor::Left), start: left + pad, end: right - pad, tight: true });
        }
        let middle = 0.5 * (start + end);
        if self.centred && column.is_none_or(|column| column == Anchor::Middle) {
            return Some(Held { anchor: Anchor::Middle, start: middle - self.reach, end: middle + self.reach, tight: false });
        }
        let level = |r: &&[f64; 4]| r[1] < ink[3] - 0.3 * size && r[3] > ink[1] + 0.3 * size;
        let before = others.iter().filter(level).filter(|r| r[2] <= start + 0.2 * size).map(|r| r[2] + 0.5 * size).reduce(f64::max);
        let after = self.beside(&row, end);
        let paragraph = self.neighbour(&row).filter(|(_, right)| *right >= end - 0.5);
        let anchor = column.unwrap_or(Anchor::Left);
        let most = [after, paragraph.map(|p| p.1), self.narrow_column()].into_iter().flatten().fold(margin, f64::min);
        // An entry of a table without rules.
        let entry = paragraph.is_none() && end - start < 12.0 * size && (before.is_some() || after.is_some());
        Some(Held { anchor, start: before.unwrap_or(f64::NEG_INFINITY).max(self.crop[0] + 36.0), end: most, tight: entry })
    }

    /// Where the entry of row `r` that stands from `from` to `to` is held in its column, if there is one.
    fn entry(&self, r: usize, (from, to): (f64, f64)) -> Option<Anchor> {
        let row = self.row(r);
        let first = row.first().filter(|l| l.upright())?;
        let rect = row.iter().map(|l| l.rect).reduce(super::union)?;
        let own = |i: usize| self.block.rows.get(r).is_some_and(|row| row.contains(&i));
        anchor([from, rect[1], to, rect[3]], first.size, &self.rules, &entry_boxes(self.lines, &own))
    }

    /// Where a row put in below row `r` starts.
    fn below(&self, r: usize, steps: &Steps) -> f64 {
        let row = self.row(r);
        let alone = self.block.rows.len() == 1 && row.first().is_some_and(|l| l.upright());
        let paragraph = if alone { self.neighbour(&row) } else { None };
        match (&self.layout, paragraph) {
            (_, Some((left, _))) => left,
            (Some(layout), _) if !alone => layout.body(r),
            _ => steps.start_below(r),
        }
    }
}

/// How the row's letters and words are set, where its operators say more than its font.
struct Setting {
    /// What is between two letters of a word beside their advances: letters set apart by their
    /// positions. Kerning is the exception among pairs, and doesn't count.
    tracking: f64,
    /// What is between two words, from ink to ink. `None` when the row is one word.
    gap: Option<f64>,
}

impl Setting {
    fn of(glyphs: &[Glyph]) -> Setting {
        let middle = |mut values: Vec<f64>| {
            values.sort_by(f64::total_cmp);
            values.get(values.len() / 2).copied()
        };
        let inked: Vec<&Glyph> = glyphs.iter().filter(|g| !g.blank).collect();
        let pairs = || inked.windows(2).map(|p| (p[1].chars.start > p[0].chars.end, p[1].from - p[0].to));
        Setting {
            tracking: middle(pairs().filter(|(apart, _)| !apart).map(|(_, d)| d).collect()).unwrap_or(0.0),
            // What is between two entries of a table isn't one.
            gap: middle(
                inked.windows(2).filter(|p| p[0].cell == p[1].cell && p[1].chars.start > p[0].chars.end).map(|p| p[1].from - p[0].to).collect(),
            ),
        }
    }
}

/// Lay the new letters out where the old ones were, and move what follows by the difference.
fn lay_out(
    changes: &[Change],
    (glyphs, shows): (&[Glyph], &[Show]),
    letters: &NewLetters,
    space: &dyn Fn(&Metrics) -> f64,
    row: usize,
) -> Option<Vec<Item>> {
    let setting = Setting::of(glyphs);
    let stay = |g: &Glyph, by: f64, longer: isize| Item::stays(g, row, by, longer);
    let mut items: Vec<Item> = Vec::with_capacity(glyphs.len());
    // How far what follows has moved, and how many characters longer the text before it is.
    let (mut shift, mut longer, mut next) = (0.0, 0isize, 0);
    for (change, names) in changes.iter().zip(&letters.fonts) {
        items.extend(glyphs.get(next..change.gone.start)?.iter().map(|g| stay(g, shift, longer)));
        next = change.gone.end;
        let show = shows.get(change.show)?;
        let ts = &show.shown.state;
        let em = ts.size * ts.scale * show.unit;
        let before = change.gone.start.checked_sub(1).and_then(|i| glyphs.get(i));
        let (after, gone) = (glyphs.get(change.gone.end), glyphs.get(change.gone.clone())?);
        // A gap between words the change leaves, and what a space glyph's neighbours add to it, stay as
        // wide as they are. Kerning belongs to the pair of letters that is no more.
        let gap_before = before.is_some_and(|b| b.blank || b.chars.end < change.chars.start || gone.first().is_some_and(|g| g.blank));
        let gap_after = after.is_some_and(|a| a.blank || a.chars.start > change.chars.end || gone.last().is_some_and(|g| g.blank));
        let first = gone.first().or(after);
        // Letters beside letters are as far from them as the row's are from one another.
        let beside = |typed: Option<&char>| if typed.is_some_and(|c| *c != ' ') { setting.tracking } else { 0.0 };
        let lead = match (before, first) {
            (Some(b), Some(f)) if gap_before => f.from - b.to,
            (Some(_), _) => beside(change.new.first()),
            _ => 0.0,
        };
        let trail = match (gone.last().or(before), after) {
            // The row starts with the word that came first in it now.
            (Some(_), Some(_)) if before.is_none() && change.new.is_empty() => 0.0,
            // The one gap an insertion is at is on one side of it.
            (Some(l), Some(a)) if gap_after && !(gone.is_empty() && gap_before) => a.from - l.to,
            (Some(_), Some(_)) if change.new.is_empty() && !gap_before => setting.tracking,
            (_, Some(_)) => beside(change.new.last()),
            _ => 0.0,
        };
        let mut pen = match (before, first) {
            (Some(b), _) => b.to + shift + lead,
            (None, Some(f)) => f.from + shift,
            _ => return None,
        };
        let typed_at = change.chars.start.saturating_add_signed(longer);
        let new = |i: usize, name: &String, bytes: Vec<u8>, blank: bool, from: f64, to: f64| Item {
            bytes,
            font: Some(name.clone()),
            blank,
            show: change.show,
            source: row,
            from,
            to,
            at: typed_at + i,
            own: typed_at + i,
            cell: change.cell,
        };
        for (i, (c, name)) in change.new.iter().zip(names).enumerate() {
            let m = letters.metrics.get(name)?;
            let bytes = m.encode(c.encode_utf8(&mut [0; 4]));
            let spacing = |code, len| ts.char_spacing + if m.is_space(code, len) { ts.word_spacing } else { 0.0 };
            let advance = |bytes: &[u8]| {
                m.codes(bytes).iter().map(|(code, len)| (m.width(*code) * ts.size + spacing(*code, *len)) * ts.scale).sum::<f64>() * show.unit
            };
            if *c == ' ' {
                let natural = bytes.as_deref().map_or_else(|| (space(m) * ts.size + ts.char_spacing) * ts.scale * show.unit, advance);
                let wide = setting.gap.unwrap_or(natural);
                match bytes {
                    Some(bytes) => {
                        let to = pen + advance(&bytes);
                        items.push(new(i, name, bytes, true, pen, to));
                        pen += wide;
                    }
                    // Without a glyph for it, one space can't be told from two.
                    None if change.new.get(i + 1) == Some(&' ') => return None,
                    None => pen += wide.max(LEAST_SPACE * em),
                }
                continue;
            }
            let bytes = bytes?;
            let to = pen + advance(&bytes);
            items.push(new(i, name, bytes, false, pen, to));
            pen = to + if change.new.get(i + 1).is_some_and(|c| *c != ' ') { setting.tracking } else { 0.0 };
        }
        shift = after.map_or(0.0, |a| pen + trail - a.from);
        longer += change.new.len() as isize - change.chars.len() as isize;
    }
    items.extend(glyphs.get(next..)?.iter().map(|g| stay(g, shift, longer)));
    Some(items)
}

impl Item {
    /// A glyph of row `source` that stays, `by` further on, in a text that is `longer` before it.
    fn stays(g: &Glyph, source: usize, by: f64, longer: isize) -> Item {
        let at = g.chars.start.saturating_add_signed(longer);
        Item { bytes: g.bytes.clone(), font: None, blank: g.blank, source, show: g.show, from: g.from + by, to: g.to + by, at, own: at, cell: g.cell }
    }
}

/// The items of a row that start a word after another, and how wide the gap before each is.
fn word_gaps(items: &[Item], em: f64) -> Vec<(usize, f64)> {
    let (mut gaps, mut last, mut space) = (Vec::new(), None, false);
    for (i, item) in items.iter().enumerate() {
        if item.blank {
            space = true;
            continue;
        }
        if let Some(to) = last
            && (space || item.from - to > 0.2 * em)
        {
            gaps.push((i, item.from - to));
        }
        (last, space) = (Some(item.to), false);
    }
    gaps
}

/// Take what the row has no room for before `end`, past which it may stick out by `slack`, from its word gaps; those from glyph
/// `first` on if they have enough, so that nothing before it moves. Whether that makes it fit.
fn fit(items: &mut [Item], first: usize, em: f64, (end, slack): (f64, f64)) -> bool {
    let Some(over) = items.iter().rfind(|i| !i.blank).map(|i| i.to - end) else { return true };
    if over <= slack.max(0.5) {
        return true;
    }
    let mut spare = spare(items, em);
    let sum = |gaps: &[(usize, f64)]| gaps.iter().map(|(_, spare)| spare).sum::<f64>();
    let after = spare.partition_point(|(i, _)| *i <= first);
    if sum(spare.get(after..).unwrap_or_default()) >= over {
        spare.drain(..after);
    }
    let all = sum(&spare);
    if all < over {
        return false;
    }
    let mut gaps = spare.into_iter().peekable();
    let mut by = 0.0;
    for (i, item) in items.iter_mut().enumerate() {
        by -= gaps.next_if(|(at, _)| *at == i).map_or(0.0, |(_, own)| own * over / all);
        (item.from, item.to) = (item.from + by, item.to + by);
    }
    true
}

/// Where a row of `text` may end: before these characters, each with how many spaces stand there.
fn breaks(text: &[char]) -> Vec<(usize, usize)> {
    let (mut out, mut at, mut spaces) = (Vec::new(), 0, 0);
    for word in text.split(|c| *c == ' ') {
        if !word.is_empty() {
            let word: String = word.iter().collect();
            for piece in crate::linebreak::pieces(&word) {
                if at > spaces {
                    out.push((at, spaces));
                }
                (at, spaces) = (at + piece.chars().count(), 0);
            }
        }
        (at, spaces) = (at + 1, spaces + 1);
    }
    out
}

/// The operators that show `row` as `pieces` have it, in place of its own, and what puts the text after it in the same text
/// object back where it was. `narrow` is how much narrower its letters are made.
fn write_row(
    (pieces, narrow): (&[Piece<'_>], f64),
    row: &Row<'_>,
    ops: &[Op],
    (shown, said): (&HashMap<usize, &Shown>, &HashMap<usize, Said>),
    edits: &mut Edits,
) -> Option<()> {
    let (glyphs, shows) = (&row.glyphs, &row.shows);
    let by_op: HashMap<usize, usize> = shows.iter().enumerate().map(|(k, s)| (s.shown.op, k)).collect();
    let (first, last) = (by_op.keys().min().copied()?, by_op.keys().max().copied()?);
    // How far the pen is from where the operators before would have left it (user space).
    let mut off: f64 = 0.0;
    let mut saved = Vec::new();
    for (i, op) in ops.iter().enumerate().skip(first) {
        match op.op.as_slice() {
            b"BT" | b"Td" | b"TD" | b"Tm" | b"T*" | b"'" | b"\"" => off = 0.0,
            b"q" => saved.push(off),
            b"Q" => off = saved.pop().unwrap_or(off),
            b"ET" if i > last => break,
            _ => {}
        }
        let Some(s) = shown.get(&i).copied() else { continue };
        let Some((k, show)) = by_op.get(&i).and_then(|k| Some((*k, shows.get(*k)?))) else {
            if off.abs() > 1e-6 {
                edits.insert(i, (vec![Show::of(s, 0).step(-off, 1.0)], true));
                off = 0.0;
            }
            continue;
        };
        let own: Vec<&Glyph> = glyphs.iter().filter(|g| g.show == k).collect();
        let here: Vec<&Piece<'_>> = pieces.iter().filter(|piece| piece.item.show == k).collect();
        let stays = |(piece, g): (&&Piece<'_>, &&Glyph)| {
            let here = piece.item.font.is_none() && !piece.is_elsewhere() && !piece.joins;
            here && (piece.item.from - g.from - off).abs() < 1e-6
        };
        // Nothing of it changes, and it is where it has to be.
        if narrow == 1.0 && here.len() == own.len() && here.iter().zip(&own).all(stays) {
            continue;
        }
        // Letters in a standard font read as part of the line around them. Letters drawn from a face
        // are a run of their own, which says what they are in.
        let standard = |font: &str| font.starts_with("PCEd");
        let drawn = |font: &str| font.starts_with("PC") && !standard(font);
        let new = || here.iter().filter_map(|piece| piece.item.font.as_deref());
        let mixed = s.edited.is_none() && new().any(standard) && !new().any(drawn);
        let mut writer = Writer::new(show, crate::text::dropped_side_effects(ops, i, false, None), show.from + off, narrow);
        if mixed {
            writer.out.push(Op::new("BMC", vec![Object::name("PCEdLine")]));
        }
        // A step of the pen inside a sequence that says what it shows would be part of what it shows.
        let moves = said.contains_key(&i) || here.iter().any(|piece| piece.is_elsewhere());
        let trailing = own.last().map_or(0.0, |g| show.to - g.to);
        // How far the pen moves on after the last letter.
        let left = if moves { 0.0 } else { trailing };
        let mut on: Option<f64> = None;
        for Piece { item, down, opens, joins, next } in here {
            if *joins {
                writer.flush();
                writer.out.extend([Op::new("BMC", vec![Object::name("PCRun")]), Op::new("EMC", Vec::new())]);
            }
            if moves && (on != Some(*down) || opens.is_some()) {
                writer.flush();
                writer.out.extend(opens.iter().flat_map(|spaces| soft_break(*spaces)));
                writer.out.push(show.at(item.from, *down)?);
                (writer.pen, on) = (item.from, Some(*down));
            }
            writer.show(item.from, item.to, &item.bytes, item.font.as_ref());
            // A space that the operators make wider than its place would reach under the word after it.
            if let Some(next) = next.filter(|next| item.blank && *next < item.to + left - 1e-6) {
                writer.array.push(show.number(next - left - item.to, narrow));
                writer.pen = next - left;
            }
        }
        let mut out = if moves {
            let mut out = writer.finish(0.0);
            out.extend(back_after(s, ops, said, edits));
            off = 0.0;
            out
        } else {
            off = writer.pen - own.last().map_or(show.to, |g| g.to);
            writer.finish(trailing)
        };
        if mixed {
            out.push(Op::new("EMC", Vec::new()));
        }
        edits.insert(i, (out, false));
    }
    Some(())
}

/// Has `/ActualText` say what the operators of `row`, whose text is `text`, show with `pieces`.
fn say_again(pieces: &[Piece<'_>], row: &Row<'_>, text: &[char], ops: &[Op], said: &HashMap<usize, Said>, edits: &mut Edits) -> Option<()> {
    for (k, show) in row.shows.iter().enumerate() {
        let Some((open, was)) = said.get(&show.shown.op).and_then(|said| Some((said.open, said.chars.as_ref()?))) else { continue };
        let now: String = pieces.iter().filter(|piece| piece.item.show == k).filter_map(|piece| text.get(piece.item.own)).collect();
        if now.chars().eq(was.iter().copied()) {
            continue;
        }
        let mut op = ops.get(open)?.clone();
        let mut properties = op.operands.get(1)?.as_dict()?.clone();
        properties.set(b"ActualText".to_vec(), Object::String(PdfString::text(&now)));
        *op.operands.get_mut(1)? = Object::Dict(properties);
        edits.insert(open, (vec![op], false));
    }
    Some(())
}

/// Says that the row after it goes on with the one before, which had no room for it.
fn soft_break(spaces: usize) -> [Op; 2] {
    let mut properties = halopdf_cos::Dict::new();
    properties.set(b"N".to_vec(), Object::Int(i64::try_from(spaces).unwrap_or(1)));
    [Op::new("BDC", vec![Object::name("PCSoft"), Object::Dict(properties)]), Op::new("EMC", Vec::new())]
}

/// Shows what operator `op` does as it does, `down` further down.
fn move_show(op: usize, ops: &[Op], (shown, said): (&HashMap<usize, &Shown>, &HashMap<usize, Said>), down: f64, edits: &mut Edits) -> Option<()> {
    let s = shown.get(&op).copied()?;
    if s.state.vertical.is_some() {
        return None;
    }
    let show = Show::of(s, 0);
    let operand = ops.get(op)?.operands.last()?.clone();
    let mut out = crate::text::dropped_side_effects(ops, op, false, None);
    out.push(show.at(show.from, down)?);
    out.push(Op::new(if operand.as_array().is_some() { "TJ" } else { "Tj" }, vec![operand]));
    out.extend(back_after(s, ops, said, edits));
    edits.insert(op, (out, false));
    Some(())
}

/// [`back_to_line`], where the operator of `s` is written again. In a sequence that says what is in it, the way of the pen would be
/// part of that: it goes back when the sequence is closed.
fn back_after(s: &Shown, ops: &[Op], said: &HashMap<usize, Said>, edits: &mut Edits) -> Vec<Op> {
    let back = back_to_line(s, ops);
    let Some(said) = said.get(&s.op) else { return back };
    if let Some(close) = ops.get(said.close).filter(|_| said.last == s.op && !back.is_empty()) {
        edits.insert(said.close, (std::iter::once(close.clone()).chain(back).collect(), false));
    }
    Vec::new()
}

/// Puts the pen and the line back where the operator of `s` left them, for what comes after it.
fn back_to_line(s: &Shown, ops: &[Op]) -> Vec<Op> {
    if ops.get(s.op + 1).is_none_or(|next| next.is("ET") || next.is("Tm")) {
        return Vec::new();
    }
    let end = Matrix([1.0, 0.0, 0.0, 1.0, s.advance, 0.0]).then(&s.tm);
    crate::text::reopen_text_object(s.tlm.0, end.0, Some(s.state.size), s.state.scale).into_iter().skip(1).collect()
}

/// Shows glyphs at given places, in one operator as long as the font stays.
struct Writer<'a> {
    show: &'a Show<'a>,
    out: Vec<Op>,
    array: Vec<Object>,
    pen: f64,
    /// The font in force, when it isn't the operator's own.
    font: Option<String>,
    /// How much narrower the letters are.
    narrow: f64,
}

impl<'a> Writer<'a> {
    /// Writes after `out`, with the pen at `pen`.
    fn new(show: &'a Show<'a>, mut out: Vec<Op>, pen: f64, narrow: f64) -> Writer<'a> {
        if narrow != 1.0 {
            out.push(show.scale(narrow));
        }
        Writer { show, out, array: Vec::new(), pen, font: None, narrow }
    }

    fn show(&mut self, from: f64, to: f64, bytes: &[u8], font: Option<&String>) {
        let own = self.show.shown.state.font.as_ref().map(|(name, _)| String::from_utf8_lossy(name).into_owned());
        let font = font.filter(|f| Some(*f) != own.as_ref()).cloned();
        if font != self.font {
            self.flush();
            let name = font.clone().or(own).unwrap_or_default();
            self.out.push(Op::new("Tf", vec![Object::name(&name), halopdf_content::num(self.show.shown.state.size)]));
            self.font = font;
        }
        if (from - self.pen).abs() > 1e-6 {
            // A move before the first letter is apart: what is shown starts at its letters.
            if self.array.is_empty() {
                self.out.push(self.show.step(from - self.pen, self.narrow));
            } else {
                self.array.push(self.show.number(from - self.pen, self.narrow));
            }
        }
        match self.array.last_mut() {
            Some(Object::String(last)) => last.bytes.extend_from_slice(bytes),
            _ => self.array.push(Object::String(PdfString::literal(bytes.to_vec()))),
        }
        self.pen = to;
    }

    /// The operators, back in the operator's own font, with the pen moved on by `trailing`.
    fn finish(mut self, trailing: f64) -> Vec<Op> {
        self.flush();
        if self.font.is_some()
            && let Some((name, _)) = &self.show.shown.state.font
        {
            self.out.push(Op::new("Tf", vec![Object::Name(name.clone()), halopdf_content::num(self.show.shown.state.size)]));
        }
        if self.narrow != 1.0 {
            self.out.push(self.show.scale(1.0));
        }
        if trailing.abs() > 1e-6 {
            self.out.push(self.show.step(trailing, 1.0));
        }
        self.out
    }

    fn flush(&mut self) {
        let mut shown = std::mem::take(&mut self.array);
        match shown.len() {
            0 => {}
            1 => self.out.push(Op::new("Tj", vec![shown.remove(0)])),
            _ => self.out.push(Op::new("TJ", vec![Object::Array(shown)])),
        }
    }
}
