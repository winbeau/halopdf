//! Room for changed text. A page can draw each row inside a clip that only just holds it, as LibreOffice does: text that is
//! laid out again and needs more room, or another row's, would then be cut off. It keeps its place among the page's
//! operators, so what lies over and under it stays, and its tags do too: only the clips around it are left before it and
//! entered again after it. A clip that hides part of the text already is there for that, and isn't left.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

use halopdf_content::{Matrix, Op};
use halopdf_cos::{Dict, Document, Object};
use halopdf_fonts::drawn::Drawn;

use super::interp::{Carry, Shown, Ts, direction, interpret, union};
use super::{EditError, decor};

type Rect = [f64; 4];

/// What a splice puts before an operator, and whether the operator stays.
pub(super) type Edits = HashMap<usize, (Vec<Op>, bool)>;

/// How far text may reach past a clip and still count as inside it (points).
const SLACK: f64 = 0.1;

/// The most operators run again to be back in the clips that were left.
const MAX_REPLAYED: usize = 400;

/// The most corners of a clip path that is looked at; one with more holds nothing for certain.
const MAX_CORNERS: usize = 4096;

fn no_room() -> EditError {
    EditError::Invalid("this page shows this text only inside a fixed area, and after this change part of it would be hidden".into())
}

/// A clip path, in user space.
#[derive(Debug)]
struct Hole {
    /// The operator that sets it.
    op: usize,
    outlines: Vec<Vec<[f64; 2]>>,
    even_odd: bool,
}

impl Hole {
    /// The path `path` draws where the CTM is `ctm`; its curves as short lines.
    fn read(at: usize, path: &[Op], ctm: &Matrix, even_odd: bool) -> Hole {
        let mut outlines: Vec<Vec<[f64; 2]>> = Vec::new();
        let mut pen = [0.0; 2];
        let put = |p: [f64; 2]| <[f64; 2]>::from(ctm.apply(p[0], p[1]));
        let mut corners = 0usize;
        for op in path {
            let curve = match op.op.as_slice() {
                b"c" => op.nums::<6>().map(|[a, b, c, d, e, f]| [[a, b], [c, d], [e, f]]),
                b"v" => op.nums::<4>().map(|[c, d, e, f]| [pen, [c, d], [e, f]]),
                b"y" => op.nums::<4>().map(|[a, b, e, f]| [[a, b], [e, f], [e, f]]),
                b"re" => {
                    if let Some([x, y, w, h]) = op.nums::<4>() {
                        outlines.push([[x, y], [x + w, y], [x + w, y + h], [x, y + h]].map(put).to_vec());
                        pen = [x, y];
                    }
                    None
                }
                b"m" => {
                    if let Some(p) = op.nums::<2>() {
                        outlines.push(vec![put(p)]);
                        pen = p;
                    }
                    None
                }
                b"l" => {
                    if let Some((p, outline)) = op.nums::<2>().zip(outlines.last_mut()) {
                        outline.push(put(p));
                        pen = p;
                    }
                    None
                }
                _ => None,
            };
            if let Some(([a, b, c], outline)) = curve.zip(outlines.last_mut()) {
                const STEPS: u32 = 16;
                for i in 1..=STEPS {
                    let t = f64::from(i) / f64::from(STEPS);
                    let s = 1.0 - t;
                    let at = |k: usize| s * s * s * pen[k] + 3.0 * s * s * t * a[k] + 3.0 * s * t * t * b[k] + t * t * t * c[k];
                    outline.push(put([at(0), at(1)]));
                }
                pen = c;
            }
            corners += 16;
            if corners > MAX_CORNERS {
                return Hole { op: at, outlines: Vec::new(), even_odd };
            }
        }
        Hole { op: at, outlines, even_odd }
    }

    fn edges(&self) -> impl Iterator<Item = ([f64; 2], [f64; 2])> {
        self.outlines.iter().flat_map(|o| o.iter().copied().zip(o.iter().copied().cycle().skip(1)))
    }

