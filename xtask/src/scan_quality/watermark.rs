//! The `watermark` group: whole pages whose text is crossed by a watermark, presses under a seal or runs in several
//! directions. Of every row, the watermark's own too, it is measured whether it was found, how much of it was read, how far
//! its direction is off and whether a click on each of its letters means it. Then words are changed, one at a time, and
//! the page is compared with the same page printed with the other word. Pages of real text under a watermark are measured the
//! same way ([`super::typed`]).

use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use anyhow::{Context, Result, anyhow, bail};
use halopdf_engine::find_replace::{Replace, Which};
use halopdf_engine::ocr::OcrSettings;
use halopdf_engine::{DocId, Edit, Session, TextBlock, Tilted};

use super::closely::{Closely, Scene, Views};
use super::print::Page;
use super::samples::cases;
use super::sheet::{Kind, Letter, Row, Sheet, Way};
use super::typed::{Mark, Press};
use super::{Bench, Recognized, SLACK, by_colour, grey, open, pdf, same_size, shown};

/// What a sample has to come up to: of the level rows and of the turned ones, how many are found, how many characters are
/// read, how many clicks mean the row they are on; and the error of each change, 1 where it can't be made.
struct Known {
    level: [usize; 3],
    turned: [usize; 3],
    errors: &'static [f64],
}

/// Recorded on 2026-12-25, before anything was done about watermarks and turned text: most of it is what doesn't work.
const KNOWN: &[(&str, Known)] = &[
    (
        "certificate",
        Known {
            level: [5, 45, 43],
            turned: [10, 92, 79],
            errors: &[1.000, 1.062, 1.000, 1.000, 1.000, 0.052, 1.000, 1.000, 1.892, 1.723, 1.000, 1.810],
        },
    ),
    ("dark and dense", Known { level: [0, 0, 0], turned: [16, 96, 91], errors: &[1.000, 1.000, 1.000, 1.000] }),
    ("red over the text", Known { level: [5, 111, 102], turned: [2, 10, 10], errors: &[0.148, 0.267, 1.000, 0.068, 1.000] }),
    ("blue over the text", Known { level: [3, 70, 69], turned: [2, 10, 10], errors: &[0.371, 1.000, 1.000, 0.080, 1.000] }),
    ("one large word", Known { level: [8, 193, 185], turned: [0, 0, 0], errors: &[0.297, 0.833, 0.647, 0.070, 1.000] }),
    ("one large outline", Known { level: [8, 192, 186], turned: [0, 0, 0], errors: &[1.745, 0.598, 0.789, 0.149, 1.000] }),
    ("table", Known { level: [22, 86, 69], turned: [4, 21, 19], errors: &[1.000, 1.000, 1.000, 1.000, 1.000, 0.074, 1.000] }),
    ("contract", Known { level: [10, 544, 544], turned: [0, 0, 0], errors: &[0.778, 0.146, 0.867, 0.062, 1.000] }),
    ("askew by 2 degrees", Known { level: [4, 87, 70], turned: [3, 20, 13], errors: &[1.000, 1.000, 0.107, 1.000] }),
    ("compressed and enlarged", Known { level: [7, 154, 139], turned: [4, 26, 24], errors: &[1.000, 0.414, 0.264, 1.000] }),
    ("several directions", Known { level: [2, 22, 22], turned: [3, 35, 35], errors: &[0.050, 0.935, 1.352, 0.881, 1.000, 1.000] }),
    ("worn marks", Known { level: [11, 121, 121], turned: [0; 3], errors: &[] }),
    ("no marks", Known { level: [8, 193, 193], turned: [0; 3], errors: &[] }),
    ("seal", Known { level: [4, 44, 44], turned: [0, 0, 0], errors: &[0.038, 1.937, 1.068, 0.114] }),
    ("typed, marks as text", Known { level: [8, 288, 288], turned: [10, 65, 32], errors: &[0.0, 0.0, 0.0, 0.0, 0.0] }),
    ("typed, marks beneath", Known { level: [8, 288, 288], turned: [10, 65, 32], errors: &[0.0; 6] }),
    ("typed, marks in a form", Known { level: [8, 288, 288], turned: [10, 65, 32], errors: &[0.0, 0.0, 0.0, 0.0, 0.0] }),
    ("typed, marks a picture", Known { level: [8, 288, 288], turned: [0; 3], errors: &[0.0, 0.0, 0.0, 0.0] }),
];

/// A word changed for another: the row it is in, of the sheet's.
#[derive(Clone, Copy)]
pub(super) struct Change(pub usize, pub &'static str, pub &'static str);

pub(super) struct Case {
    pub name: &'static str,
    pub ppi: f64,
    pub sheet: Sheet,
    pub changes: Vec<Change>,
    /// The sheet is the page of a PDF whose words are text, not a scan.
    pub typed: Option<(Press, Mark)>,
}

impl Case {
    /// The page of `sheet`, this one's or what is left of it, with `rows` on it.
    fn page(&self, sheet: &Sheet, rows: &[Row]) -> Result<Arc<Vec<u8>>> {
        match &self.typed {
            Some((press, mark)) => press.page(sheet, rows, *mark, self.ppi),
            None => pdf(&sheet.scanned(rows)?, self.ppi),
        }
    }

    /// Whether `row` is text to find: not a letter or two of a watermark that runs off the page, nor what is only a picture.
    fn asks_for(&self, row: &Row, letters: &[Letter]) -> bool {
        let picture = self.typed.as_ref().is_some_and(|(_, mark)| *mark == Mark::Picture);
        row.kind == Kind::Body || !picture && (letters.len() >= 4 || letters.len() == letters_of(&row.text).len())
    }
}

/// A row of a sheet, where its letters are in the picture, and which paragraph was found for it.
struct Truth {
    kind: Kind,
    falls: Option<f64>,
    /// Its characters stand upright, one under the other.
    column: bool,
    /// How many spaces it has.
    spaces: usize,
    letters: Vec<Letter>,
    block: Option<usize>,
}

impl Truth {
    fn text(&self) -> Vec<char> {
        self.letters.iter().map(|l| l.c).collect()
    }

    fn middle(&self) -> [f64; 2] {
        let n = self.letters.len().max(1) as f64;
        [0, 1].map(|k: usize| self.letters.iter().map(|l| l.middle()[k]).sum::<f64>() / n)
    }

    /// Which part of the report it is in: level rows, turned ones, those that run round.
    fn part(&self) -> usize {
        self.falls.map_or(2, |falls| usize::from(self.column || falls.abs() > LEVEL))
    }
}

/// Rows that fall by less are level (degrees).
const LEVEL: f64 = 5.0;

/// How many characters `a` and `b` have in common, in the same order.
fn in_both(a: &[char], b: &[char]) -> usize {
    let mut row = vec![0; b.len() + 1];
    for x in a {
        let mut before = 0;
        for (at, y) in b.iter().enumerate() {
            let here = row[at + 1];
            row[at + 1] = if x == y { before + 1 } else { row[at + 1].max(row[at]) };
            before = here;
        }
    }
    row.last().copied().unwrap_or(0)
}

