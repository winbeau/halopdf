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
use super::styled::{NewLetters, prepare_letters};
use super::{
    BlockStyle, Decor, LineEdit, TextBlock, TextLine, coincident_ops, content_streams, is_centred, kept_words, page_dict, rewritten_contents,
    source_space, splice,
};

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

    /// Moves the pen by `by` (user space).
    fn step(&self, by: f64) -> Op {
        Op::new("TJ", vec![Object::Array(vec![self.number(by)])])
    }

    /// The `TJ` number that moves the pen by `by` (user space).
    fn number(&self, by: f64) -> Object {
        let ts = &self.shown.state;
        halopdf_content::num((-by / self.unit * 1000.0 / (ts.size * ts.scale) * 1000.0).round() / 1000.0)
    }
}

/// The row's shows and glyphs, matched with its text. `None` when they don't match, so that what a
/// change of the text means for the glyphs isn't known.
fn read_row<'a>(
    row: &[usize],
    lines: &[TextLine],
    ops: &[Op],
    shown: &HashMap<usize, &'a Shown>,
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
            let mut pen = 0.0;
            // As the reader takes them: the operand just before the operator.
            let operand = ops.get(*op)?.operands.last()?;
            for piece in operand.as_array().map_or(std::slice::from_ref(operand), Vec::as_slice) {
                match piece {
                    Object::String(string) => {
                        let mut start = 0;
                        for (code, len) in metrics.codes(&string.bytes) {
                            let text_of = metrics.text_of(code)?;
                            let own: Vec<char> = text_of.chars().collect();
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
    Some(Change { gone, chars, new, show: home.show, source })
}

/// Whether a glyph's shape depends on the letters beside it, or the text isn't written left to right.
fn contextual(text: &[char]) -> bool {
    let text: String = text.iter().collect();
    halopdf_fonts::source_shaping::required(&text) || text.chars().any(|c| crate::bidi::is_rtl(c) || matches!(u32::from(c), 0x0300..=0x036F))
}

/// What a changed row shows, in order: a glyph that stays, new letters in one font, or a space.
struct Item {
    bytes: Vec<u8>,
    /// The font of new letters.
    font: Option<String>,
    blank: bool,
    /// The show it is written in, an index into the row's.
    show: usize,
    /// Where it starts and ends along the baseline (user space).
    from: f64,
    to: f64,
    /// The character of the row's new text it starts at.
    at: usize,
    /// How many rows further down it goes, when the row has no room for it.
    row: usize,
}

/// The part of the baseline a row may take, and whether it keeps its centre.
struct Room {
    start: f64,
    end: f64,
    /// How far past `end` a row may stick out of a paragraph whose rows end unevenly.
    slack: f64,
    centred: bool,
}

/// Rewrites only what `draft` changes, when each changed row has room for it and its text can be told
/// apart glyph by glyph. `None` when not: nothing is changed then.
pub(in crate::text) fn rewrite_in_place(
    doc: &mut Document,
    page: usize,
    block: &TextBlock,
    lines: &[TextLine],
    draft: &str,
    style: &BlockStyle,
    max_glyphs: usize,
) -> Option<LineEdit> {
    if (BlockStyle { sources: Vec::new(), ..decor::without(style) }) != BlockStyle::default() || block.invisible {
        return None;
    }
    // The ranges to draw lines along count the draft's own bytes.
    if draft.contains('\r') && !style.ranges.is_empty() {
        return None;
    }
    super::styled::validated_ranges(draft, style).ok()?;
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
    let other_breaks = new.iter().flatten().any(|c| *c != ' ' && (c.is_whitespace() || c.is_control()));
    if old.len() != block.rows.len() || new.len() != old.len() || other_breaks {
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
    let read = if was.iter().chain(&is).flatten().any(|d| d.any()) {
        let properties = res.get(b"Properties").and_then(|o| doc.dict(o)).unwrap_or_default();
        let mut carry = Carry::new();
        carry.cells = true;
        interpret(doc, &ops, &res, &mut HashMap::new(), &mut carry, None, Some(&properties)).ok()?
    } else {
        Vec::new()
    };
    let read: HashMap<usize, &Shown> = read.iter().map(|s| (s.op, s)).collect();
    // Sources that don't fit the text are an error, which the other rewrites give.
    super::styled::draft_sources(block, draft, style).ok()?;
    let rooms = Rooms::of(block, lines, p.crop(doc))?;

    let mut trial = doc.clone();
    let own_fonts = res.get(b"Font").and_then(|f| doc.dict(f)).unwrap_or_default();
    let mut fonts = own_fonts.clone();
    let mut edits = HashMap::new();
    let mut substituted = None;
    let steps = Steps::of(block, lines)?;
    // How many rows the rows above have taken more than they did.
    let mut added = 0;
    for (r, ((row, old), new)) in block.rows.iter().zip(&old).zip(&new).enumerate() {
        let members: Vec<&TextLine> = row.iter().filter_map(|i| lines.get(*i)).collect();
        let (was, is) = (was.get(r)?.get(..old.len())?, is.get(r)?.get(..new.len())?);
        let ruled = was.iter().chain(is).any(|d| d.any());
        let copies = coincident_ops(lines, &members);
        let own: HashSet<usize> = members.iter().flat_map(|l| l.ops.iter().copied()).collect();
        if old == new {
            if added > 0 {
                own.union(&copies).try_for_each(|op| move_show(*op, &ops, &by_op, steps.down(added), &mut edits))?;
            }
            if was != is || (added > 0 && ruled) {
                let mut spans = decor::spans(block, r, lines, &read, is)?;
                spans.iter_mut().for_each(|span| span.row = added);
                rule_row(&members, (&spans, is), &steps, &ops, &by_op, &mut edits)?;
            }
            continue;
        }
        let plain = |l: &&TextLine| l.decodable && !(l.visual_order || l.logical_order || l.actual_text || l.clips) && l.unreadable_mode.is_none();
        // Another drawing of the row (fake bold) would go on showing the old text. An emptied row is one
        // less, which is for the rewrites that lay the paragraph out.
        let emptied = new.iter().all(|c| *c == ' ');
        if !members.iter().all(plain) || !copies.is_subset(&own) || contextual(old) || contextual(new) || emptied {
            return None;
        }
        let (shows, glyphs) = read_row(row, lines, &ops, &by_op, old)?;
        let changes: Vec<Change> = hunks(old, new)?.iter().map(|h| change(h, old, &glyphs, &shows, lines)).collect::<Option<_>>()?;
        if changes.windows(2).any(|c| c[0].gone.end > c[1].gone.start || c[0].chars.end > c[1].chars.start) {
            return None;
        }
        let typed: Vec<(&[char], usize)> = changes.iter().map(|c| (c.new.as_slice(), c.source)).collect();
        let letters = prepare_letters(&mut trial, &mut fonts, block, lines, &typed, max_glyphs).ok()?;
        let space = |m: &Metrics| source_space(&trial, &fonts, m);
        let room = rooms.of_row(&members, lines)?;
        let mut items = lay_out(&changes, &glyphs, &shows, &letters, &space)?;
        let em = shows.iter().map(|s| s.shown.state.size * s.shown.state.scale * s.unit).fold(0.0, f64::max);
        let first = changes.first().map_or(0, |c| c.gone.start);
        if !fit(&mut items, &glyphs, first, em, &room)? {
            let ink = || glyphs.iter().filter(|g| !g.blank);
            let middle = room.centred.then(|| Some(0.5 * (ink().next()?.from + ink().next_back()?.to)));
            let start = middle.map_or(Some(steps.start_below(r)), |_| Some(room.start))?;
            wrap(&mut items, &breaks(new), em, &room, start, middle.flatten(), rooms.even)?;
        }
        write_row((&items, &breaks(new)), &glyphs, &shows, &ops, &by_op, (&steps, added), &mut edits)?;
        if ruled {
            let span = |item: &Item| {
                let shown = shows.get(item.show)?.shown;
                Some(Span { chars: item.at..item.at + 1, from: item.from, to: item.to, row: added + item.row, shown })
            };
            let spans: Vec<Span> = items.iter().map(span).collect::<Option<_>>()?;
            rule_row(&members, (&spans, is), &steps, &ops, &by_op, &mut edits)?;
        }
        added += items.last().map_or(0, |i| i.row);
        substituted = substituted.or(letters.substituted);
    }
    // Asked for the lines it has.
    if edits.is_empty() && old == new && (style.underline.is_some() || style.strike.is_some() || !style.ranges.is_empty()) {
        return Some(LineEdit::default());
    }
    if edits.is_empty() || (added > 0 && painted_between(&ops, &edits, block, lines)) {
        return None;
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
    steps: &Steps,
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
    let drawn = decor::row_ops(spans, decor, steps.step, &ctm)?;
    if !drawn.is_empty() {
        edits.entry(end).or_insert_with(|| (vec![Op::new("ET", Vec::new())], false)).0.extend(drawn);
    }
    Some(())
}

/// Where a paragraph's rows are.
struct Steps {
    /// Where each row starts along the baseline.
    starts: Vec<f64>,
    /// From one row's baseline to the next.
    step: f64,
}

impl Steps {
    fn of(block: &TextBlock, lines: &[TextLine]) -> Option<Steps> {
        let first = block.rows.iter().map(|row| row.first().and_then(|i| lines.get(*i))).collect::<Option<Vec<_>>>()?;
        let rows: Vec<(f64, f64)> = first.iter().map(|l| l.frame_origin()).collect();
        let least = rows.windows(2).map(|r| r[0].1 - r[1].1).filter(|v| *v > 0.0).fold(f64::INFINITY, f64::min);
        let step = if least.is_finite() { least } else { first.first()?.wrap_leading() };
        Some(Steps { starts: rows.into_iter().map(|r| r.0).collect(), step })
    }

    fn down(&self, rows: usize) -> f64 {
        self.step * rows as f64
    }

    /// Where a row put in after row `row` starts: as the one below it does, for a hanging indent.
    fn start_below(&self, row: usize) -> f64 {
        self.starts.get(row + 1).or(self.starts.get(row)).copied().unwrap_or(0.0)
    }
}

/// What room a paragraph has for its rows.
struct Rooms {
    /// Where its rows start and end, when it has several: a row grows as far as the widest.
    column: Option<(f64, f64)>,
    crop: [f64; 4],
    /// Whether a row keeps its middle, and how far a row alone may then reach to either side of it.
    centred: bool,
    reach: f64,
    /// Its rows end at one edge, as in a justified column.
    even: bool,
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

impl Rooms {
    fn of(block: &TextBlock, lines: &[TextLine], crop: [f64; 4]) -> Option<Rooms> {
        let first = block.lines.first().and_then(|i| lines.get(*i))?;
        let centred = first.upright() && is_centred(block, lines, 0.5 * (crop[0] + crop[2]), first.size);
        let whole = block.lines.iter().filter_map(|i| lines.get(*i)).map(extent).reduce(wider)?;
        let reach = centred_reach(block, lines, crop, [0.0, 0.0]);
        // Another row of the page that ends where the widest one does shows the edge of a column.
        let ends = lines.iter().filter(|l| (extent(l).1 - whole.1).abs() < 0.5).count();
        Some(Rooms { column: (block.rows.len() > 1).then_some(whole), crop, centred, reach, even: ends > 1 })
    }

    /// A row alone grows up to the page's margin.
    fn of_row(&self, row: &[&TextLine], lines: &[TextLine]) -> Option<Room> {
        let centred = self.centred;
        let first = row.first()?;
        let ([x0, y0, x1, y1], (dx, dy)) = (self.crop, first.direction());
        let (x, y) = (first.origin.x, first.origin.baseline);
        let from = to_frame((dx, dy), (x, y)).0;
        let margin = from + margin_reach(x, dx, x0, x1).min(margin_reach(y, dy, y0, y1));
        if let Some((start, end)) = self.column {
            // Text beside the row, which it must not run into.
            let beside = |l: &&TextLine| {
                let (d, touch) = (l.direction(), 0.2 * first.size);
                (d.0 - dx).hypot(d.1 - dy) < 1e-3 && l.frame[0] >= end && l.frame[3] > first.frame[1] + touch && l.frame[1] < first.frame[3] - touch
            };
            let next = lines.iter().filter(beside).map(|l| l.frame[0] - 0.5 * first.size).fold(margin, f64::min);
            let slack = if self.even || centred { 0.0 } else { (next - end).clamp(0.0, first.size) };
            return Some(Room { start, end, slack, centred });
        }
        if centred {
            let (start, end) = row.iter().map(|l| extent(l)).reduce(wider)?;
            let middle = 0.5 * (start + end);
            return Some(Room { start: middle - self.reach, end: middle + self.reach, slack: 0.0, centred });
        }
        Some(Room { start: from, end: margin, slack: 0.0, centred })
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
            gap: middle(pairs().filter(|(apart, _)| *apart).map(|(_, d)| d).collect()),
        }
    }
}

/// Lay the new letters out where the old ones were, and move what follows by the difference.
fn lay_out(changes: &[Change], glyphs: &[Glyph], shows: &[Show], letters: &NewLetters, space: &dyn Fn(&Metrics) -> f64) -> Option<Vec<Item>> {
    let setting = Setting::of(glyphs);
    let stay = |g: &Glyph, by: f64, longer: isize| Item {
        bytes: g.bytes.clone(),
        font: None,
        blank: g.blank,
        show: g.show,
        from: g.from + by,
        to: g.to + by,
        at: g.chars.start.saturating_add_signed(longer),
        row: 0,
    };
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
            from,
            to,
            at: typed_at + i,
            row: 0,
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

/// The items that start a word after another, and how wide the gap before each is.
fn word_gaps(items: &[Item], em: f64) -> Vec<(usize, f64)> {
    let (mut gaps, mut last, mut space) = (Vec::new(), None, false);
    for (i, item) in items.iter().enumerate() {
        if item.blank {
            space = true;
            continue;
        }
        if let Some((row, to)) = last
            && row == item.row
            && (space || item.from - to > 0.2 * em)
        {
            gaps.push((i, item.from - to));
        }
        (last, space) = (Some((item.row, item.to)), false);
    }
    gaps
}

/// Widen the gap before each item of `gaps` by what stands beside it, moving the rest of the row on.
fn widen(items: &mut [Item], gaps: &[(usize, f64)]) {
    let mut gaps = gaps.iter().peekable();
    let (mut by, mut row) = (0.0, 0);
    for (i, item) in items.iter_mut().enumerate() {
        if item.row != row {
            (by, row) = (0.0, item.row);
        }
        by += gaps.next_if(|(at, _)| *at == i).map_or(0.0, |(_, by)| *by);
        (item.from, item.to) = (item.from + by, item.to + by);
    }
}

/// Centre the row again if it was, or take what it lacks of room from its word gaps; those from glyph
/// `first` on if they have enough, so that nothing before it moves. Whether that makes it fit.
fn fit(items: &mut [Item], glyphs: &[Glyph], first: usize, em: f64, room: &Room) -> Option<bool> {
    let (start, end) = (items.iter().find(|i| !i.blank)?.from, items.iter().rfind(|i| !i.blank)?.to);
    let was = (glyphs.iter().find(|g| !g.blank)?.from, glyphs.iter().rfind(|g| !g.blank)?.to);
    let edge = room.end.max(was.1);
    if room.centred {
        let slide = 0.5 * (was.0 + was.1 - start - end);
        items.iter_mut().for_each(|item| (item.from, item.to) = (item.from + slide, item.to + slide));
        return Some(end + slide <= edge + 0.5 && start + slide >= room.start.min(was.0) - 0.5);
    }
    let over = end - edge;
    if over <= room.slack.max(0.5) {
        return Some(true);
    }
    let mut spare: Vec<(usize, f64)> = word_gaps(items, em).into_iter().map(|(i, gap)| (i, (gap - LEAST_SPACE * em).max(0.0))).collect();
    let sum = |gaps: &[(usize, f64)]| gaps.iter().map(|(_, spare)| spare).sum::<f64>();
    let after = spare.partition_point(|(i, _)| *i <= first);
    if sum(spare.get(after..)?) >= over {
        spare.drain(..after);
    }
    let all = sum(&spare);
    if all < over {
        return Some(false);
    }
    spare.iter_mut().for_each(|(_, own)| *own *= -over / all);
    widen(items, &spare);
    Some(true)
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

/// Take what the row has no room for to rows of its own below it, which start at `start`; in an even
/// column (`even`) the rows it leaves are spread to the edge, and centred ones each get their middle at
/// `middle`. `None` when a word is wider than the column.
fn wrap(items: &mut Vec<Item>, breaks: &[(usize, usize)], em: f64, room: &Room, start: f64, middle: Option<f64>, even: bool) -> Option<()> {
    if middle.is_some() {
        // As long as the widest row may be, wherever its middle then is.
        let by = start - items.iter().find(|i| !i.blank)?.from;
        items.iter_mut().for_each(|item| (item.from, item.to) = (item.from + by, item.to + by));
    }
    let edge = room.end + 0.5;
    let mut ends: Vec<usize> = breaks.iter().map(|(c, _)| items.partition_point(|item| item.at < *c)).collect();
    ends.push(items.len());
    let (mut row, mut by, mut at) = (0, 0.0, 0);
    for end in ends {
        let word = items.get_mut(at..end)?;
        let Some(from) = word.iter().find(|i| !i.blank).map(|i| i.from) else { continue };
        let to = word.iter().rfind(|i| !i.blank)?.to;
        if at > 0 && to + by > edge {
            (row, by) = (row + 1, start - from);
        }
        if to + by > edge {
            return None;
        }
        word.iter_mut().for_each(|item| (item.row, item.from, item.to) = (row, item.from + by, item.to + by));
        at = end;
    }
    // The spaces a row ends with now are in the break after it.
    let last: Vec<usize> = (0..row).filter_map(|r| items.iter().rposition(|item| item.row == r && !item.blank)).collect();
    let mut index = 0..items.len();
    items.retain(|item| {
        let i = index.next().unwrap_or(0);
        item.row >= row || last.get(item.row).is_none_or(|last| i <= *last)
    });
    if let Some(middle) = middle {
        for r in 0..=row {
            let mut ink = items.iter().filter(|item| item.row == r && !item.blank);
            let first = ink.next()?;
            let by = middle - 0.5 * (first.from + ink.next_back().unwrap_or(first).to);
            items.iter_mut().filter(|item| item.row == r).for_each(|item| (item.from, item.to) = (item.from + by, item.to + by));
        }
    } else if even {
        let gaps = word_gaps(items, em);
        let spread = |r: usize| {
            let own: Vec<usize> = gaps.iter().filter(|(i, _)| items.get(*i).is_some_and(|item| item.row == r)).map(|(i, _)| *i).collect();
            let end = items.iter().rfind(|item| item.row == r && !item.blank).map_or(room.end, |item| item.to);
            let each = (room.end - end) / own.len().max(1) as f64;
            let each = if each > 0.5 * em { 0.0 } else { each };
            own.into_iter().map(move |i| (i, each)).collect::<Vec<_>>()
        };
        let wider: Vec<(usize, f64)> = (0..row).flat_map(spread).collect();
        widen(items, &wider);
    }
    Some(())
}

/// The operators that show the row as `items` have it, `above` rows further down, in place of its own,
/// and what puts the text after it in the same text object back where it was.
fn write_row(
    (items, breaks): (&[Item], &[(usize, usize)]),
    glyphs: &[Glyph],
    shows: &[Show],
    ops: &[Op],
    shown: &HashMap<usize, &Shown>,
    (steps, above): (&Steps, usize),
    edits: &mut Edits,
) -> Option<()> {
    let by_op: HashMap<usize, usize> = shows.iter().enumerate().map(|(k, s)| (s.shown.op, k)).collect();
    let (first, last) = (by_op.keys().min().copied()?, by_op.keys().max().copied()?);
    // How far the pen is from where the operators before would have left it (user space).
    let mut off: f64 = 0.0;
    let mut saved = Vec::new();
    let mut written = 0;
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
                edits.insert(i, (vec![Show::of(s, 0).step(-off)], true));
                off = 0.0;
            }
            continue;
        };
        let own: Vec<&Glyph> = glyphs.iter().filter(|g| g.show == k).collect();
        let here: Vec<&Item> = items.iter().filter(|item| item.show == k).collect();
        let stays = |(item, g): (&&Item, &&Glyph)| item.font.is_none() && item.row == 0 && (item.from - g.from - off).abs() < 1e-6;
        // Nothing of it changes, and it is where it has to be.
        if above == 0 && here.len() == own.len() && here.iter().zip(&own).all(stays) {
            continue;
        }
        // Letters in a standard font read as part of the line around them. Letters drawn from a face
        // are a run of their own, which says what they are in.
        let standard = |font: &str| font.starts_with("PCEd");
        let drawn = |font: &str| font.starts_with("PC") && !standard(font);
        let new = || here.iter().filter_map(|item| item.font.as_deref());
        let mixed = s.edited.is_none() && new().any(standard) && !new().any(drawn);
        let mut writer =
            Writer { show, out: crate::text::dropped_side_effects(ops, i, false, None), array: Vec::new(), pen: show.from + off, font: None };
        if mixed {
            writer.out.push(Op::new("BMC", vec![Object::name("PCEdLine")]));
        }
        let moves = above > 0 || here.iter().any(|item| item.row > 0);
        let mut on = None;
        for item in here {
            if moves && on != Some(item.row) {
                writer.flush();
                if item.row > written {
                    let spaces = breaks.iter().rfind(|(at, _)| *at <= item.at).map_or(1, |(_, spaces)| *spaces);
                    writer.out.extend(soft_break(spaces));
                    written = item.row;
                }
                writer.out.push(show.at(item.from, steps.down(above + item.row))?);
                (writer.pen, on) = (item.from, Some(item.row));
            }
            writer.show(item.from, item.to, &item.bytes, item.font.as_ref());
        }
        let trailing = own.last().map_or(0.0, |g| show.to - g.to);
        let mut out = if moves {
            let mut out = writer.finish(0.0);
            out.extend(back_to_line(s, ops));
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

/// Says that the row after it goes on with the one before, which had no room for it.
fn soft_break(spaces: usize) -> [Op; 2] {
    let mut properties = halopdf_cos::Dict::new();
    properties.set(b"N".to_vec(), Object::Int(i64::try_from(spaces).unwrap_or(1)));
    [Op::new("BDC", vec![Object::name("PCSoft"), Object::Dict(properties)]), Op::new("EMC", Vec::new())]
}

/// Shows what operator `op` does as it does, `down` further down.
fn move_show(op: usize, ops: &[Op], shown: &HashMap<usize, &Shown>, down: f64, edits: &mut Edits) -> Option<()> {
    let s = shown.get(&op).copied()?;
    if s.state.vertical.is_some() {
        return None;
    }
    let show = Show::of(s, 0);
    let operand = ops.get(op)?.operands.last()?.clone();
    let mut out = crate::text::dropped_side_effects(ops, op, false, None);
    out.push(show.at(show.from, down)?);
    out.push(Op::new(if operand.as_array().is_some() { "TJ" } else { "Tj" }, vec![operand]));
    out.extend(back_to_line(s, ops));
    edits.insert(op, (out, false));
    Some(())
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
}

impl Writer<'_> {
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
                self.out.push(self.show.step(from - self.pen));
            } else {
                self.array.push(self.show.number(from - self.pen));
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
        if trailing.abs() > 1e-6 {
            self.out.push(self.show.step(trailing));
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
