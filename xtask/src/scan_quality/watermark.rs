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
use halopdf_engine::ocr::OcrSettings;
use halopdf_engine::{DocId, Edit, Session, TextBlock, Tilted};

use super::print::{Page, Type};
use super::sheet::{Kind, Letter, Paper, Row, Shape, Sheet, Way};
use super::typed::{Mark, Press};
use super::{Bench, Face, Fonts, Recognized, SLACK, SONGTI, TIMES, by_colour, grey, open, pdf, same_size, shown};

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
    ("seal", Known { level: [4, 44, 44], turned: [0, 0, 0], errors: &[0.038, 1.937, 1.068, 0.114] }),
    ("typed, marks as text", Known { level: [8, 288, 288], turned: [10, 65, 32], errors: &[0.0, 0.0, 0.0, 0.0, 0.0] }),
    ("typed, marks in a form", Known { level: [8, 288, 288], turned: [10, 65, 32], errors: &[0.0, 0.0, 0.0, 0.0, 0.0] }),
    ("typed, marks a picture", Known { level: [8, 288, 288], turned: [0; 3], errors: &[0.0, 0.0, 0.0, 0.0] }),
];

/// A word changed for another: the row it is in, of the sheet's.
#[derive(Clone, Copy)]
struct Change(usize, &'static str, &'static str);

struct Case {
    name: &'static str,
    ppi: f64,
    sheet: Sheet,
    changes: Vec<Change>,
    /// The sheet is the page of a PDF whose words are text, not a scan.
    typed: Option<(Press, Mark)>,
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

/// Which of `texts`, the box of each paragraph and how many rows it has, a press at `p` means. This is what
/// `edit_text_ui::slant::text_at` does in the app, which the samples can't reach: level text comes before turned text, and
/// slanted text last; of two that run alike the one whose row is nearer, a small one before a large one, and then the later.
fn meant(texts: &[(Tilted, usize)], room: f64, p: [f64; 2]) -> Option<usize> {
    let way = |frame: &Tilted| {
        let [x, y] = frame.along;
        match (x > 0.0, x.abs().min(y.abs()) < 0.17) {
            (true, true) if y.abs() < 0.17 => 0,
            (_, true) => 1,
            _ => 2,
        }
    };
    let away = |frame: &Tilted, rows: usize| {
        let high = frame.size[1] / rows.max(1) as f64;
        ((frame.own(p)[1] / high.max(1e-3)).rem_euclid(1.0) - 0.5).abs() * high + 0.5 * high
    };
    let over = texts.iter().map(|(frame, rows)| (frame.grown(room, room), *rows)).enumerate().filter(|(_, (frame, _))| frame.contains(p));
    let rank = |(i, (frame, rows)): &(usize, (Tilted, usize))| (way(frame), away(frame, *rows), std::cmp::Reverse(*i));
    let best = over.min_by(|a, b| {
        let (a, b) = (rank(a), rank(b));
        a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2))
    });
    best.map(|(i, _)| i)
}

impl Read {
    fn of(session: &Session, id: DocId, ppi: f64) -> Result<Read> {
        let doc = session.get(id).context("the sample")?;
        let (blocks, info) = (doc.text_blocks(0), doc.info.pages.first().context("a page")?);
        let scale = ppi / 72.0;
        let frames = blocks.iter().map(|b| b.frame.mapped(|[x, y]| info.user_to_view_f64(x, y).map(|v| v * scale))).collect();
        Ok(Read { blocks, frames, scale })
    }