fn letters_of(text: &str) -> Vec<char> {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Which line of the paragraph `text` says `row`.
fn line_of<'a>(text: &'a str, row: &[char]) -> &'a str {
    text.split('\n').rev().max_by_key(|line| in_both(row, &letters_of(line))).unwrap_or_default()
}

/// How many spaces there are between the words of `text`.
fn spaces(text: &str) -> usize {
    text.split_whitespace().count().saturating_sub(1)
}

/// The paragraph `text` with `old` changed for `new` in the line of it that says `row`. `None` when that line hasn't got it.
fn replaced(text: &str, row: &[char], old: &str, new: &str) -> Option<String> {
    let lines: Vec<&str> = text.split('\n').collect();
    let own = (0..lines.len()).max_by_key(|i| (in_both(row, &letters_of(lines[*i])), std::cmp::Reverse(*i)))?;
    let line = lines[own].contains(old).then(|| lines[own].replacen(old, new, 1))?;
    Some(lines.iter().enumerate().map(|(i, other)| if i == own { line.as_str() } else { other }).collect::<Vec<_>>().join("\n"))
}

/// The paragraphs read on a page, their boxes in pixels of the picture.
struct Read {
    blocks: Vec<TextBlock>,
    frames: Vec<Tilted>,
    texts: Vec<Pressable>,
    /// Pixels to the point.
    scale: f64,
}

/// The room Edit text has around a paragraph's box (points, at 100%).
const ROOM: f64 = 2.0;
/// How far from its sides a press still means it (points, at 100%).
const EDGE_REACH: f64 = 8.0;

/// How much text in `frame` falls: degrees, clockwise.
fn falls(frame: &Tilted) -> f64 {
    frame.along[1].atan2(frame.along[0]).to_degrees()
}

/// A paragraph a press can mean: its box, how many rows it has, and the boxes of its lines.
#[derive(Clone)]
struct Pressable {
    frame: Tilted,
    rows: usize,
    lines: Vec<Tilted>,
}

/// Which of `texts` a press at `p` means. This is what `edit_text_ui::slant::text_at` does in the app, which the samples can't
/// reach: text with a row there comes before text that only has the space between two rows; then level text before turned text,
/// and slanted text last; of two that run alike the one whose row is nearer, a small one before a large one, and then the later.
fn meant(texts: &[Pressable], room: f64, p: [f64; 2]) -> Option<usize> {
    let way = |frame: &Tilted| {
        let [x, y] = frame.along;
        match (x > 0.0, x.abs().min(y.abs()) < 0.17) {
            (true, true) if y.abs() < 0.17 => 0,
            (_, true) => 1,
            _ => 2,
        }
    };
    let in_row = |text: &Pressable| {
        let [x, y] = text.frame.own(p);
        let own = text.lines.iter().map(|line| {
            let corners = line.corners().map(|c| text.frame.own(c));
            corners.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, c| [b[0].min(c[0]), b[1].min(c[1]), b[2].max(c[0]), b[3].max(c[1])])
        });
        // The space between two words of the row belongs to it.
        let row = own.filter(|b| b[1] <= y && y <= b[3]).reduce(|a, b| [a[0].min(b[0]), a[1], a[2].max(b[2]), a[3]]);
        row.is_some_and(|b| b[0] - room <= x && x <= b[2] + room)
    };
    let away = |text: &Pressable| {
        let high = (text.frame.size[1] + 2.0 * room) / text.rows.max(1) as f64;
        (((text.frame.own(p)[1] + room) / high.max(1e-3)).rem_euclid(1.0) - 0.5).abs() * high + 0.5 * high
    };
    let over = texts.iter().enumerate().filter(|(_, text)| text.frame.grown(room, room).contains(p));
    let rank = |(i, text): (usize, &Pressable)| ((!in_row(text), way(&text.frame)), away(text), i);
    let best = over.map(rank).min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(b.2.cmp(&a.2)));
    best.map(|(.., i)| i)
}

impl Read {
    fn of(session: &Session, id: DocId, ppi: f64) -> Result<Read> {
        let doc = session.get(id).context("the sample")?;
        let (blocks, info) = (doc.text_blocks(0), doc.info.pages.first().context("a page")?);
        let scale = ppi / 72.0;
        let shown = |at: &Tilted| at.mapped(|[x, y]| info.user_to_view_f64(x, y).map(|v| v * scale));
        let lines = doc.text_lines(0);
        let text = |b: &TextBlock| {
            let own = b.lines.iter().filter_map(|i| lines.get(*i)).map(|line| shown(&line.tilted())).collect();
            Pressable { frame: shown(&b.frame), rows: b.rows.len(), lines: own }
        };
        let texts: Vec<Pressable> = blocks.iter().map(text).collect();
        Ok(Read { frames: texts.iter().map(|t| t.frame).collect(), texts, blocks, scale })
    }

    /// The paragraph a press at `p` means. Beside its first and its last letter a box is caught from further away.
    fn pressed(&self, p: [f64; 2]) -> Option<usize> {
        let wider = |text: &Pressable| Pressable { frame: text.frame.grown(EDGE_REACH * self.scale, 0.0), ..text.clone() };
        let room = ROOM * self.scale;
        meant(&self.texts, room, p).or_else(|| meant(&self.texts.iter().map(wider).collect::<Vec<_>>(), room, p))
    }

    /// Give each row the paragraph that is it, the surest first. One paragraph can be as many rows as it has.
    fn match_rows(&self, rows: &mut [Truth]) {
        let mut pairs = Vec::new();
        for (r, row) in rows.iter().enumerate() {
            let (text, [x, y]) = (row.text(), row.middle());
            for (b, (block, at)) in self.blocks.iter().zip(&self.frames).enumerate() {
                let same = in_both(&text, &letters_of(&block.editor_text)) as f64 / text.len().max(1) as f64;
                let [cx, cy] = at.centre();
                if same >= 0.6 && at.contains([x, y]) {
                    let off = (cx - x).hypot(cy - y);
                    pairs.push((same, off, r, b));
                }
            }
        }
        pairs.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.total_cmp(&b.1)));
        let mut left: Vec<usize> = self.blocks.iter().map(|b| b.rows.len().max(1)).collect();
        for (_, _, r, b) in pairs {
            if rows[r].block.is_none() && left[b] > 0 {
                (rows[r].block, left[b]) = (Some(b), left[b] - 1);
            }
        }
    }
}

/// What was found of the rows of one part: how many of them, of their characters and of the clicks on them, each beside how
/// many there are; the furthest a direction is off (degrees); and how many spaces are read where there are none, or missing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Tally {
    found: [usize; 3],
    all: [usize; 3],
    off: f64,
    spaces: usize,
}

/// How far two directions are apart (degrees).
fn turn_between(a: f64, b: f64) -> f64 {
    ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs()
}

/// The middle of each letter of each row that a press there means. Where two rows cross, the letters of the text are meant,
/// not those of the watermark or the seal.
fn presses(rows: &[Truth]) -> Vec<Vec<[f64; 2]>> {
    let body: Vec<&Letter> = rows.iter().filter(|r| r.kind == Kind::Body).flat_map(|r| &r.letters).collect();
    let clear = |row: &Truth, l: &Letter| row.kind == Kind::Body || !body.iter().any(|b| b.holds(l.middle()));
    rows.iter().map(|row| row.letters.iter().filter(|l| clear(row, l)).map(Letter::middle).collect()).collect()
}