    /// Its outlines, when each is a rectangle along the page's axes and none makes a hole in another.
    fn boxes(&self) -> Option<Vec<Rect>> {
        let own = |o: &Vec<[f64; 2]>| {
            let b = o.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]);
            let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
            let corner = |p: &[f64; 2]| (near(p[0], b[0]) || near(p[0], b[2])) && (near(p[1], b[1]) || near(p[1], b[3]));
            let along = |(p, q): (&[f64; 2], &[f64; 2])| near(p[0], q[0]) || near(p[1], q[1]);
            let closed = o.len() == 4 || (o.len() == 5 && o.first() == o.last());
            (closed && o.iter().all(corner) && o.iter().zip(o.iter().skip(1)).all(along)).then_some(b)
        };
        let all = self.outlines.iter().map(own).collect::<Option<Vec<_>>>()?;
        (all.len() == 1 || !self.even_odd).then_some(all)
    }

    /// Whether all of `r` shows through it.
    fn holds(&self, r: Rect) -> bool {
        let within = |lo: f64, hi: f64| if hi - lo > 2.0 * SLACK { (lo + SLACK, hi - SLACK) } else { ((lo + hi) / 2.0, (lo + hi) / 2.0 + 1e-6) };
        let ((x0, x1), (y0, y1)) = (within(r[0], r[2]), within(r[1], r[3]));
        let r = [x0, y0, x1, y1];
        if !r.iter().all(|v| v.is_finite()) {
            return false;
        }
        if let Some(boxes) = self.boxes() {
            // What of it no rectangle covers yet.
            let mut left = vec![r];
            for b in boxes {
                left = left.into_iter().flat_map(|part| outside(part, b)).collect();
            }
            return left.is_empty();
        }
        !self.edges().any(|(p, q)| crosses(p, q, r)) && self.shows([0.5 * (x0 + x1), 0.5 * (y0 + y1)])
    }

    /// Whether the point `p` is inside the path.
    fn shows(&self, p: [f64; 2]) -> bool {
        let turns: i64 = self
            .edges()
            .filter(|(a, b)| (a[1] <= p[1]) != (b[1] <= p[1]) && a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) > p[0])
            .map(|(a, b)| if b[1] > a[1] { 1 } else { -1 })
            .sum();
        if self.even_odd { turns % 2 != 0 } else { turns != 0 }
    }
}

/// The parts of `r` outside `b`.
fn outside(r: Rect, b: Rect) -> Vec<Rect> {
    let inner = [r[0].max(b[0]), r[1].max(b[1]), r[2].min(b[2]), r[3].min(b[3])];
    if inner[0] >= inner[2] || inner[1] >= inner[3] {
        return vec![r];
    }
    let around =
        [[r[0], r[1], inner[0], r[3]], [inner[2], r[1], r[2], r[3]], [inner[0], r[1], inner[2], inner[1]], [inner[0], inner[3], inner[2], r[3]]];
    around.into_iter().filter(|p| p[2] - p[0] > 1e-9 && p[3] - p[1] > 1e-9).collect()
}

/// Whether the line from `p` to `q` goes through the inside of `r`.
fn crosses(p: [f64; 2], q: [f64; 2], r: Rect) -> bool {
    let (mut from, mut to) = (0.0_f64, 1.0_f64);
    for axis in 0..2 {
        let by = q[axis] - p[axis];
        let (low, high) = (r[axis] - p[axis], r[axis + 2] - p[axis]);
        if by == 0.0 {
            if low >= 0.0 || high <= 0.0 {
                return false;
            }
            continue;
        }
        let (a, b) = (low / by, high / by);
        (from, to) = (from.max(a.min(b)), to.min(a.max(b)));
    }
    from < to
}

/// What an operator sets, so that only the last one that sets a thing is run again.
#[derive(Clone, Debug, PartialEq)]
enum Sets {
    /// `cm` and clips: each adds to those before.
    Matrix,
    Clip,
    /// A colour space or a colour with its space, and a colour in the space in force; of strokes or not.
    Space(bool),
    Colour(bool),
    /// An ExtGState, by name: each time it sets the same things to the same values.
    Named(Vec<u8>),
    /// The operator's own parameter.
    Own(Vec<u8>),
}