    /// The paragraph a press at `p` means. Beside its first and its last letter a box is caught from further away.
    fn pressed(&self, p: [f64; 2]) -> Option<usize> {
        let texts =
            |more: f64| self.frames.iter().map(|f| f.grown(more * self.scale, 0.0)).zip(self.blocks.iter().map(|b| b.rows.len())).collect::<Vec<_>>();
        meant(&texts(0.0), ROOM * self.scale, p).or_else(|| meant(&texts(EDGE_REACH), ROOM * self.scale, p))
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

/// The rows of a sample one by one, for a look at which of them fall short.
fn listed(read: &Read, rows: &[Truth], measured: &[Tally]) -> String {
    let line = |(row, one): (&Truth, &Tally)| {
        let (text, all, found) = (row.text().iter().collect::<String>(), one.all, one.found);
        let whole = found == all && one.off <= 1.0 && one.spaces == 0;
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
#[derive(Clone, Copy, Debug, Default)]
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
    took: f64,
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
/// from where other ink crosses them.
fn compare(pages: &Pages, frame: &Tilted, strength: f64, crossed: impl Fn(usize) -> bool) -> Result<Outcome> {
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
    Ok(Outcome { error, gap, least: off_by(again), crossed: gone.len(), elsewhere, took: 0.0 })
}

/// How a change was made.
enum Made {
    /// The page, and how long it took.
    Set(Arc<Vec<u8>>, f64),
    Not(&'static str),
}

/// Change the text of a paragraph as a user does.
fn change(read: &Recognized, plain: &mut bool) -> Result<Made> {
    let start = Instant::now();
    let (mut session, id) = open(&read.bytes)?;
    if session.apply(id, Edit::EditTextBlock { page: 0, block: read.block, text: read.draft.clone(), style: Default::default() }).is_err() {
        return Ok(Made::Not("refused"));
    }
    let bytes = session.save_bytes(id)?;
    let took = start.elapsed().as_secs_f64();
    *plain = session.get(id).context("the sample")?.text_blocks(0).iter().any(|b| !b.invisible);
    Ok(Made::Set(bytes, took))
}

/// Open the page `bytes`, on which the text was changed, change it back and undo that. An error says what doesn't work.
fn changed_again(read: &Recognized, bytes: &Arc<Vec<u8>>) -> Result<()> {
    let says = |session: &Session, id: DocId, text: &str| -> Result<usize> {
        let blocks = session.get(id).context("the sample")?.text_blocks(0);
        blocks.iter().position(|b| letters_of(&b.editor_text) == letters_of(text)).context("the new text can't be found")
    };
    let (mut session, id) = open(bytes)?;
    let block = says(&session, id, &read.draft)?;
    let first = session.save_bytes(id)?;
    session.apply(id, Edit::EditTextBlock { page: 0, block, text: read.text.clone(), style: Default::default() })?;
    says(&session, id, &read.text)?;
    session.undo(id)?;
    says(&session, id, &read.draft)?;
    if shown(&session.save_bytes(id)?, 72.0)? != shown(&first, 72.0)? {
        bail!("undoing a second change doesn't give the first one's page");
    }
    Ok(())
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

/// The part of `page` around `letters`, for a look at it.
fn around(page: &Page, letters: &[Letter]) -> Page {
    let points = letters.iter().flat_map(|l| l.corners);
    let b = points.fold([f64::MAX, f64::MAX, 0.0, 0.0], |b: [f64; 4], p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]);
    let high = letters.first().map_or(40.0, |l| (l.corners[3][0] - l.corners[0][0]).hypot(l.corners[3][1] - l.corners[0][1]));
    let within = |v: f64, max: usize| v.clamp(0.0, max as f64) as usize;
    let (x0, y0) = (within(b[0] - high, page.w), within(b[1] - 0.6 * high, page.h));
    let (x1, y1) = (within(b[2] + high, page.w), within(b[3] + 0.6 * high, page.h));
    let px = (y0..y1).flat_map(|y| page.px[y * page.w + x0..y * page.w + x1].iter().copied()).collect();
    Page { w: x1 - x0, h: y1 - y0, px }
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
        for (k, Change(row, old, new)) in changes.iter().enumerate() {
            let own = &sheet.rows[*row];
            let block = index.iter().position(|i| i == row).and_then(|i| rows[i].block);
            let mut other = sheet.rows.clone();
            other[*row].text = own.text.replacen(old, new, 1);
            let want = shown(&case.page(sheet, &other)?, *ppi)?;
            let crosses = |kind: Kind| (kind == Kind::Body) != (own.kind == Kind::Body);
            let alone = Sheet { shapes: sheet.shapes.iter().filter(|(_, kind, _)| !crosses(*kind)).copied().collect(), ..sheet.clone() };
            let bare = case.page(&alone, &other.iter().filter(|r| !crosses(r.kind)).cloned().collect::<Vec<_>>())?;
            let bare = shown(&bare, *ppi)?;
            let other_sheet = Sheet { grain: 1, ..sheet.clone() };
            let again = shown(&case.page(&other_sheet, &other)?, *ppi)?;
            let mut plain = false;
            let recognized = block.map(|block| {
                let text = read.blocks[block].editor_text.clone();
                let draft = replaced(&text, &letters_of(&own.text), old, new);
                (draft.is_some(), Recognized { bytes: bytes.clone(), block, draft: draft.unwrap_or_default(), text })
            });
            let made = match &recognized {
                None => Made::Not("not found"),
                Some((false, _)) => Made::Not("misread"),
                Some((true, read)) => change(read, &mut plain)?,
            };
            let frame = frame_of(&texts[*row]).context("a row without letters")?;
            let (before, now) = (sheet.cover(own)?, sheet.cover(&other[*row])?);
            let crossers = sheet.rows.iter().filter(|r| crosses(r.kind)).map(|r| sheet.cover(r));
            let crossers = crossers.chain(sheet.shapes.iter().filter(|(_, kind, _)| crosses(*kind)).map(|(shape, ..)| Ok(sheet.shape(*shape))));
            let crossers = crossers.collect::<Result<Vec<_>>>()?;
            let times = sheet.grown.unwrap_or(1.0);
            let crossed = |i: usize| {
                let (x, y) = (((i % was.w) as f64 / times) as usize, ((i / was.w) as f64 / times) as usize);
                before.at(x, y) > 0.5 && now.at(x, y) < 0.02 && crossers.iter().any(|c| c.at(x, y) > 0.6)
            };
            let after = match &made {
                Made::Set(bytes, ..) => shown(bytes, *ppi)?,
                Made::Not(_) => was.clone(),
            };
            let mut out = compare(&Pages { was: &was, want: &want, bare: &bare, after: &after, again: &again }, &frame, own.strength, crossed)?;
            let how = match made {
                Made::Not(why) => {
                    out.gap = 1.0;
                    why.to_owned()
                }
                Made::Set(bytes, took) => {
                    out.took = took;
                    let wrong = recognized.as_ref().and_then(|(_, read)| changed_again(read, &bytes).err()).map(|e| e.to_string());
                    let plain = if plain && typed.is_none() { "typed over the scan" } else { "" };
                    [plain.to_owned(), wrong.unwrap_or_default()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("; ")
                }
            };
            let limit = known.errors.get(k).copied().unwrap_or(f64::INFINITY);
            let fine = out.error <= limit + SLACK;
            good &= fine;
            let [least, least_gap] = out.least;
            let gap = if out.crossed < 12 {
                "   –                      ".into()
            } else {
                format!("{:>4.2} (least {least_gap:.2}) of {:>4} px", out.gap, out.crossed)
            };
            let what = format!("{old} → {new}");
            writeln!(
                told,
                "  change {what:<24} error {:>6.3} (least {least:.3}) {limit:>6.3} {}  gap {gap}  elsewhere {:>6} px, at most {:>3}  {:.2} s  {how}",
                out.error,
                if fine { "ok   " } else { "WORSE" },
                out.elsewhere.0,
                out.elsewhere.1,
                out.took
            )?;
            let wide: Vec<Letter> = texts[*row].iter().copied().chain(sheet.letters(&other[*row])?).collect();
            let cuts = [&was, &after, &want].map(|page| around(page, &wide));
            self.keep(&format!("watermark-{name}-{}", k + 1), &cuts.each_ref())?;
        }
        Ok(good)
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
            println!("{i:>4}, row {row}: {} px of it changed, {} elsewhere, {took:.2} s  {how}", count(true), count(false));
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

const SONGTI_BOLD: Face = Face(SONGTI, 1, None, 0.0, 0);
const SONGTI_BLACK: Face = Face(SONGTI, 0, None, 0.0, 0);
const SONGTI_BOOK: Face = Face(SONGTI, 6, None, 0.0, 0);
const HEITI: Face = Face("STHeiti Medium.ttc", 1, None, 0.0, 0);

/// A photographed page and one from a scanner.
const PHOTO: Paper = Paper { colour: [240.0, 235.0, 231.0], shade: 0.07, web: 0.012, grain: 2.4 };
const SCANNED: Paper = Paper { colour: [252.0, 252.0, 250.0], shade: 0.0, web: 0.0, grain: 1.0 };

/// Sets rows of one sheet.
struct Set<'a>(&'a mut Fonts);

impl Set<'_> {
    fn face(&mut self, face: Face, size: f64) -> Result<Type> {
        self.0.set(&Face(face.0, face.1, face.2, size, face.4))
    }

    /// The bundled Chinese face that looks written, which is what certificates are set in.
    fn kai(&self, size: f64) -> Result<Type> {
        let face = halopdf_fonts::CRAFT_FONTS.iter().find(|f| f.family == "LXGW WenKai Lite").context("built without craft-fonts")?;
        Ok(Type { font: Arc::new(face.bytes.to_vec()), index: 0, weight: None, size, spread: 0.0 })
    }
}

fn body(text: &str, set: &Type, at: [f64; 2]) -> Row {
    Row {
        text: text.into(),
        set: set.clone(),
        kind: Kind::Body,
        ink: [22, 22, 26],
        strength: 1.0,
        way: Way::Straight(0.0),
        at,
        tracking: 0.0,
        hollow: None,
    }
}

/// `texts` one under the other, `pitch` apart.
fn rows(texts: &[&str], set: &Type, [x, y]: [f64; 2], pitch: f64) -> Vec<Row> {
    texts.iter().enumerate().map(|(i, text)| body(text, set, [x, y + pitch * i as f64])).collect()
}

/// A watermark all over a page of `size`: `mark` again and again, `along` apart on a line and the lines `down` apart, every
/// second line moved on by half of `along`. Those that aren't on the page at all are left out.
fn all_over(size: (usize, usize), mark: &Row, along: f64, down: f64) -> Vec<Row> {
    let falls = mark.falls().unwrap_or(0.0);
    let (sin, cos) = falls.to_radians().sin_cos();
    let mut out = Vec::new();
    for j in -30..=30i32 {
        for i in -12..=12i32 {
            let (u, v) = (along * (f64::from(i) + 0.5 * f64::from(j.rem_euclid(2))), down * f64::from(j));
            let at = [mark.at[0] + u * cos - v * sin, mark.at[1] + u * sin + v * cos];
            let end =
                [at[0] + mark.set.size * mark.text.chars().count() as f64 * cos, at[1] + mark.set.size * mark.text.chars().count() as f64 * sin];
            let inside = |p: [f64; 2]| (-20.0..size.0 as f64 + 20.0).contains(&p[0]) && (-20.0..size.1 as f64 + 20.0).contains(&p[1]);
            if inside(at) || inside(end) || inside([0.5 * (at[0] + end[0]), 0.5 * (at[1] + end[1])]) {
                out.push(Row { at, ..mark.clone() });
            }
        }
    }
    out
}

fn mark(text: &str, set: Type, ink: [u8; 3], strength: f64, falls: f64, at: [f64; 2]) -> Row {
    Row { text: text.into(), set, kind: Kind::Mark, ink, strength, way: Way::Straight(falls), at, tracking: 0.0, hollow: None }
}

/// The marks that say `text`, the one nearest the middle of the page first.
fn nearest(rows: &[Row], text: &str, (w, h): (usize, usize)) -> Result<usize> {
    let off = |r: &Row| {
        let (sin, cos) = r.falls().unwrap_or(0.0).to_radians().sin_cos();
        let half = 0.5 * r.set.size * r.text.chars().count() as f64;
        (r.at[0] + half * cos - 0.5 * w as f64).hypot(r.at[1] + half * sin - 0.5 * h as f64)
    };
    let found = rows.iter().enumerate().filter(|(_, r)| r.kind == Kind::Mark && r.text == text);
    found.min_by(|a, b| off(a.1).total_cmp(&off(b.1))).map(|(i, _)| i).with_context(|| format!("no mark says {text}"))
}

/// The rows of an ordinary Chinese page.
const PROSE: [&str; 8] = [
    "本次活动面向全体学员开放，报名时间为三月一日至三月十五日。",
    "每位学员最多选择两门课程，选定以后不能随意更换。",
    "上课地点在东楼二层，请提前十分钟到场并完成签到。",
    "课程结束后统一组织考核，成绩合格者发给结业证明。",
    "考核分为笔试和实际操作两部分，各占总分的一半。",
    "因故不能参加的学员，应当在开课前三天提出申请。",
    "教室内请保持安静，离开时带走自己的物品和纸张。",
    "其他事项另行通知，如有疑问可以向值班人员询问。",
];

const SHEET: (usize, usize) = (1400, 1000);

fn plain_sheet(rows: Vec<Row>) -> Sheet {
    Sheet { size: SHEET, paper: SCANNED, shapes: Vec::new(), rows, over: false, turned: 0.0, blur: 0.8, quality: 88, grown: None, grain: 0 }
}

fn certificate(set: &mut Set) -> Result<Case> {
    const SIZE: (usize, usize) = (2400, 1680);
    let (title, text, prize, foot) = (set.kai(150.0)?, set.face(SONGTI_BOLD, 52.0)?, set.face(SONGTI_BLACK, 132.0)?, set.face(HEITI, 46.0)?);
    let mut all = vec![
        Row { tracking: 0.55, ..body("荣誉", &title, [620.0, 350.0]) },
        Row { tracking: 0.55, ..body("证书", &title, [1420.0, 350.0]) },
        body("示例学院作品《云上书房——面向社区读者的借阅与共读平台》", &text, [296.0, 575.0]),
        body("在第一届校园阅读节作品征集活动中荣获", &text, [186.0, 655.0]),
        Row { ink: [188, 34, 40], tracking: 1.0, ..body("二等奖", &prize, [870.0, 885.0]) },
        body("参赛学生：张三、李四、王五、赵六", &text, [296.0, 1070.0]),
        body("指导教师：甲老师、乙老师", &text, [296.0, 1147.0]),
        body("证书编号：00001234", &text, [296.0, 1224.0]),
        body("校园阅读节示例组织委员会", &foot, [1190.0, 1432.0]),
        body("2026年12月25日", &foot, [1440.0, 1500.0]),
    ];
    let grey = [128, 128, 132];
    let long = mark("第一届校园阅读节示例证书样张", set.kai(46.0)?, grey, 1.0, -34.0, [420.0, 1010.0]);
    let short = Row { text: "YD2026".into(), at: [470.0, 1235.0], ..long.clone() };
    let marks = [all_over(SIZE, &long, 1130.0, 300.0), all_over(SIZE, &short, 1130.0, 300.0)].concat();
    let (ring, seal_ink) = (set.face(SONGTI_BOLD, 50.0)?, [206, 44, 44]);
    let seal = |text: &str, set: &Type, way, at| Row { kind: Kind::Seal, ink: seal_ink, strength: 0.92, way, ..body(text, set, at) };
    let middle = [1675.0, 1425.0];
    all.push(seal("校园阅读节示例专用章", &ring, Way::Round(118.0), middle));
    all.push(seal("示例印章", &set.face(SONGTI_BOLD, 44.0)?, Way::Straight(0.0), [middle[0] - 88.0, middle[1] + 118.0]));
    all.extend(marks);
    let blue = [36, 50, 96];
    let mut shapes = vec![
        (Shape::Ring { centre: middle, radius: 182.0, width: 7.0 }, Kind::Seal, seal_ink),
        (Shape::Star { centre: middle, radius: 48.0 }, Kind::Seal, seal_ink),
        (Shape::Star { centre: [1200.0, 285.0], radius: 95.0 }, Kind::Body, [226, 92, 40]),
        (Shape::Ring { centre: [1200.0, 285.0], radius: 105.0, width: 10.0 }, Kind::Body, [120, 40, 60]),
    ];
    for (inset, width) in [(46.0, 7.0), (64.0, 3.0), (84.0, 2.0)] {
        let (r, b) = (SIZE.0 as f64 - inset, SIZE.1 as f64 - inset);
        for (from, to) in [([inset, inset], [r, inset]), ([r, inset], [r, b]), ([r, b], [inset, b]), ([inset, b], [inset, inset])] {
            shapes.push((Shape::Line { from, to, width }, Kind::Body, blue));
        }
    }
    for (x, y) in [(160.0, 160.0), (2240.0, 160.0), (160.0, 1520.0), (2240.0, 1520.0)] {
        for (dx, dy, radius) in [(0.0, 0.0, 44.0), (-32.0, 20.0, 26.0), (30.0, -22.0, 26.0), (0.0, 0.0, 14.0)] {
            shapes.push((Shape::Ring { centre: [x + dx, y + dy], radius, width: 4.0 }, Kind::Body, blue));
        }
    }
    let changes = vec![
        Change(0, "誉", "光"),
        Change(1, "证", "文"),
        Change(2, "借阅", "交流"),
        Change(3, "征集", "评选"),
        Change(4, "等", "级"),
        Change(5, "李四", "周七"),
        Change(6, "甲", "丙"),
        Change(7, "0000", "5802"),
        Change(8, "组织", "评审"),
        Change(9, "25", "28"),
        Change(nearest(&all, &long.text, SIZE)?, "阅读", "诗歌"),
        Change(nearest(&all, &short.text, SIZE)?, "2026", "2025"),
    ];
    let sheet = Sheet { size: SIZE, paper: PHOTO, shapes, rows: all, over: false, turned: 0.0, blur: 0.9, quality: 85, grown: None, grain: 0 };
    Ok(Case { name: "certificate", ppi: 205.0, sheet, changes, typed: None })
}

/// [`PROSE`] under the marks `marks`, one of which is changed too. The words of `changes` lie under a mark, but for one that
/// shows how a word beside them comes out.
fn marked(name: &'static str, set: &Type, marks: Vec<Row>, changes: &[Change], (old, new): (&'static str, &'static str)) -> Result<Case> {
    let mut all = rows(&PROSE, set, [130.0, 190.0], 92.0);
    let text = marks.iter().find(|m| m.text.contains(old)).map(|m| m.text.clone()).with_context(|| format!("no mark has {old}"))?;
    all.extend(marks);
    let mark = Change(nearest(&all, &text, SHEET)?, old, new);
    Ok(Case { name, ppi: 150.0, sheet: plain_sheet(all), changes: changes.iter().copied().chain([mark]).collect(), typed: None })
}

/// The samples. Their words are made up.
fn cases(fonts: &mut Fonts) -> Result<Vec<Case>> {
    let set = &mut Set(fonts);
    let mut out = vec![certificate(set)?];
    let (book, bold) = (set.face(SONGTI_BOOK, 36.0)?, set.face(SONGTI_BOLD, 36.0)?);
    let beside = Change(5, "三天", "五天");
    let dense = mark("内部资料请勿外传", set.face(SONGTI_BOLD, 40.0)?, [134, 134, 138], 1.0, -30.0, [500.0, 560.0]);
    let changes = [Change(1, "不能", "不得"), Change(3, "合格", "优秀"), Change(5, "参加", "出席")];
    out.push(marked("dark and dense", &book, all_over(SHEET, &dense, 420.0, 112.0), &changes, ("请勿", "不可"))?);
    let red = mark("示例单位专用", set.face(HEITI, 62.0)?, [220, 36, 36], 0.34, -35.0, [470.0, 620.0]);
    let blue = Row { ink: [36, 76, 214], way: Way::Straight(28.0), at: [470.0, 380.0], ..red.clone() };
    let changes = [Change(1, "更换", "变动"), Change(3, "合格", "优秀"), Change(4, "操作", "动手"), beside];
    out.push(marked("red over the text", &bold, all_over(SHEET, &red, 560.0, 210.0), &changes, ("专用", "存档"))?);
    let changes = [Change(1, "最多", "至少"), Change(3, "合格", "优秀"), Change(4, "实际", "动手"), beside];
    out.push(marked("blue over the text", &bold, all_over(SHEET, &blue, 560.0, 210.0), &changes, ("单位", "公司"))?);
    for case in out.iter_mut().skip(2) {
        case.sheet.over = true;
        case.sheet.rows[3].ink = [186, 30, 36];
    }
    let big = Row { tracking: 0.1, ..mark("机密", set.face(HEITI, 470.0)?, [206, 206, 212], 1.0, -30.0, [300.0, 875.0]) };
    let hollow = Row { hollow: Some(9.0), ink: [222, 70, 70], strength: 0.8, ..big.clone() };
    let changes = [Change(1, "随意", "自行"), Change(4, "笔试", "面谈"), Change(5, "参加", "出席"), Change(0, "学员", "居民")];
    out.push(marked("one large word", &book, vec![big], &changes, ("机", "绝"))?);
    out.push(marked("one large outline", &book, vec![hollow], &changes, ("机", "绝"))?);
    out.push(table(set)?);
    out.push(contract(set)?);
    let faint = mark("示例单位内部使用", set.face(SONGTI_BOLD, 44.0)?, [186, 186, 190], 1.0, -35.0, [480.0, 640.0]);
    let faint = all_over(SHEET, &faint, 520.0, 170.0);
    let changes = [Change(1, "选择", "报读"), Change(3, "组织", "安排"), beside];
    let mut askew = marked("askew by 2 degrees", &book, faint.clone(), &changes, ("单位", "公司"))?;
    askew.sheet.turned = 2.0;
    out.push(askew);
    let mut poor = marked("compressed and enlarged", &bold, faint, &changes, ("单位", "公司"))?;
    // Drawn as small as it was taken from the screen, then made as large as the others.
    const LESS: f64 = 0.62;
    for row in &mut poor.sheet.rows {
        (row.set.size, row.at) = (row.set.size * LESS, row.at.map(|v| v * LESS));
    }
    poor.sheet.size = SHEET_SMALL;
    (poor.sheet.blur, poor.sheet.quality, poor.sheet.grown) = (0.45, 38, Some(1.0 / LESS));
    out.push(poor);
    out.push(directions(set)?);
    out.push(seal(set)?);
    for (name, mark) in [("typed, marks as text", Mark::Text), ("typed, marks in a form", Mark::Form), ("typed, marks a picture", Mark::Picture)] {
        out.push(typed_page(set, name, mark)?);
    }
    Ok(out)
}

/// A page of a PDF, with text in two languages and a watermark over it.
fn typed_page(set: &mut Set, name: &'static str, mark: Mark) -> Result<Case> {
    const TEXT: [&str; 4] = [
        "The meeting room on the second floor is open to all members.",
        "Please book it two days ahead and leave it as you found it.",
        "Lost keys are replaced at the front desk for a small fee.",
        "Questions about these rules can be sent to the office.",
    ];
    let latin = set.face(Face("Supplemental/Arial.ttf", 0, None, 0.0, 0), 34.0)?;
    let mut all = rows(&PROSE[..4], &set.kai(36.0)?, [130.0, 190.0], 92.0);
    all.extend(rows(&TEXT, &latin, [130.0, 570.0], 92.0));
    let grey = self::mark("示例单位内部使用", set.kai(60.0)?, [90, 90, 96], 0.4, -35.0, [330.0, 640.0]);
    all.extend(all_over(SHEET, &grey, 660.0, 230.0));
    let mut changes = vec![Change(1, "学员", "居民"), Change(3, "合格", "优秀"), Change(4, "second", "fourth"), Change(6, "keys", "bags")];
    if mark != Mark::Picture {
        changes.push(Change(nearest(&all, &grey.text, SHEET)?, "单位", "公司"));
    }
    let sheet = plain_sheet(all);
    let press = Press::of(&sheet, 150.0)?;
    Ok(Case { name, ppi: 150.0, sheet, changes, typed: Some((press, mark)) })
}

const SHEET_SMALL: (usize, usize) = (868, 620);

fn table(set: &mut Set) -> Result<Case> {
    let (head, cell) = (set.face(HEITI, 32.0)?, set.face(Face(TIMES, 0, None, 0.0, 0), 34.0)?);
    let columns = [120.0, 400.0, 640.0, 880.0, 1120.0];
    let lines = [
        ["材料名称", "数量", "单价", "金额", "备注"],
        ["甲类钢板", "128", "36.50", "4672.00", "A-01"],
        ["乙类钢板", "96", "41.25", "3960.00", "A-02"],
        ["铝合金条", "540", "7.80", "4212.00", "B-07"],
        ["紧固螺栓", "2300", "0.65", "1495.00", "C-11"],
        ["密封垫片", "860", "1.20", "1032.00", "C-15"],
        ["绝缘胶带", "75", "9.90", "742.50", "D-03"],
        ["合计", "3999", "", "16113.50", ""],
    ];
    let mut all = Vec::new();
    for (j, line) in lines.iter().enumerate() {
        for (text, x) in line.iter().zip(columns).filter(|(t, _)| !t.is_empty()) {
            let set = if text.is_ascii() { &cell } else { &head };
            all.push(body(text, set, [x + 24.0, 170.0 + 96.0 * j as f64]));
        }
    }
    let find = |text: &str| all.iter().position(|r| r.text == text).with_context(|| format!("no cell says {text}"));
    let mut changes = vec![
        Change(find("36.50")?, "36", "58"),
        Change(find("4212.00")?, "00", "75"),
        Change(find("C-11")?, "11", "24"),
        Change(find("3999")?, "3999", "4068"),
        Change(find("紧固螺栓")?, "螺栓", "铆钉"),
        Change(find("128")?, "128", "175"),
    ];
    let grey = mark("样张仅供测试", set.face(SONGTI_BOLD, 50.0)?, [178, 178, 184], 1.0, -35.0, [480.0, 620.0]);
    all.extend(all_over(SHEET, &grey, 480.0, 170.0));
    changes.push(Change(nearest(&all, &grey.text, SHEET)?, "测试", "练习"));
    let ink = [60, 60, 66];
    let mut sheet = plain_sheet(all);
    let (left, right, top, bottom) = (columns[0], 1300.0, 110.0, 110.0 + 96.0 * lines.len() as f64);
    let across = (0..=lines.len()).map(|j| top + 96.0 * j as f64).map(|y| Shape::Line { from: [left, y], to: [right, y], width: 2.0 });
    let down = columns.into_iter().chain([right]).map(|x| Shape::Line { from: [x, top], to: [x, bottom], width: 2.0 });
    sheet.shapes = across.chain(down).map(|s| (s, Kind::Body, ink)).collect();
    Ok(Case { name: "table", ppi: 150.0, sheet, changes, typed: None })
}

fn contract(set: &mut Set) -> Result<Case> {
    const TEXT: [&str; 10] = [
        "This agreement is made between the Supplier and the Customer named",
        "on the first page, and takes effect on 14 March 2026. The Supplier",
        "shall deliver the goods listed in Schedule A within thirty days of",
        "each order. Payment is due within sixty days of the invoice date.",
        "Either party may end this agreement by giving ninety days notice in",
        "writing. The Customer shall keep all drawings, prices and samples",
        "secret, both during the agreement and for five years afterwards.",
        "Any change to these terms must be made in writing and signed by",
        "both parties. If one term is found to be void, the others remain",
        "in force. Disputes are settled by the courts at the seller's seat.",
    ];
    let text = set.face(Face(TIMES, 0, None, 0.0, 0), 40.0)?;
    let mut all = rows(&TEXT, &text, [130.0, 150.0], 80.0);
    let grey =
        mark("CONFIDENTIAL", set.face(Face("Supplemental/Arial Bold.ttf", 0, None, 0.0, 0), 124.0)?, [198, 198, 204], 1.0, -33.0, [330.0, 800.0]);
    let above = [[-0.0, -430.0], [0.0, 0.0], [330.0, 390.0]].map(|[x, y]| Row { at: [grey.at[0] + x, grey.at[1] + y], ..grey.clone() });
    all.extend(above);
    let changes = vec![
        Change(0, "between", "amongst"),
        Change(3, "days", "week"),
        Change(6, "the", "its"),
        Change(1, "March", "April"),
        Change(nearest(&all, &grey.text, SHEET)?, "CONFID", "CREDID"),
    ];
    Ok(Case { name: "contract", ppi: 150.0, sheet: plain_sheet(all), changes, typed: None })
}

/// Rows of text in several directions on one page.
fn directions(set: &mut Set) -> Result<Case> {
    let (text, wide) = (set.face(SONGTI_BOLD, 40.0)?, set.face(HEITI, 40.0)?);
    let turned = |text: &str, set: &Type, falls, at| Row { way: Way::Straight(falls), ..body(text, set, at) };
    let all = vec![
        body("同一页上有几种方向的文字", &text, [420.0, 110.0]),
        turned("向下倾斜十五度的一行说明文字", &text, 15.0, [150.0, 220.0]),
        turned("向上倾斜三十五度的另一行", &wide, -35.0, [180.0, 860.0]),
        turned("横放着的九十度文字", &text, 90.0, [1240.0, 220.0]),
        Row { way: Way::Stacked, ..body("从上到下竖排的字", &wide, [1080.0, 250.0]) },
        turned("Rising text at 35 degrees", &set.face(Face(TIMES, 0, None, 0.0, 0), 42.0)?, -35.0, [560.0, 900.0]),
        body("最后一行仍然是水平的", &text, [300.0, 950.0]),
    ];
    let changes = vec![
        Change(0, "几种", "三种"),
        Change(1, "说明", "普通"),
        Change(2, "另一行", "第二行"),
        Change(3, "文字", "标题"),
        Change(4, "竖排", "直排"),
        Change(5, "text", "line"),
    ];
    Ok(Case { name: "several directions", ppi: 150.0, sheet: plain_sheet(all), changes, typed: None })
}

/// Text round a seal, which nothing is asked of yet, and rows under it.
fn seal(set: &mut Set) -> Result<Case> {
    let (text, ring) = (set.face(SONGTI_BOLD, 42.0)?, set.face(SONGTI_BOLD, 54.0)?);
    let (ink, middle) = ([206, 40, 42], [900.0, 560.0]);
    let pressed = |text: &str, set: &Type, way, at| Row { kind: Kind::Seal, ink, strength: 0.92, way, ..body(text, set, at) };
    let all = vec![
        body("以上内容经双方核对无误，特此确认。", &text, [140.0, 240.0]),
        body("单位名称：示例贸易有限公司", &text, [560.0, 540.0]),
        body("签署日期：2026年12月25日", &text, [560.0, 630.0]),
        pressed("示例贸易有限公司专用章", &ring, Way::Round(150.0), middle),
        pressed("合同专用", &set.face(SONGTI_BOLD, 46.0)?, Way::Straight(0.0), [middle[0] - 92.0, middle[1] + 150.0]),
    ];
    let mut sheet = plain_sheet(all);
    sheet.shapes = vec![
        (Shape::Ring { centre: middle, radius: 225.0, width: 9.0 }, Kind::Seal, ink),
        (Shape::Star { centre: middle, radius: 62.0 }, Kind::Seal, ink),
    ];
    let changes = vec![Change(0, "双方", "三方"), Change(1, "贸易", "建筑"), Change(2, "25日", "26号"), Change(4, "专用", "备案")];
    Ok(Case { name: "seal", ppi: 150.0, sheet, changes, typed: None })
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
        let measure = |after: &Page| compare(&Pages { was: &was, want: &want, bare: &want, after, again: &want }, &frame, 1.0, |_| false).unwrap();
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
        let row = |y: f64| (Tilted::level([100.0, y, 500.0, y + 20.0]), 1);
        let (sin, cos) = (-35.0f64).to_radians().sin_cos();
        let mark = (Tilted { origin: [100.0, 300.0], along: [cos, sin], down: [-sin, cos], size: [400.0, 30.0] }, 1);
        let texts = [row(100.0), row(160.0), mark];
        let on = mark.0.point([240.0, 15.0]);
        assert_eq!(meant(&texts, 2.0, on), Some(1), "{on:?} is on both");
        assert_eq!(meant(&texts, 2.0, mark.0.point([120.0, 15.0])), Some(2));
        assert_eq!(meant(&texts, 2.0, [450.0, 240.0]), None, "in the upright box around the mark, but not on it");
        // Two rows of one paragraph and a line on its own between them: the nearer middle.
        assert_eq!(meant(&[(Tilted::level([0.0, 0.0, 100.0, 40.0]), 2), (Tilted::level([0.0, 12.0, 100.0, 24.0]), 1)], 0.0, [50.0, 18.0]), Some(1));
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