/// The first, the middle and the last of the presses on each row, in points, with what the row says: for the example
/// `press_walk` of the app, which clicks there.
fn walk(rows: &[Truth], ppi: f64) -> String {
    let line = |(row, presses): (&Truth, &Vec<[f64; 2]>)| {
        let mut at = vec![0, presses.len() / 2, presses.len().saturating_sub(1)];
        at.dedup();
        let text: String = row.text().iter().collect();
        at.iter().filter_map(|i| presses.get(*i)).map(|p| format!("{:.2}\t{:.2}\t{text}\n", p[0] * 72.0 / ppi, p[1] * 72.0 / ppi)).collect::<String>()
    };
    rows.iter().zip(&presses(rows)).filter(|(row, _)| row.falls.is_some()).map(line).collect()
}

/// Measure each of `rows` against what was read.
fn measured(read: &Read, rows: &[Truth]) -> Vec<Tally> {
    let one = |(row, presses): (&Truth, Vec<[f64; 2]>)| {
        let text = row.text();
        let all = [1, text.len(), presses.len()];
        let Some(block) = row.block else { return Tally { all, ..Tally::default() } };
        let right = presses.iter().filter(|p| read.pressed(**p) == Some(block)).count();
        let read_right = in_both(&text, &letters_of(&read.blocks[block].editor_text));
        let off = row.falls.map_or(0.0, |falls| turn_between(falls, self::falls(&read.frames[block])));
        let strange = spaces(line_of(&read.blocks[block].editor_text, &text)).abs_diff(row.spaces);
        Tally { found: [1, read_right, right], all, off, spaces: strange }
    };
    rows.iter().zip(presses(rows)).map(one).collect()
}

/// What was measured of the level rows, of the turned ones, and of those that run round.
fn tallies(rows: &[Truth], measured: &[Tally]) -> [Tally; 3] {
    let mut out = [Tally::default(); 3];
    for (row, one) in rows.iter().zip(measured) {
        let sum = &mut out[row.part()];
        let add = |a: [usize; 3], b: [usize; 3]| [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
        *sum = Tally { found: add(sum.found, one.found), all: add(sum.all, one.all), off: sum.off.max(one.off), spaces: sum.spaces + one.spaces };
    }
    out
}

/// How many of the paragraphs that are no row lie on one all the same, as a part of it or a second time, and how many where the
/// sheet has no text. Those on what is left of a watermark at the edge of the page, or on a seal's ring, are neither.
fn surplus(sheet: &Sheet, read: &Read, rows: &[Truth], letters: &[Vec<Letter>]) -> Result<(usize, usize)> {
    let mut cut_off = Vec::new();
    for (row, whole) in sheet.rows.iter().zip(letters) {
        if row.falls().is_none() || rows.iter().all(|r| r.letters.first().map(|l| l.corners) != whole.first().map(|l| l.corners)) {
            cut_off.extend(sheet.placed(row)?.into_iter().map(|(l, _)| l));
        }
    }
    let (mut broken, mut strange) = (0, 0);
    for (_, frame) in read.frames.iter().enumerate().filter(|(i, _)| rows.iter().all(|r| r.block != Some(*i))) {
        let on = |l: &Letter| frame.contains(l.middle()) || l.holds(frame.centre());
        if rows
            .iter()
            .filter(|r| r.falls.is_some())
            .any(|r| r.block.is_some() && r.letters.iter().any(on) && turn_between(falls(frame), r.falls.unwrap_or(0.0)) < 3.0)
        {
            broken += 1;
        } else if !cut_off.iter().any(on) && rows.iter().all(|r| r.falls.is_some() || !r.letters.iter().any(on)) {
            strange += 1;
        }
    }
    Ok((broken, strange))
}

/// The rows of a sample one by one, for a look at which of them fall short.
fn listed(read: &Read, rows: &[Truth], measured: &[Tally]) -> String {
    let line = |(row, one): (&Truth, &Tally)| {
        let (text, all, found) = (row.text().iter().collect::<String>(), one.all, one.found);
        let whole = found == all && one.off <= 0.5 && one.spaces == 0;
        let what = row.block.map_or("not found".to_owned(), |block| {
            format!(
                "{}/{} read, {}/{} clicks, {:.1}° off, {} spaces wrong: {:?}",
                found[1], all[1], found[2], all[2], one.off, one.spaces, read.blocks[block].editor_text
            )
        });
        format!("{} {:?} {text}: {what}\n", if whole { "    " } else { "MISS" }, row.kind)
    };
    let strange = (0..read.blocks.len()).filter(|i| !rows.iter().any(|r| r.block == Some(*i)));
    let strange = strange.map(|i| format!("      no row of the sheet, falls {:.1}°: {:?}\n", falls(&read.frames[i]), read.blocks[i].editor_text));
    rows.iter().zip(measured).map(line).chain(strange).collect()
}

/// The box of a row's letters, which lies as they do.
fn frame_of(letters: &[Letter]) -> Option<Tilted> {
    let ([origin, ..], [_, end, ..]) = (letters.first()?.corners, letters.last()?.corners);
    let long = (end[0] - origin[0]).hypot(end[1] - origin[1]).max(1e-9);
    let along = [(end[0] - origin[0]) / long, (end[1] - origin[1]) / long];
    let first = Tilted { origin, along, down: [-along[1], along[0]], size: [long, 0.0] };
    // The tallest letter, wherever it stands.
    let down = letters.iter().flat_map(|l| l.corners).map(|c| first.own(c)[1]).fold((0.0f64, 0.0f64), |(a, b), v| (a.min(v), b.max(v)));
    Some(first.part([0.0, down.0, long, down.1]))
}

/// Where the middle of pixel `x`, `y` is in `frame`.
fn inside(frame: &Tilted, x: usize, y: usize) -> [f64; 2] {
    frame.own([x as f64 + 0.5, y as f64 + 0.5])
}

/// The pixels of a page of `w` × `h` whose place in `frame` is within `b`: left, top, right, bottom.
fn pixels(frame: &Tilted, b: [f64; 4], (w, h): (usize, usize)) -> Vec<usize> {
    let part = frame.part(b);
    let [x0, y0, x1, y1] = part.bounds();
    let reach = |from: f64, to: f64, max: usize| from.floor().clamp(0.0, max as f64) as usize..to.ceil().clamp(0.0, max as f64) as usize;
    let columns = reach(x0, x1, w);
    let held = |(x, y): &(usize, usize)| part.contains([*x as f64 + 0.5, *y as f64 + 0.5]);
    reach(y0, y1, h).flat_map(|y| columns.clone().map(move |x| (x, y))).filter(held).map(|(x, y)| y * w + x).collect()
}

/// How a change came out.
#[derive(Clone, Copy, Debug)]
struct Outcome {
    /// How far the page is from one printed so, as a share of the change ([`apart`]).
    error: f64,
    /// How much of the other ink the changed letters covered is missing where they are gone: 0 none, 1 all.
    gap: f64,
    /// In how many pixels that is.
    crossed: usize,
    /// The error and the gap of a page printed with the new word on another sheet of the same paper: no change does better.
    least: [f64; 2],
    /// How many pixels away from the change are others, and the most one of them is off.
    elsewhere: (usize, u8),
}

impl Outcome {
    /// Whether nobody would see that the word was changed: no further from perfect than twice what another sheet of the paper is,
    /// and the ink that crosses it goes on.
    fn is_unseen(&self) -> bool {
        self.error <= (2.0 * self.least[0]).max(0.12) && (self.crossed < 12 || self.gap <= 0.15) && self.elsewhere.0 == 0
    }
}

/// How long a change took: until the row could be typed in, until a draft of it was drawn, and to apply it (seconds).
#[derive(Clone, Copy, Debug, Default)]
struct Times {
    open: f64,
    key: f64,
    apply: f64,
}

struct Pages<'a> {
    was: &'a Page,
    want: &'a Page,
    /// The page as it should be without the ink that crosses the row.
    bare: &'a Page,
    after: &'a Page,
    /// The page as it should be, on another sheet of the paper.
    again: &'a Page,
}