/// What was set since a `q` that is still open, or since the page began.
#[derive(Clone, Debug)]
struct Level {
    state: Vec<(Sets, Op)>,
    holes: Vec<Rc<Hole>>,
    /// More was set than is run again.
    full: bool,
    /// Letters were made a clip.
    letters: bool,
    /// Its `q` is inside a text object.
    in_text: bool,
    /// The CTM and the text rendering mode before it.
    outer: (Matrix, i64),
}

impl Level {
    fn new(in_text: bool, outer: (Matrix, i64)) -> Level {
        Level { state: Vec::new(), holes: Vec::new(), full: false, letters: false, in_text, outer }
    }

    fn set(&mut self, sets: Sets, op: Op) {
        match &sets {
            Sets::Matrix | Sets::Clip => {}
            Sets::Space(stroke) => self.state.retain(|(was, _)| *was != sets && *was != Sets::Colour(*stroke)),
            _ => self.state.retain(|(was, _)| *was != sets),
        }
        if self.full || self.state.len() >= MAX_REPLAYED {
            self.full = true;
            self.state.clear();
            return;
        }
        self.state.push((sets, op));
    }
}

/// The clips and the state in force between two of a page's operators, by the `q`s still open.
#[derive(Clone, Debug)]
struct Place {
    levels: Vec<Level>,
    ctm: Matrix,
    mode: i64,
    in_text: bool,
    /// Where the path being made starts, and the operator that makes a clip of it.
    path: Option<usize>,
    clip: Option<usize>,
}

impl Place {
    fn start() -> Place {
        let levels = vec![Level::new(false, (Matrix::IDENTITY, 0))];
        Place { levels, ctm: Matrix::IDENTITY, mode: 0, in_text: false, path: None, clip: None }
    }

    fn holes(&self) -> impl Iterator<Item = &Rc<Hole>> {
        self.levels.iter().flat_map(|level| &level.holes)
    }

    fn set(&mut self, sets: Sets, op: &Op) {
        if let Some(level) = self.levels.last_mut() {
            level.set(sets, op.clone());
        }
    }

    /// Goes past operator `i`.
    fn pass(&mut self, ops: &[Op], i: usize) {
        let Some(op) = ops.get(i) else { return };
        match op.op.as_slice() {
            b"m" | b"l" | b"c" | b"v" | b"y" | b"re" | b"h" => {
                self.path.get_or_insert(i);
            }
            b"W" | b"W*" => self.clip = self.path.and(Some(i)),
            b"n" | b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" => self.painted(ops),
            b"q" => {
                self.levels.push(Level::new(self.in_text, (self.ctm, self.mode)));
            }
            b"Q" if self.levels.len() > 1 => {
                if let Some(level) = self.levels.pop() {
                    (self.ctm, self.mode) = level.outer;
                }
            }
            b"BT" => self.in_text = true,
            b"ET" => self.in_text = false,
            _ => self.state(op),
        }
    }

    /// A path ends, and with it a clip begins if one was asked for.
    fn painted(&mut self, ops: &[Op]) {
        if let (Some(from), Some(at)) = (self.path, self.clip) {
            let path = ops.get(from..at).unwrap_or_default();
            let hole = Rc::new(Hole::read(at, path, &self.ctm, ops.get(at).is_some_and(|op| op.is("W*"))));
            for op in path.iter().chain(ops.get(at)).chain([&Op::new("n", Vec::new())]) {
                self.set(Sets::Clip, op);
            }
            if let Some(level) = self.levels.last_mut() {
                level.holes.push(hole);
            }
        }
        (self.path, self.clip) = (None, None);
    }