/// Compare the pages where the row in `frame`, printed `strength` strong, was changed. `crossed`: the pixels the letters are gone
/// from where other ink crosses them. Gives the pixels around the change too.
fn compare(pages: &Pages, frame: &Tilted, strength: f64, crossed: impl Fn(usize) -> bool) -> Result<(Outcome, Vec<usize>)> {
    let Pages { was, want, bare, after, again } = pages;
    same_size(&[was, want, bare, after, again])?;
    let (size, [long, high]) = ((was.w, was.h), frame.size);
    let least = (25.0 * strength).max(9.0);
    let differs = |i: &usize| (grey(was.px[*i]) - grey(want.px[*i])).abs() > least;
    // The row itself, with room at its end for a longer word.
    let row = pixels(frame, [-0.3 * high, -0.1 * high, long + 6.0 * high, 1.1 * high], size);
    let places = row.iter().filter(|i| differs(i)).map(|i| inside(frame, i % was.w, i / was.w));
    let b = places.fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, [u, v]| [b[0].min(u), b[1].min(v), b[2].max(u), b[3].max(v)]);
    if b[2] < b[0] {
        bail!("the change changes nothing");
    }
    // As the other samples are measured: the first letter or so of what changes.
    let first = pixels(frame, [b[0] - 2.0, b[1] - 2.0, b[2].min(b[0] + 1.1 * (b[3] - b[1])) + 2.0, b[3] + 2.0], size);
    let apart = |a: &Page, b: &Page, at: &[usize]| at.iter().map(|i| by_colour(a.px[*i], b.px[*i])).sum::<f64>();
    let whole = pixels(frame, [b[0] - 0.3 * high, -0.35 * high, b[2] + 0.3 * high, 1.35 * high], size);
    let gone: Vec<usize> = whole.iter().copied().filter(|i| crossed(*i)).collect();
    let ink = apart(bare, want, &gone);
    let mut near = vec![false; was.px.len()];
    whole.iter().for_each(|i| near[*i] = true);
    let off = |i: usize| (0..3).map(|c| was.px[i][c].abs_diff(after.px[i][c])).max().unwrap_or(0);
    let elsewhere = (0..near.len()).filter(|i| !near[*i]).map(off).filter(|d| *d > 0).fold((0, 0), |(n, most), d| (n + 1, d.max(most)));
    let off_by = |page: &Page| [apart(page, want, &first) / apart(was, want, &first), apart(page, want, &gone) / ink.max(1e-9)];
    let [error, gap] = off_by(after);
    let least = off_by(again);
    let crossed = gone.len();
    Ok((Outcome { error, gap, least, crossed, elsewhere }, whole))
}

/// How a change was made.
enum Made {
    /// The page, and how long it took.
    Set(Arc<Vec<u8>>, Times),
    Not(&'static str),
}

/// Change the text of a paragraph as a user does.
fn change(read: &Recognized, plain: &mut bool) -> Result<Made> {
    let (mut session, id) = open(&read.bytes)?;
    let mut times = Times::default();
    let start = Instant::now();
    let scanned = |doc: &&halopdf_engine::Document| doc.text_blocks(0).get(read.block).is_some_and(|b| b.invisible);
    if let Some(job) = session.get(id).filter(scanned).and_then(|doc| doc.scan_text_job(0, read.block)) {
        // Drafts can be set as soon as the row itself is read.
        let mut first = None;
        let reading = job(&mut |_| first = first.or(Some(start.elapsed())));
        times.open = first.unwrap_or_else(|| start.elapsed()).as_secs_f64();
        let start = Instant::now();
        std::hint::black_box(reading.and_then(|reading| reading.compose(&read.draft)));
        times.key = start.elapsed().as_secs_f64();
    }
    let start = Instant::now();
    if session.apply(id, Edit::EditTextBlock { page: 0, block: read.block, text: read.draft.clone(), style: Default::default() }).is_err() {
        return Ok(Made::Not("refused"));
    }
    times.apply = start.elapsed().as_secs_f64();
    let bytes = session.save_bytes(id)?;
    *plain = session.get(id).context("the sample")?.text_blocks(0).iter().any(|b| !b.invisible);
    Ok(Made::Set(bytes, times))
}

/// The paragraph that says `text`, spaces aside, nearest to where `near` is on the page (user space): a watermark says the same in
/// many places.
fn says(session: &Session, id: DocId, text: &str, near: [f64; 2]) -> Result<usize> {
    let blocks = session.get(id).context("the sample")?.text_blocks(0);
    let away = |b: &TextBlock| {
        let [x, y] = b.frame.centre();
        (x - near[0]).hypot(y - near[1])
    };
    let same = blocks.iter().enumerate().filter(|(_, b)| letters_of(&b.editor_text) == letters_of(text));
    same.min_by(|a, b| away(a.1).total_cmp(&away(b.1))).map(|(i, _)| i).context("the new text can't be found")
}

/// Change the row again and again, saving and opening the file in between, until it says the new text for the third time, and undo
/// and redo the last changes. The page then.
fn over_and_over(read: &Recognized, near: [f64; 2], ppi: f64) -> Result<Page> {
    let mut bytes = read.bytes.clone();
    let texts = [&read.text, &read.draft, &read.text, &read.draft, &read.text, &read.draft];
    let steps: Vec<(&String, &String)> = texts.iter().copied().zip(texts.iter().copied().skip(1)).collect();
    for steps in steps.chunks(2) {
        let (mut session, id) = open(&bytes)?;
        for (from, to) in steps {
            let block = says(&session, id, from, near)?;
            session.apply(id, Edit::EditTextBlock { page: 0, block, text: (*to).clone(), style: Default::default() })?;
        }
        let now = shown(&session.save_bytes(id)?, ppi)?;
        for _ in steps {
            session.undo(id)?;
        }
        if shown(&session.save_bytes(id)?, ppi)? != shown(&bytes, ppi)? {
            bail!("undoing doesn't give the page there was");
        }
        for _ in steps {
            session.redo(id)?;
        }
        bytes = session.save_bytes(id)?;
        if shown(&bytes, ppi)? != now {
            bail!("redoing doesn't give the page there was");
        }
    }
    shown(&bytes, ppi)
}

/// Draw the outline of `corners` on `page`.
fn outline(page: &mut Page, corners: &[[f64; 2]; 4], colour: [u8; 3]) {
    for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        let steps = (b[0] - a[0]).abs().max((b[1] - a[1]).abs()).ceil().max(1.0);
        for k in 0..=steps as usize {
            let at = [0, 1].map(|c: usize| a[c] + (b[c] - a[c]) * k as f64 / steps);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (x, y) = (at[0].max(0.0) as usize + dx, at[1].max(0.0) as usize + dy);
                if at.iter().all(|v| *v >= 0.0) && x < page.w && y < page.h {
                    page.px[y * page.w + x] = colour;
                }
            }
        }
    }
}

const GREEN: [u8; 3] = [0, 150, 60];
const ORANGE: [u8; 3] = [240, 120, 0];
const BLUE: [u8; 3] = [0, 90, 255];

/// `page` with the box of each paragraph: blue around one that is a row of the sheet, orange around another; and with the rows
/// that weren't found in green.
fn boxed(page: &Page, read: &Read, rows: &[Truth]) -> Page {
    let mut page = page.clone();
    for (i, frame) in read.frames.iter().enumerate() {
        let known = rows.iter().any(|row| row.block == Some(i));
        outline(&mut page, &frame.corners(), if known { BLUE } else { ORANGE });
    }
    for row in rows.iter().filter(|r| r.block.is_none()) {
        row.letters.iter().for_each(|l| outline(&mut page, &l.corners, GREEN));
    }
    page
}

/// The part of a page of `w` × `h` around `letters`: left, top, right, bottom.
fn part_around(letters: &[Letter], (w, h): (usize, usize)) -> [usize; 4] {
    let points = letters.iter().flat_map(|l| l.corners);
    let b = points.fold([f64::MAX, f64::MAX, 0.0, 0.0], |b: [f64; 4], p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]);
    let high = letters.first().map_or(40.0, |l| (l.corners[3][0] - l.corners[0][0]).hypot(l.corners[3][1] - l.corners[0][1]));
    let within = |v: f64, max: usize| v.clamp(0.0, max as f64) as usize;
    [within(b[0] - high, w), within(b[1] - 0.6 * high, h), within(b[2] + high, w), within(b[3] + 0.6 * high, h)]
}

/// Where the picture of a change starts on the page.
fn corner(was: &[Letter], now: &[Letter], page: &Page) -> [usize; 2] {
    let [x, y, ..] = part_around(&[was, now].concat(), (page.w, page.h));
    [x, y]
}

/// The part of `page` around `letters`, for a look at it.
fn around(page: &Page, letters: &[Letter]) -> Page {
    let [x0, y0, x1, y1] = part_around(letters, (page.w, page.h));
    let px = (y0..y1).flat_map(|y| page.px[y * page.w + x0..y * page.w + x1].iter().copied()).collect();
    Page { w: x1 - x0, h: y1 - y0, px }
}

/// What was found on a sample's page before anything is changed.
struct Found<'a> {
    read: &'a Read,
    bytes: &'a Arc<Vec<u8>>,
    was: &'a Page,
    /// The paragraph of the row to change.
    block: Option<usize>,
}

impl Bench {
    /// Measure one sample, and write what comes out to `told`. Whether it is as good as recorded.
    fn case(&self, case: &Case, told: &mut String) -> Result<bool> {
        let Case { name, ppi, sheet, changes, typed } = case;
        let known = KNOWN.iter().find(|(of, _)| of == name).map(|(_, known)| known).context("no numbers are recorded for it")?;
        let texts = sheet.rows.iter().map(|row| sheet.letters(row)).collect::<Result<Vec<_>>>()?;
        let index: Vec<usize> = (0..texts.len()).filter(|i| case.asks_for(&sheet.rows[*i], &texts[*i])).collect();
        let truth = |i: &usize| {
            let row = &sheet.rows[*i];
            Truth {
                kind: row.kind,
                falls: row.falls().map(|falls| falls + sheet.turned),
                column: row.way == Way::Stacked,
                spaces: spaces(&row.text),
                letters: texts[*i].clone(),
                block: None,
            }
        };
        let mut rows: Vec<Truth> = index.iter().map(truth).collect();
        let picture = case.page(sheet, &sheet.rows)?;
        if let Some(dir) = &self.out {
            // The page itself, to open in the app.
            std::fs::write(dir.join(format!("watermark-{name}.pdf")), picture.as_slice())?;
        }
        let start = Instant::now();
        let (mut session, id) = open(&picture)?;
        match typed {
            None => drop(session.recognize_text(id, &[], OcrSettings { native_text_only: true, ..Default::default() }).map_err(|e| anyhow!(e))?),
            // As a click on text in a drawing does before that text opens.
            Some((_, Mark::Form)) => session.apply(id, Edit::PrepareText { page: 0 })?,
            Some(_) => {}
        }
        let took = start.elapsed().as_secs_f64();
        let bytes = session.save_bytes(id)?;
        let read = Read::of(&session, id, *ppi)?;
        read.match_rows(&mut rows);
        let was = shown(&bytes, *ppi)?;
        self.keep(&format!("watermark-{name}"), &[&was, &boxed(&was, &read, &rows)])?;
        let measured = measured(&read, &rows);
        let tallies = tallies(&rows, &measured);
        if let Some(dir) = &self.out {
            std::fs::write(dir.join(format!("watermark-{name}.txt")), listed(&read, &rows, &measured))?;
            std::fs::write(dir.join(format!("watermark-{name}.tsv")), walk(&rows, *ppi))?;
        }
        writeln!(told, "{name}: {} paragraphs, read in {took:.2} s", read.blocks.len())?;
        let (broken, strange) = surplus(sheet, &read, &rows, &texts)?;
        if broken + strange > 0 {
            writeln!(told, "  paragraphs too many: {broken} on a row that has its own, {strange} where there is no text")?;
        }
        let moved = was.px.iter().zip(&shown(&picture, *ppi)?.px).filter(|(a, b)| a != b).count();
        if moved > 0 {
            writeln!(told, "  {moved} pixels are others before anything is changed")?;
        }
        for (part, tally) in ["level", "turned", "round"].into_iter().zip(&tallies).filter(|(_, t)| t.all[0] > 0) {
            let share = |k: usize| format!("{}/{}", tally.found[k], tally.all[k]);
            let off = if part == "round" || tally.found[0] == 0 { "    –".into() } else { format!("{:>5.1}", tally.off) };
            writeln!(
                told,
                "  {part:<7} rows {:>7}   characters {:>9}   clicks {:>9}   furthest off {off}°   spaces wrong {}",
                share(0),
                share(1),
                share(2),
                tally.spaces
            )?;
        }
        let mut good =
            tallies[0].found.iter().zip(known.level).all(|(a, b)| *a >= b) && tallies[1].found.iter().zip(known.turned).all(|(a, b)| *a >= b);
        if !good {
            writeln!(told, "  LESS than recorded: {:?} of the level rows, {:?} of the turned ones", known.level, known.turned)?;
        }
        let mut unseen = 0;
        let mut notes = String::new();
        for (k, one) in changes.iter().enumerate() {
            let limit = known.errors.get(k).copied().unwrap_or(f64::INFINITY);
            let block = index.iter().position(|i| *i == one.0).and_then(|i| rows[i].block);
            let (fine, perfect) = self.changed(case, (k, one), &Found { read: &read, bytes: &bytes, was: &was, block }, limit, (told, &mut notes))?;
            good &= fine;
            unseen += usize::from(perfect);
        }
        writeln!(told, "  {unseen} of {} changes can't be told from print", changes.len())?;
        if let Some(Change(row, old, new)) = changes.iter().find(|c| sheet.rows[c.0].kind == Kind::Mark) {
            self.replaced_everywhere(case, &bytes, (&sheet.rows[*row].text, old, new), told)?;
        }
        if let Some(dir) = &self.out {
            let path = dir.join(format!("watermark-{name}.txt"));
            std::fs::write(&path, std::fs::read_to_string(&path)? + &notes)?;
        }
        Ok(good)
    }