    fn state(&mut self, op: &Op) {
        let own = |name: &str| Sets::Own(name.into());
        match op.op.as_slice() {
            b"cm" => {
                if let Some(m) = op.nums::<6>() {
                    self.ctm = Matrix(m).then(&self.ctm);
                }
                self.set(Sets::Matrix, op);
            }
            b"g" | b"rg" | b"k" | b"cs" => self.set(Sets::Space(false), op),
            b"G" | b"RG" | b"K" | b"CS" => self.set(Sets::Space(true), op),
            b"sc" | b"scn" => self.set(Sets::Colour(false), op),
            b"SC" | b"SCN" => self.set(Sets::Colour(true), op),
            b"gs" => self.set(Sets::Named(op.last_name().unwrap_or_default().to_vec()), op),
            b"w" | b"J" | b"j" | b"M" | b"d" | b"ri" | b"i" | b"Tf" | b"Tc" | b"Tw" | b"Tz" | b"TL" | b"Ts" => {
                self.set(Sets::Own(op.op.clone()), op);
            }
            b"Tr" => {
                self.mode = op.operands.last().and_then(Object::as_int).unwrap_or(0);
                self.set(own("Tr"), op);
            }
            b"TD" => {
                if let Some([_, y]) = op.nums::<2>() {
                    self.set(own("TL"), &Op::new("TL", vec![Object::Real(-y)]));
                }
            }
            b"Tj" | b"TJ" | b"'" | b"\"" => {
                if op.is("\"") {
                    for (name, value) in ["Tw", "Tc"].into_iter().zip(&op.operands) {
                        self.set(own(name), &Op::new(name, vec![value.clone()]));
                    }
                }
                if self.mode >= 4
                    && let Some(level) = self.levels.last_mut()
                {
                    level.letters = true;
                }
            }
            _ => {}
        }
    }
}

/// Goes along `ops` to operator `last`, and shows `see` what is in force before each.
fn walk(ops: &[Op], last: usize, mut see: impl FnMut(usize, &Place)) {
    let mut place = Place::start();
    for i in 0..=last {
        see(i, &place);
        place.pass(ops, i);
    }
}

/// What is put before and after what is drawn outside of clips.
pub(super) struct Way {
    pub(super) before: Vec<Op>,
    pub(super) after: Vec<Op>,
}

impl Way {
    /// Out of all but the first `kept` of the levels open at `from`, in the state set there, and back into those open at
    /// `to`.
    fn past(from: &Place, to: &Place, kept: usize) -> Option<Way> {
        let (left, again) = (from.levels.get(kept..)?, to.levels.get(kept..)?);
        let closed = |level: &Level| level.full || level.letters || level.in_text;
        let count = left.iter().chain(again).map(|level| level.state.len()).sum::<usize>();
        if kept == 0 || from.levels.len() != to.levels.len() || left.iter().chain(again).any(closed) || count > MAX_REPLAYED {
            return None;
        }
        let bare = |name: &str| Op::new(name, Vec::new());
        let mut before = vec![bare("Q"); left.len()];
        before.push(bare("q"));
        before.extend(left.iter().flat_map(|level| &level.state).filter(|(sets, _)| *sets != Sets::Clip).map(|(_, op)| op.clone()));
        let mut after = vec![bare("Q")];
        for level in again {
            after.push(bare("q"));
            after.extend(level.state.iter().map(|(_, op)| op.clone()));
        }
        Some(Way { before, after })
    }
}

/// Text as it is drawn: the box of its letters, and the clips around it.
struct Drawing {
    rect: Rect,
    holes: Vec<Rc<Hole>>,
}

/// The letters fonts draw, read as they are asked for.
struct Glyphs<'a> {
    doc: &'a Document,
    fonts: Dict,
    drawn: HashMap<Vec<u8>, Option<Drawn>>,
    boxes: HashMap<(Vec<u8>, u32), Option<Rect>>,
}