    /// Make change `k` of a sample and measure it. Whether the error is within `limit`, and whether the change can't be seen.
    fn changed(
        &self,
        case: &Case,
        (k, Change(row, old, new)): (usize, &Change),
        found: &Found,
        limit: f64,
        (told, notes): (&mut String, &mut String),
    ) -> Result<(bool, bool)> {
        let (Case { name, ppi, sheet, typed, .. }, Found { read, bytes, was, block }) = (case, found);
        let own = &sheet.rows[*row];
        let mut other = sheet.rows.clone();
        other[*row].text = own.text.replacen(old, new, 1);
        let want = shown(&case.page(sheet, &other)?, *ppi)?;
        // The page as it should be without the ink of the other layers, and without this one's.
        let crosses = |kind: Kind| (kind == Kind::Body) != (own.kind == Kind::Body);
        let only = |others: bool| -> Result<Page> {
            let shapes = sheet.shapes.iter().filter(|(_, kind, _)| crosses(*kind) == others).copied().collect();
            let rows: Vec<Row> = other.iter().filter(|r| crosses(r.kind) == others).cloned().collect();
            shown(&case.page(&Sheet { shapes, ..sheet.clone() }, &rows)?, *ppi)
        };
        let (bare, under) = (only(false)?, only(true)?);
        let again = shown(&case.page(&Sheet { grain: 1, ..sheet.clone() }, &other)?, *ppi)?;
        let mut plain = false;
        let recognized = block.map(|block| {
            let text = read.blocks[block].editor_text.clone();
            let draft = replaced(&text, &letters_of(&own.text), old, new);
            (draft.is_some(), Recognized { bytes: (*bytes).clone(), block, draft: draft.unwrap_or_default(), text })
        });
        let made = match &recognized {
            None => Made::Not("not found"),
            Some((false, _)) => Made::Not("misread"),
            Some((true, read)) => change(read, &mut plain)?,
        };
        let letters = sheet.letters(own)?;
        let frame = frame_of(&letters).context("a row without letters")?;
        let shapes = sheet.shapes.iter().filter(|(_, kind, _)| crosses(*kind)).map(|(shape, ..)| Ok(sheet.shape(*shape)));
        let alike = |r: &&Row| r.kind == own.kind && r.ink == own.ink && r.strength == own.strength && r.hollow == own.hollow;
        let scene = Scene {
            sheet,
            before: sheet.cover(own)?,
            now: sheet.cover(&other[*row])?,
            crossers: sheet.rows.iter().filter(|r| crosses(r.kind)).map(|r| sheet.cover(r)).chain(shapes).collect::<Result<_>>()?,
            alike: other.iter().filter(alike).map(|r| sheet.cover(r)).collect::<Result<_>>()?,
            beneath: own.kind == Kind::Mark && !sheet.over,
            scanned: typed.is_none(),
        };
        let times = sheet.grown.unwrap_or(1.0);
        let crossed = |i: usize| {
            let (x, y) = (((i % was.w) as f64 / times) as usize, ((i / was.w) as f64 / times) as usize);
            scene.before.at(x, y) > 0.5 && scene.now.at(x, y) < 0.02 && scene.crossers.iter().any(|c| c.at(x, y) > 0.6)
        };
        let after = match &made {
            Made::Set(bytes, _) => shown(bytes, *ppi)?,
            Made::Not(_) => (*was).clone(),
        };
        let (mut out, whole) = compare(&Pages { was, want: &want, bare: &bare, after: &after, again: &again }, &frame, own.strength, crossed)?;
        let [least, least_gap] = out.least;
        let mut how = Vec::new();
        let mut more = None;
        match &made {
            Made::Not(why) => {
                out.gap = 1.0;
                how.push((*why).to_owned());
            }
            Made::Set(_, times) => {
                if plain && typed.is_none() {
                    how.push("typed over the scan".into());
                }
                let near = read.blocks[block.unwrap_or_default()].frame.centre();
                let repeated = recognized.as_ref().map(|(_, read)| over_and_over(read, near, *ppi));
                let close = scene.look(&Views { was, after: &after, want: &want, again: &again, under: &under }, &whole);
                let (as_good, five) = match repeated {
                    Some(Ok(last)) => {
                        let (five, _) =
                            compare(&Pages { was, want: &want, bare: &bare, after: &last, again: &again }, &frame, own.strength, crossed)?;
                        (five.error <= out.error + 0.01 && five.elsewhere.0 == 0, format!("{:.3} after five", five.error))
                    }
                    Some(Err(e)) => {
                        how.push(format!("{e}"));
                        (false, "not five times".into())
                    }
                    None => (true, String::new()),
                };
                more = Some((close, (as_good, five), *times));
            }
        }
        let fine = out.error <= limit + SLACK;
        let gap = if out.crossed < 12 {
            "   –                      ".into()
        } else {
            format!("{:>4.2} (least {least_gap:.2}) of {:>4} px", out.gap, out.crossed)
        };
        let (what, took) = (format!("{old} → {new}"), more.as_ref().map_or(0.0, |(_, _, t)| t.open + t.key + t.apply));
        writeln!(
            told,
            "  change {what:<24} error {:>6.3} (least {least:.3}) {limit:>6.3} {}  gap {gap}  elsewhere {:>6} px, at most {:>3}  {took:.2} s  {}",
            out.error,
            if fine { "ok   " } else { "WORSE" },
            out.elsewhere.0,
            out.elsewhere.1,
            how.join("; ")
        )?;
        let mut perfect = out.is_unseen() && how.is_empty();
        if let Some((close, (as_good, five), times)) = &more {
            let Closely { left, pale, tint, above, tone, .. } = close;
            perfect &= [left, pale, tint, above].iter().all(|(n, _)| *n == 0) && *as_good;
            perfect &= tone.is_none_or(|(dark, colour)| (dark - 1.0).abs() < 0.08 && colour < 6.0);
            let off = |(n, most): &(usize, u32)| if *n == 0 { "0".to_owned() } else { format!("{n} px ({most})") };
            let tone = tone.map_or("–".into(), |(dark, colour)| format!("{dark:.2} as dark, colour {colour:.1} off"));
            writeln!(
                told,
                "      {} leftover {}, lighter {}, tinted {}, other ink {}, {tone}, {five}; open {:.2} s, key {:.0} ms, apply {:.2} s",
                if perfect { "  " } else { "!!" },
                off(left),
                off(pale),
                off(tint),
                off(above),
                times.open,
                1000.0 * times.key,
                times.apply
            )?;
            let places = close.places.iter().map(|([x, y], n)| format!("{x},{y} ({n} px)")).collect::<Vec<_>>().join("  ");
            let [x, y] = corner(&letters, &sheet.letters(&other[*row])?, was);
            writeln!(notes, "change {} ({what}), its picture starts at {x},{y} of the page; leftovers at {places}", k + 1)?;
        }
        let wide: Vec<Letter> = letters.iter().copied().chain(sheet.letters(&other[*row])?).collect();
        let cuts = [*was, &after, &want].map(|page| around(page, &wide));
        self.keep(&format!("watermark-{name}-{}", k + 1), &cuts.each_ref())?;
        Ok((fine, perfect))
    }

    /// Replace a word of a repeated watermark in all its copies, as Find and Replace does, and say how many it reaches. `text`: what a
    /// copy says, the word and what takes its place.
    fn replaced_everywhere(&self, case: &Case, bytes: &Arc<Vec<u8>>, (text, old, new): (&str, &str, &str), told: &mut String) -> Result<()> {
        let copies = case.sheet.rows.iter().filter(|r| r.text == text).count();
        let (mut session, id) = open(bytes)?;
        let query = Replace { find: old.into(), with: new.into(), ..Default::default() };
        let start = Instant::now();
        let plan = session.get(id).context("the sample")?.plan_replace(&[0], &query, Which::All, None)?;
        let (replaced, skipped) = (plan.replaced, plan.skipped_total());
        if let Some(edit) = plan.edit {
            session.apply(id, edit)?;
        }
        let took = start.elapsed().as_secs_f64();
        let mut rows = case.sheet.rows.clone();
        rows.iter_mut().filter(|r| r.text.contains(old)).for_each(|r| r.text = r.text.replace(old, new));
        let want = shown(&case.page(&case.sheet, &rows)?, case.ppi)?;
        let (was, after) = (shown(bytes, case.ppi)?, shown(&session.save_bytes(id)?, case.ppi)?);
        let apart = |a: &Page| a.px.iter().zip(&want.px).map(|(a, b)| by_colour(*a, *b)).filter(|d| *d > 40.0).sum::<f64>();
        let error = apart(&after) / apart(&was).max(1e-9);
        let why: Vec<String> = plan
            .skipped
            .iter()
            .filter(|(_, n)| **n > 0)
            .map(|(why, n)| format!("{n} {}", why.wording()))
            .chain(plan.refusals.first().cloned())
            .collect();
        writeln!(
            told,
            "  replace all {old} → {new}: {replaced} of {copies} copies replaced, {skipped} skipped, error {error:.3}, {took:.2} s  {}",
            why.join("; ")
        )?;
        Ok(())
    }

    /// The group, `at_once` samples at a time. How many came out worse than recorded.
    pub(super) fn watermarks(&mut self, only: Option<&str>, at_once: usize) -> Result<usize> {
        let mut cases = cases(&mut self.fonts)?;
        cases.retain(|c| only.is_none_or(|only| c.name.contains(only)));
        let (bench, bad) = (&*self, AtomicUsize::new(0));
        at_the_same_time(&cases, at_once, |case| {
            let mut told = String::new();
            let good = bench.case(case, &mut told).with_context(|| case.name);
            // What was measured until something went wrong is worth seeing too.
            print!("{told}");
            bad.fetch_add(usize::from(!good?), Ordering::Relaxed);
            Ok(())
        })?;
        Ok(bad.into_inner())
    }

    /// What is found on the first page of a real scan: how many paragraphs and where, never what they say. With `change`, a
    /// character of each row is changed as well, each on a page of its own and `at_once` of them at a time; a folder for pictures
    /// gets each before and after.
    pub(super) fn look_at(&self, path: &Path, change: bool, at_once: usize) -> Result<()> {
        let bytes = Arc::new(std::fs::read(path).with_context(|| path.display().to_string())?);
        let (mut session, id) = open(&bytes)?;
        let start = Instant::now();
        session.recognize_text(id, &[0], OcrSettings { native_text_only: true, ..Default::default() }).map_err(|e| anyhow!(e))?;
        let took = start.elapsed().as_secs_f64();
        let doc = session.get(id).context("the scan")?;
        let info = doc.info.pages.first().context("a page")?;
        let wide = doc.page_images(0).iter().map(|i| i.width).max().unwrap_or(0);
        let ppi = 72.0 * f64::from(wide.max(1)) / f64::from(info.width);
        let read = Read::of(&session, id, ppi)?;
        println!("{} paragraphs, read in {took:.2} s", read.blocks.len());
        let bytes = session.save_bytes(id)?;
        let was = shown(&bytes, ppi)?;
        self.keep("look", &[&boxed(&was, &read, &[])])?;
        let mut rows = Vec::new();
        for (i, (block, frame)) in read.blocks.iter().zip(&read.frames).enumerate() {
            let ([x, y], [w, h]) = (frame.origin.map(f64::round), frame.size.map(f64::round));
            let letters = letters_of(&block.text).len();
            println!("{i:>4}: {} rows, {letters:>3} characters, from {x} {y}, {w} × {h}, falls {:.1}°", block.rows.len(), falls(frame));
            rows.extend((0..block.editor_text.lines().count()).filter(|_| change).map(|row| (i, row)));
        }
        at_the_same_time(&rows, at_once, |(i, row)| {
            let (block, frame) = (&read.blocks[*i], &read.frames[*i]);
            let lines: Vec<&str> = block.editor_text.lines().collect();
            let Some(line) = with_another(lines[*row]) else { return Ok(()) };
            let draft: Vec<&str> = lines.iter().enumerate().map(|(k, other)| if k == *row { line.as_str() } else { other }).collect();
            let one = Recognized { bytes: bytes.clone(), block: *i, text: block.editor_text.clone(), draft: draft.join("\n") };
            let mut plain = false;
            let (after, took) = match self::change(&one, &mut plain)? {
                Made::Not(why) => {
                    println!("{i:>4}, row {row}: {why}");
                    return Ok(());
                }
                Made::Set(bytes, took) => (shown(&bytes, ppi)?, took),
            };
            same_size(&[&was, &after])?;
            let high = frame.size[1] / block.rows.len().max(1) as f64;
            let own = pixels(frame, [-0.6 * high, -0.35 * high, frame.size[0] + 0.6 * high, frame.size[1] + 0.35 * high], (was.w, was.h));
            let mut near = vec![false; was.px.len()];
            own.iter().for_each(|i| near[*i] = true);
            let count = |here: bool| (0..near.len()).filter(|i| near[*i] == here && was.px[*i] != after.px[*i]).count();
            let how = if plain { "typed over the scan" } else { "" };
            println!(
                "{i:>4}, row {row}: {} px of it changed, {} elsewhere, open {:.2} s, key {:.0} ms, apply {:.2} s  {how}",
                count(true),
                count(false),
                took.open,
                1000.0 * took.key,
                took.apply
            );
            let cut = |page: &Page| around(page, &[Letter { c: ' ', corners: frame.corners() }]);
            self.keep(&format!("look-{i}-{row}"), &[&cut(&was), &cut(&after)])
        })
    }
}