impl<'a> Glyphs<'a> {
    fn new(doc: &'a Document, resources: &Dict) -> Glyphs<'a> {
        let fonts = resources.get(b"Font").and_then(|f| doc.dict(f)).unwrap_or_default();
        Glyphs { doc, fonts, drawn: HashMap::new(), boxes: HashMap::new() }
    }

    /// The box of what `code` of the font `name` draws, in ems: `None` when it draws nothing, and an error when that
    /// isn't known.
    fn of(&mut self, name: &[u8], metrics: &halopdf_fonts::pdf::Metrics, code: u32) -> Result<Option<Rect>, ()> {
        let (doc, fonts) = (self.doc, &self.fonts);
        let drawn = self.drawn.entry(name.to_vec()).or_insert_with(|| Drawn::read(doc, &fonts.get(name).and_then(|f| doc.dict(f))?, metrics));
        let drawn = drawn.as_ref().ok_or(())?;
        let own = self.boxes.entry((name.to_vec(), code)).or_insert_with(|| {
            let glyph = drawn.outline(code, metrics.width(code))?;
            Some(if glyph.contours.is_empty() { [f64::MAX, f64::MAX, f64::MIN, f64::MIN] } else { glyph.bbox })
        });
        own.ok_or(()).map(|b| (b[0] <= b[2]).then_some(b))
    }

    /// The box around the ink of `s`, which `op` shows: `None` when it draws none.
    fn ink(&mut self, s: &Shown, op: &Op) -> Option<Rect> {
        match self.outlined(s, op) {
            Ok(ink) => ink,
            // The font's height is that of its tallest letters and marks, which are seldom there.
            Err(()) => {
                let r = loose(s)?;
                let (dx, dy) = direction(&s.tm.then(&s.state.ctm));
                let (by_x, by_y) = if dx.abs() > dy.abs() { (0.0, 0.1 * (r[3] - r[1])) } else { (0.1 * (r[2] - r[0]), 0.0) };
                Some([r[0] + by_x, r[1] + by_y, r[2] - by_x, r[3] - by_y])
            }
        }
    }

    fn outlined(&mut self, s: &Shown, op: &Op) -> Result<Option<Rect>, ()> {
        let ts = &s.state;
        let (name, metrics) = ts.font.as_ref().ok_or(())?;
        let operand = op.operands.last().filter(|_| ts.vertical.is_none()).ok_or(())?;
        let trm = s.tm.then(&ts.ctm);
        let (mut pen, mut out) = (0.0, None);
        for piece in operand.as_array().map_or(std::slice::from_ref(operand), Vec::as_slice) {
            let Object::String(string) = piece else {
                pen -= piece.as_f64().unwrap_or(0.0) / 1000.0 * ts.size * ts.scale;
                continue;
            };
            for (code, len) in metrics.codes(&string.bytes) {
                if let Some(b) = self.of(name, metrics, code)? {
                    let across = ts.size * ts.scale;
                    let own = trm.bbox([pen + b[0] * across, ts.rise + b[1] * ts.size, pen + b[2] * across, ts.rise + b[3] * ts.size]);
                    out = Some(out.map_or(own, |all| union(all, own)));
                }
                let spacing = ts.char_spacing + if metrics.is_space(code, len) { ts.word_spacing } else { 0.0 };
                pen += (metrics.width(code) * ts.size + spacing) * ts.scale;
            }
        }
        Ok(out)
    }
}

/// The box around the words of `s`, as high as its font.
fn loose(s: &Shown) -> Option<Rect> {
    s.ink.iter().copied().reduce(union)
}

/// What a stretch of operators draws of text and the lines along it.
struct Stretch {
    ops: Vec<Op>,
    shown: Vec<Shown>,
    lines: Vec<Rect>,
}

impl Stretch {
    /// `ops` as they are run from the state `ts`.
    fn read(doc: &Document, ops: Vec<Op>, resources: &Dict, ts: Ts) -> Result<Stretch, EditError> {
        let ctm = ts.ctm;
        let lines = decor::drawn(&ops).iter().flat_map(|mark| mark.boxes()).map(|r| ctm.bbox(r)).collect();
        let mut carry = Carry { ts, ..Carry::new() };
        let shown = interpret(doc, &ops, resources, &mut HashMap::new(), &mut carry, None, None)?;
        Ok(Stretch { ops, shown, lines })
    }

    /// The boxes of its text and lines, by the height of the fonts or by the letters there are.
    fn boxes(&self, glyphs: Option<&mut Glyphs<'_>>) -> Vec<Rect> {
        let text: Vec<Rect> = match glyphs {
            None => self.shown.iter().filter_map(loose).collect(),
            Some(glyphs) => self.shown.iter().filter_map(|s| glyphs.ink(s, self.ops.get(s.op)?)).collect(),
        };
        text.into_iter().chain(self.lines.iter().copied()).collect()
    }
}

/// How many levels the text can stay in, at most `most`, and whether that is where it is. `None`: in none.
fn levels_that_hold(place: &Place, new: &[Rect], old: &[Drawing]) -> Option<usize> {
    // Text a clip cut off already is no worse off where it was.
    let before = |hole: &Hole, r: &Rect| {
        let own = |d: &&Drawing| d.holes.iter().any(|h| h.op == hole.op) && !hole.holds(d.rect);
        old.iter().filter(own).any(|d| halopdf_content::contains(d.rect, *r, 0.5))
    };
    let holds = |level: &Level| level.holes.iter().all(|hole| new.iter().all(|r| hole.holds(*r) || before(hole, r)));
    let held = place.levels.iter().take_while(|level| holds(level)).count();
    (held > 0).then_some(held)
}

/// The boxes of a paragraph's rows, from those of the pieces of text in it.
fn rows(pieces: Vec<Drawing>) -> Vec<Drawing> {
    let mut out: Vec<Drawing> = Vec::new();
    for piece in pieces {
        let height = |r: &Rect| r[3] - r[1];
        let beside = |last: &Drawing| {
            let common = last.rect[3].min(piece.rect[3]) - last.rect[1].max(piece.rect[1]);
            let same = last.holes.len() == piece.holes.len() && last.holes.iter().zip(&piece.holes).all(|(a, b)| a.op == b.op);
            same && common > 0.5 * height(&last.rect).min(height(&piece.rect))
        };
        match out.last_mut().filter(|last| beside(last)) {
            Some(last) => last.rect = union(last.rect, piece.rect),
            None => out.push(piece),
        }
    }
    out
}

/// How the text of `new`, drawn between `from` and `to`, shows whole: `None` where it is, or else a way out of the clips
/// that would hide some of it. `old` is the text there was, and which clips each piece of it was in.
fn way(
    from: &Place,
    to: &Place,
    new: &Stretch,
    glyphs: &mut Glyphs<'_>,
    old: impl FnOnce(&mut Glyphs<'_>) -> Result<Vec<Drawing>, EditError>,
) -> Result<Option<Way>, EditError> {
    let all = from.levels.len();
    if levels_that_hold(from, &new.boxes(None), &[]) == Some(all) {
        return Ok(None);
    }
    let new = new.boxes(Some(glyphs));
    if levels_that_hold(from, &new, &[]) == Some(all) {
        return Ok(None);
    }
    let old = rows(old(glyphs)?);
    let kept = levels_that_hold(from, &new, &old).ok_or_else(no_room)?;
    if kept == all {
        return Ok(None);
    }
    let stays: HashSet<usize> = from.levels.iter().take(kept).flat_map(|level| &level.holes).map(|hole| hole.op).collect();
    // A clip that cuts the text isn't there by accident.
    if old.iter().any(|d| d.holes.iter().any(|hole| !stays.contains(&hole.op) && !hole.holds(d.rect))) {
        return Err(no_room());
    }
    Way::past(from, to, kept).map(Some).ok_or_else(no_room)
}

/// The visible text among `shown` that `own` says is meant, each piece in the clips around it.
fn drawings(ops: &[Op], shown: &[Shown], own: impl Fn(usize) -> bool, glyphs: &mut Glyphs<'_>) -> Vec<Drawing> {
    let meant: BTreeMap<usize, &Shown> = shown.iter().filter(|s| own(s.op) && s.state.render_mode != 3).map(|s| (s.op, s)).collect();
    let Some(last) = meant.keys().next_back().copied() else { return Vec::new() };
    let mut out = Vec::new();
    walk(ops, last, |i, place| {
        let ink = meant.get(&i).and_then(|s| glyphs.ink(s, ops.get(i)?));
        out.extend(ink.map(|rect| Drawing { rect, holes: place.holes().cloned().collect() }));
    });
    out
}

/// The way for a paragraph laid out again: `drawn`, with the fonts `fonts`, goes before operator `at` of the page's `ops`,
/// in place of the text the operators `old` show.
pub(super) fn for_paragraph(
    doc: &Document,
    (ops, resources): (&[Op], &Dict),
    (at, ctm): (usize, [f64; 6]),
    old: &HashSet<usize>,
    (drawn, fonts): (&[Op], &Dict),
) -> Result<Option<Way>, EditError> {
    let mut place = None;
    walk(ops, at, |i, here| {
        if i == at && here.holes().next().is_some() {
            place = Some(here.clone());
        }
    });
    let Some(place) = place.filter(|_| !drawn.is_empty()) else { return Ok(None) };
    let mut with_fonts = resources.clone();
    with_fonts.set(b"Font".to_vec(), Object::Dict(fonts.clone()));
    let new = Stretch::read(doc, drawn.to_vec(), &with_fonts, Ts { ctm: Matrix(ctm), ..Carry::new().ts })?;
    way(&place, &place, &new, &mut Glyphs::new(doc, &with_fonts), |glyphs| {
        let shown = interpret(doc, ops, resources, &mut HashMap::new(), &mut Carry::new(), None, None)?;
        Ok(drawings(ops, &shown, |op| old.contains(&op), glyphs))
    })
}

/// The text objects of `ops`, `BT` to `ET`.
fn text_objects(ops: &[Op]) -> Vec<Range<usize>> {
    let (mut out, mut open) = (Vec::new(), None);
    for (i, op) in ops.iter().enumerate() {
        match op.op.as_slice() {
            b"BT" => open = Some(i),
            b"ET" => out.extend(open.take().map(|from| from..i + 1)),
            _ => {}
        }
    }
    out
}

/// Lets the text `edits` changes where it stands show whole: a text object that needs more room than the clips around it
/// give is drawn outside of them, all of it. `marks` are lines along the text that `edits` moves. `resources` are the
/// page's with the fonts the change adds; `shown` is the page's text as it was.
pub(super) fn for_edits(
    doc: &Document,
    (ops, resources): (&[Op], &Dict),
    shown: &[Shown],
    marks: Vec<Range<usize>>,
    edits: &mut Edits,
) -> Result<(), EditError> {
    let mut parts = marks;
    let objects = text_objects(ops);
    let touched: BTreeSet<usize> = edits.keys().map(|op| objects.partition_point(|o| o.end <= *op)).collect();
    parts.extend(touched.into_iter().filter_map(|i| objects.get(i)).filter(|o| edits.keys().any(|op| o.contains(op))).cloned());
    let wanted: BTreeSet<usize> = parts.iter().flat_map(|part| [part.start, part.end]).collect();
    let mut places: HashMap<usize, Place> = HashMap::new();
    walk(ops, wanted.last().copied().unwrap_or(0), |i, place| {
        if wanted.contains(&i) && place.holes().next().is_some() {
            places.insert(i, place.clone());
        }
    });
    let mut glyphs = Glyphs::new(doc, resources);
    for part in parts {
        let Some(from) = places.get(&part.start) else { continue };
        let to = places.get(&part.end).ok_or_else(no_room)?;
        let mut new = Vec::new();
        for i in part.clone() {
            let (put, stays) = edits.get(&i).map_or((&[][..], true), |(put, stays)| (put.as_slice(), *stays));
            new.extend(put.iter().chain(ops.get(i).filter(|_| stays)).cloned());
        }
        let ts = shown.iter().find(|s| s.bt_op == part.start).map(|s| s.bt_state.clone());
        let new = Stretch::read(doc, new, resources, ts.unwrap_or(Ts { ctm: from.ctm, ..Carry::new().ts }))?;
        let Some(way) = way(from, to, &new, &mut glyphs, |glyphs| Ok(drawings(ops, shown, |op| part.contains(&op), glyphs)))? else { continue };
        edits.entry(part.start).or_insert((Vec::new(), true)).0.splice(0..0, way.before);
        let last = part.end.saturating_sub(1);
        let (put, stays) = edits.entry(last).or_insert((Vec::new(), true));
        if std::mem::replace(stays, false) {
            put.extend(ops.get(last).cloned());
        }
        put.extend(way.after);
    }
    Ok(())
}