/// Do `work` for each of `items`, `at_once` of them at a time, the first of them first.
fn at_the_same_time<T: Sync>(items: &[T], at_once: usize, work: impl Fn(&T) -> Result<()> + Sync) -> Result<()> {
    let next = AtomicUsize::new(0);
    let some = || -> Result<()> {
        while let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
            work(item)?;
        }
        Ok(())
    };
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..at_once.max(1)).map(|_| scope.spawn(some)).collect();
        workers.into_iter().try_for_each(|w| w.join().map_err(|_| anyhow!("a sample stopped short"))?)
    })
}

/// `line` with the character nearest its middle that can be changed for another of its kind.
fn with_another(line: &str) -> Option<String> {
    let chars: Vec<char> = line.chars().collect();
    let middle = chars.len() / 2;
    let other = |c: char| match c {
        '0'..='8' => char::from_u32(u32::from(c) + 1),
        '9' => Some('3'),
        'a'..='y' | 'A'..='Y' => char::from_u32(u32::from(c) + 1),
        '\u{4e00}'..='\u{9fff}' => chars.iter().rev().copied().chain(['文']).find(|o| *o != c && matches!(o, '\u{4e00}'..='\u{9fff}')),
        _ => None,
    };
    let (at, new) = (0..chars.len()).filter_map(|i| Some((i, other(chars[i])?))).min_by_key(|(i, _)| i.abs_diff(middle))?;
    Some(chars.iter().enumerate().map(|(i, c)| if i == at { new } else { *c }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letters(falls: f64) -> Vec<Letter> {
        let (sin, cos) = falls.to_radians().sin_cos();
        let at = |u: f64, v: f64| [200.0 + u * cos - v * sin, 200.0 + u * sin + v * cos];
        (0..4)
            .map(|k| 20.0 * f64::from(k))
            .zip("四字一行".chars())
            .map(|(u, c)| Letter { c, corners: [at(u, 0.0), at(u + 20.0, 0.0), at(u + 20.0, 20.0), at(u, 20.0)] })
            .collect()
    }

    /// The box a change is measured in runs along the row, whichever way that is.
    #[test]
    fn a_rows_frame_holds_its_letters_and_little_more() {
        for falls in [0.0, 15.0, -35.0, 90.0] {
            let letters = letters(falls);
            let frame = frame_of(&letters).unwrap();
            assert!((frame.size[0] - 80.0).abs() < 1e-6 && (frame.size[1] - 20.0).abs() < 1e-6, "{:?} at {falls}", frame.size);
            let inside = pixels(&frame, [0.0, 0.0, 80.0, 20.0], (400, 400));
            assert!((inside.len() as f64 - 1600.0).abs() < 60.0, "{} pixels at {falls}", inside.len());
            let held = inside.iter().filter(|i| letters.iter().any(|l| l.holds([(*i % 400) as f64 + 0.5, (*i / 400) as f64 + 0.5]))).count();
            assert!(held >= inside.len() - 40, "{held} of {} at {falls}", inside.len());
        }
    }

    /// A page changed as it should be has no error, one left alone the whole of it, and what changes far off is counted.
    #[test]
    fn a_change_is_measured_where_it_is_and_the_rest_of_the_page_apart() {
        let (letters, w) = (letters(-35.0), 400);
        let frame = frame_of(&letters).unwrap();
        let page = |dark: &dyn Fn([f64; 2]) -> bool| Page {
            w,
            h: w,
            px: (0..w * w).map(|i| if dark(inside(&frame, i % w, i / w)) { [20; 3] } else { [250; 3] }).collect(),
        };
        let bar = |from: f64, to: f64| move |[u, v]: [f64; 2]| from < u && u < to && 5.0 < v && v < 15.0;
        let (was, want) = (page(&bar(20.0, 30.0)), page(&bar(24.0, 38.0)));
        let measure = |after: &Page| compare(&Pages { was: &was, want: &want, bare: &want, after, again: &want }, &frame, 1.0, |_| false).unwrap().0;
        assert_eq!((measure(&want).error, measure(&want).elsewhere), (0.0, (0, 0)));
        assert_eq!(measure(&was).error, 1.0);
        let mut other = want.clone();
        other.px[3 * w + 3] = [200; 3];
        assert_eq!(measure(&other).elsewhere, (1, 50));
    }

    /// Level text is meant where a watermark crosses it, and the watermark beside it, though the upright box around that holds
    /// all of the text.
    #[test]
    fn a_press_means_the_text_under_it_before_the_watermark_across_it() {
        let one = |frame: Tilted| Pressable { frame, rows: 1, lines: vec![frame] };
        let row = |y: f64| one(Tilted::level([100.0, y, 500.0, y + 20.0]));
        let (sin, cos) = (-35.0f64).to_radians().sin_cos();
        let mark = Tilted { origin: [100.0, 300.0], along: [cos, sin], down: [-sin, cos], size: [400.0, 30.0] };
        let texts = [row(100.0), row(160.0), one(mark)];
        let on = mark.point([240.0, 15.0]);
        assert_eq!(meant(&texts, 2.0, on), Some(1), "{on:?} is on both");
        assert_eq!(meant(&texts, 2.0, mark.point([120.0, 15.0])), Some(2));
        assert_eq!(meant(&texts, 2.0, [450.0, 240.0]), None, "in the upright box around the mark, but not on it");
        // One paragraph of both rows: what shows between them is the watermark's.
        let both = Pressable { frame: Tilted::level([100.0, 100.0, 500.0, 180.0]), rows: 2, lines: vec![row(100.0).frame, row(160.0).frame] };
        let texts = [both, one(mark)];
        let between = mark.point([280.0, 15.0]);
        assert!((122.0..158.0).contains(&between[1]), "{between:?}");
        assert_eq!((meant(&texts, 2.0, between), meant(&texts, 2.0, on)), (Some(1), Some(0)));
        assert_eq!(meant(&texts, 2.0, [130.0, 140.0]), Some(0), "nothing else is there");
    }

    /// A word that several rows of a paragraph have is changed in the row that is meant.
    #[test]
    fn a_word_is_changed_in_its_own_row() {
        let row = letters_of("the second row");
        assert_eq!(replaced("the first row\nthe second row", &row, "the", "its").as_deref(), Some("the first row\nits second row"));
        assert_eq!(replaced("the first row\nsecond row", &row, "the", "its"), None);
    }

    #[test]
    fn directions_are_compared_round_the_circle() {
        assert_eq!(turn_between(-179.0, 179.0), 2.0);
        assert_eq!(turn_between(-35.0, 0.0), 35.0);
    }
}
