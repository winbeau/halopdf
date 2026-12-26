//! Find the typeface, size and blur a line of scanned text was printed and scanned in, by drawing
//! it in each candidate face and comparing the ink.

use std::borrow::Cow;
use std::sync::Arc;

use halopdf_fonts::GlyphOutline;

use super::faces::{Dress, Em, Face, Lens, Weight, candidates, curve, others, stamp, thickened};
use super::pixels::{Blur, Field};

/// A word on the page: its characters and where its ink starts and ends across (pixels).
#[derive(Clone, Debug)]
pub(super) struct Word {
    pub chars: Vec<char>,
    pub left: f64,
    pub right: f64,
    /// The text has no space before it, though it isn't the row's first word.
    pub joined: bool,
}

/// A line's ink and words.
#[derive(Clone, Debug)]
pub(super) struct Line<'a> {
    pub ink: &'a Field,
    pub words: &'a [Word],
    /// Where the line's ink starts and ends down the page (pixels).
    pub top: f64,
    pub bottom: f64,
}

/// How a line was set.
#[derive(Clone, Debug)]
pub(super) struct Fit {
    pub face: Arc<Face>,
    pub em: Em,
    pub sigma: Blur,
    /// How much thicker than the face the print is.
    pub weight: Weight,
    /// How alike the line and the same line drawn in this face are: 1 is the same.
    pub score: f64,
    /// Each word's characters' origins (pixels).
    pub pens: Vec<Vec<[f64; 2]>>,
    /// The words that aren't this face's text as read: misread, or set some other way.
    pub odd: Vec<usize>,
    /// How the line is set as a whole.
    setting: Setting,
}

/// The score from which the face is taken for the one the line is set in.
pub(super) const GOOD: f64 = 0.93;
/// The score from which a line is taken to be in a face another line of the page is in, without a look at any other.
const SURE: f64 = 0.99;
/// The score below which the line may well be in a face outside the usual ones.
pub(super) const CLOSE: f64 = 0.98;
/// Text is compared at about this many pixels from the top of a capital to its baseline.
const COMPARE_HEIGHT: f64 = 24.0;
/// The highest a line's letters are compared at (pixels).
const LARGEST: f64 = 200.0;
/// The characters a first comparison looks at.
const FIRST_CHARS: usize = 28;
/// How many faces are fitted at all, and how many closely.
const ENTRANTS: usize = 24;
const FINALISTS: usize = 5;

/// A word as a face draws it, in em units from its first origin.
#[derive(Clone)]
struct Shape {
    glyphs: Vec<Arc<GlyphOutline>>,
    pens: Vec<f64>,
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
}

impl Shape {
    /// The same word in thicker or thinner strokes. Its extent stays the face's own, by which it is
    /// placed.
    fn thickened(&self, weight: Weight) -> Shape {
        let glyphs = self.glyphs.iter().map(|g| Arc::new(thickened(g, weight))).collect();
        Shape { glyphs, pens: self.pens.clone(), ..*self }
    }

    /// Where each letter's origin is from the first one's (pixels).
    fn set(&self, s: Setting) -> impl Iterator<Item = f64> {
        self.pens.iter().enumerate().map(move |(k, pen)| (pen + k as f64 * s.track) * s.em.across)
    }

    /// How many letters a word's tracking comes between.
    fn gaps(&self) -> f64 {
        self.pens.len().saturating_sub(1) as f64
    }

    fn of(face: &Face, chars: &[char]) -> Option<Shape> {
        let mut out = Shape { glyphs: Vec::new(), pens: Vec::new(), left: f64::MAX, right: f64::MIN, top: f64::MIN, bottom: f64::MAX };
        let mut pen = 0.0;
        for c in chars {
            let glyph = face.glyph(*c)?;
            if !glyph.contours.is_empty() {
                out.left = out.left.min(pen + glyph.bbox[0]);
                out.bottom = out.bottom.min(glyph.bbox[1]);
                out.right = out.right.max(pen + glyph.bbox[2]);
                out.top = out.top.max(glyph.bbox[3]);
            }
            out.pens.push(pen);
            pen += glyph.width;
            out.glyphs.push(glyph);
        }
        (out.right > out.left && out.top > out.bottom).then_some(out)
    }
}

/// One word's ink, cut out.
#[derive(Clone)]
struct Sample {
    ink: Field,
    /// Where the cut is on the line's grid.
    x: f64,
    y: f64,
    centre: f64,
    width: f64,
    word: usize,
}

/// How the whole line is drawn: moved by (`dx`, `dy`) from the first guess.
#[derive(Clone, Copy, Debug)]
struct Setting {
    dx: f64,
    base: f64,
    em: Em,
    sigma: Blur,
    /// How much further apart than the face says the letters are (ems).
    track: f64,
}

impl Setting {
    /// Whether the letters are the same but for their blur.
    fn same_place(&self, other: &Setting) -> bool {
        let of = |s: &Setting| [s.dx, s.base, s.em.across, s.em.down, s.track];
        of(self) == of(other)
    }
}

/// The products needed for a correlation: model with ink, ink with itself, model with itself.
#[derive(Clone, Copy, Default)]
struct Match {
    both: f64,
    ink: f64,
    drawn: f64,
}

impl Match {
    fn of(ink: &Field, drawn: &Field) -> Match {
        ink.v.iter().zip(&drawn.v).fold(Match::default(), |m, (a, f)| {
            let (a, f) = (f64::from(*a), f64::from(*f));
            Match { both: m.both + a * f, ink: m.ink + a * a, drawn: m.drawn + f * f }
        })
    }

    fn and(self, other: Match) -> Match {
        Match { both: self.both + other.both, ink: self.ink + other.ink, drawn: self.drawn + other.drawn }
    }

    fn score(self) -> f64 {
        let size = (self.ink * self.drawn).sqrt();
        if size > 1e-9 { self.both / size } else { 0.0 }
    }
}

/// Add `piece`, whose place is given on a grid the field's corner is at (`x`, `y`) of.
fn put(field: &mut Field, piece: &super::faces::Stamp, x: i64, y: i64) {
    for (row, line) in piece.ink.v.chunks(piece.ink.w.max(1)).enumerate() {
        for (column, v) in line.iter().enumerate().filter(|(_, v)| **v != 0.0) {
            field.add(piece.x - x + column as i64, piece.y - y + row as i64, *v);
        }
    }
}

fn draw(shape: &Shape, s: Setting, at: [f64; 2], size: (usize, usize)) -> Field {
    sharp(shape, s, at, size).blurred(s.sigma)
}

/// [`draw`] before it is blurred.
fn sharp(shape: &Shape, s: Setting, at: [f64; 2], (w, h): (usize, usize)) -> Field {
    let mut field = Field::new(w, h);
    for (glyph, pen) in shape.glyphs.iter().zip(shape.set(s)) {
        put(&mut field, &stamp(glyph, s.em, [at[0] + pen, at[1]], [0.0; 2]), 0, 0);
    }
    field
}

/// Where a word's first origin is, so that its ink is centred where the scan's is.
fn origin(sample: &Sample, shape: &Shape, s: Setting) -> [f64; 2] {
    [sample.centre - 0.5 * (shape.left + shape.right + shape.gaps() * s.track) * s.em.across + s.dx, s.base - sample.y]
}

fn compare(samples: &[Sample], shapes: &[Shape], s: Setting) -> f64 {
    blurred(samples, &drawn(samples, shapes, s), s.sigma)
}

/// The words of `samples` as `s` sets them, before they are blurred.
fn drawn(samples: &[Sample], shapes: &[Shape], s: Setting) -> Vec<Option<Field>> {
    let word = |sample: &Sample| {
        let shape = shapes.get(sample.word)?;
        Some(sharp(shape, s, origin(sample, shape, s), (sample.ink.w, sample.ink.h)))
    };
    samples.iter().map(word).collect()
}

/// How alike `samples` and `drawn` are once these are blurred.
fn blurred(samples: &[Sample], drawn: &[Option<Field>], sigma: Blur) -> f64 {
    samples
        .iter()
        .zip(drawn)
        .filter_map(|(sample, drawn)| Some(Match::of(&sample.ink, &drawn.as_ref()?.clone().blurred(sigma))))
        .fold(Match::default(), Match::and)
        .score()
}

/// A line's words and how a face draws them, for threads to share.
#[derive(Clone)]
struct Pair {
    samples: Arc<Vec<Sample>>,
    shapes: Arc<Vec<Shape>>,
    /// Ink that was told from what crosses it isn't known well enough to say that it is much softer one way than the other.
    crossed: bool,
}

/// How much softer such ink may be one way than the other (pixels).
const MOST_UNEVEN: f64 = 0.3;

/// The words of a [`Setting`] before they are blurred.
type Sharp = Arc<Vec<Option<Field>>>;

impl Pair {
    fn new(samples: &[Sample], shapes: Vec<Shape>, crossed: bool) -> Pair {
        Pair { samples: Arc::new(samples.to_vec()), shapes: Arc::new(shapes), crossed }
    }

    /// How alike the scan and what each of `tries` gives are, with the words before they are blurred. `known`: these of a setting
    /// that a try may differ from in nothing but its blur.
    fn scores(&self, tries: Vec<Setting>, known: Option<(Setting, &Sharp)>) -> Vec<Option<(f64, Sharp)>> {
        let tries: Vec<(Setting, Option<Sharp>)> =
            tries.into_iter().map(|s| (s, known.filter(|(of, _)| of.same_place(&s)).map(|(_, sharp)| sharp.clone()))).collect();
        let Pair { samples, shapes, .. } = self.clone();
        super::crew::each(tries, move |(s, sharp)| {
            let sharp = sharp.unwrap_or_else(|| Arc::new(drawn(&samples, &shapes, s)));
            (blurred(&samples, &sharp, s.sigma), sharp)
        })
    }

    fn score(&self, s: Setting) -> (f64, Sharp) {
        let sharp = Arc::new(drawn(&self.samples, &self.shapes, s));
        (blurred(&self.samples, &sharp, s.sigma), sharp)
    }
}

/// Cut each word's ink out of `line`, at 1/`shrink` of its size.
fn cut(line: &Line, shrink: usize) -> Vec<Sample> {
    let n = shrink.max(1) as f64;
    let ink = line.ink.shrunk(shrink);
    let (top, bottom) = (line.top / n, line.bottom / n);
    let pad = (0.35 * (bottom - top)).max(3.0);
    let y0 = (top - pad).floor().max(0.0) as usize;
    let y1 = ((bottom + pad).ceil().max(0.0) as usize).min(ink.h);
    let mut out = Vec::new();
    for (index, word) in line.words.iter().enumerate() {
        let (left, right) = (word.left / n, word.right / n);
        let before = index.checked_sub(1).and_then(|i| line.words.get(i)).map_or(left - pad, |w| 0.5 * (w.right / n + left));
        let after = line.words.get(index + 1).map_or(right + pad, |w| 0.5 * (w.left / n + right));
        let x0 = before.max(left - pad).floor().max(0.0) as usize;
        let x1 = (after.min(right + pad).ceil().max(0.0) as usize).min(ink.w);
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        let mut piece = Field::new(x1 - x0, y1 - y0);
        for (row, line) in piece.v.chunks_mut(x1 - x0).enumerate() {
            for (column, v) in line.iter_mut().enumerate() {
                *v = ink.at((x0 + column) as i64, (y0 + row) as i64);
            }
        }
        out.push(Sample { ink: piece, x: x0 as f64, y: y0 as f64, centre: 0.5 * (left + right) - x0 as f64, width: right - left, word: index });
    }
    out
}

/// How far up or down a line may be from where its ink says, when specks of other ink are above or below it (ems).
const ASTRAY: [f64; 6] = [0.05, -0.05, 0.1, -0.1, 0.16, -0.16];

/// The better of two guesses: the words as wide as they are because of the letters' size, or because
/// the letters are set further apart, as titles often are. `specks`: other ink that crosses the line may have left some.
fn guess(samples: &[Sample], shapes: &[Shape], (top, bottom): (f64, f64), any_width: bool, specks: bool) -> Option<(Setting, f64)> {
    let scored = |s: Setting| {
        let alone = (s, compare(samples, shapes, s));
        let moved = ASTRAY.iter().take(if specks { ASTRAY.len() } else { 0 }).map(|by| Setting { base: s.base + by * s.em.down, ..s });
        moved.map(|s| (s, compare(samples, shapes, s))).fold(alone, |best, new| if new.1 > best.1 { new } else { best })
    };
    let plain = first_guess(samples, shapes, top, bottom, any_width || specks).map(scored);
    // Specks make a line look higher than it is: then its letters are as high as they are wide, and it ends where its ink does
    // above or below.
    let taller = plain.filter(|(s, _)| specks && s.em.down > 1.02 * s.em.across).map(|(s, _)| {
        let (high, low) = (shapes.iter().map(|s| s.top).fold(f64::MIN, f64::max), shapes.iter().map(|s| s.bottom).fold(f64::MAX, f64::min));
        let em = Em { across: s.em.across, down: s.em.across };
        let bases = [0.5 * (top + bottom) + 0.5 * (high + low) * em.down, top + high * em.down, bottom + low * em.down];
        bases.map(|base| scored(Setting { em, base, ..s }))
    });
    let usual = |s: &Setting| any_width || (0.72..=1.3).contains(&(s.em.across / s.em.down));
    let plain = plain.filter(|(s, _)| usual(s));
    let apart = apart(samples, shapes, top, bottom).map(scored);
    plain.into_iter().chain(apart).chain(taller.into_iter().flatten()).max_by(|a, b| a.1.total_cmp(&b.1))
}

/// The guess for letters set apart: the size from how high the line is, and the room that leaves
/// between the letters.
fn apart(samples: &[Sample], shapes: &[Shape], top: f64, bottom: f64) -> Option<Setting> {
    let high = shapes.iter().map(|s| s.top).fold(f64::MIN, f64::max);
    let low = shapes.iter().map(|s| s.bottom).fold(f64::MAX, f64::min);
    let em = (bottom - top) / (high - low).max(1e-9);
    let (mut room, mut gaps) = (0.0, 0.0);
    for sample in samples {
        let shape = shapes.get(sample.word)?;
        room += sample.width / em - (shape.right - shape.left);
        gaps += shape.gaps();
    }
    let track = if gaps > 0.0 { room / gaps } else { 0.0 };
    let base = 0.5 * (top + bottom) + 0.5 * (high + low) * em;
    (em > 1.0 && (0.02..1.5).contains(&track)).then_some(Setting { dx: 0.0, base, em: Em { across: em, down: em }, sigma: [0.7; 2], track })
}

/// The first guess for `shapes`: the size from how wide the words are, the baseline from how high
/// the line is. `None` when the words' widths or heights aren't this face's.
fn first_guess(samples: &[Sample], shapes: &[Shape], top: f64, bottom: f64, any_width: bool) -> Option<Setting> {
    let (mut wide, mut square) = (0.0, 0.0);
    for sample in samples {
        let shape = shapes.get(sample.word)?;
        let em = shape.right - shape.left;
        wide += sample.width * em;
        square += em * em;
    }
    let across = wide / square.max(1e-9);
    let high = shapes.iter().map(|s| s.top).fold(f64::MIN, f64::max);
    let low = shapes.iter().map(|s| s.bottom).fold(f64::MAX, f64::min);
    let down = (bottom - top) / (high - low).max(1e-9);
    if !(across > 1.0 && down > 1.0 && across.is_finite() && down.is_finite()) {
        return None;
    }
    let ratio = across / down;
    if !any_width && !(0.72..=1.3).contains(&ratio) {
        return None;
    }
    // Print is rarely stretched: a difference this small is the blur, not the face.
    let down = if (0.86..=1.16).contains(&ratio) { across } else { down };
    Some(Setting { dx: 0.0, base: 0.5 * (top + bottom) + 0.5 * (high + low) * down, em: Em { across, down }, sigma: [0.7; 2], track: 0.0 })
}

/// Improve `s` close to where it is, keeping its em as wide as it is high.
fn climb_even(pair: &Pair, s: Setting) -> (Setting, f64) {
    climb_by(pair, s, [0.3, 0.3, 0.004, 0.15], 3, true)
}

/// Improve `s` a step at a time, each step half the last.
fn climb(pair: &Pair, s: Setting, steps: [f64; 4], rounds: usize) -> (Setting, f64) {
    climb_by(pair, s, steps, rounds, false)
}

/// Go through `count` ways to change what is there, each forth and then back, and take each that is better: `make` gives the
/// changed one from what there is, `score` how good several are, and `take` whether one is better and is there now. As many are
/// tried side by side as there are threads; which are taken is what one after the other would give.
fn go_through<T: Clone, S>(
    count: usize,
    mut make: impl FnMut(usize, f64) -> Option<T>,
    mut score: impl FnMut(&[T]) -> Vec<Option<S>>,
    mut take: impl FnMut(T, S) -> bool,
) {
    let ahead = super::crew::threads();
    let mut at = 0;
    while at < 2 * count {
        let tries: Vec<(usize, T)> =
            (at..2 * count).filter_map(|j| Some((j, make(j / 2, if j % 2 == 0 { 1.0 } else { -1.0 })?))).take(ahead).collect();
        let Some((last, _)) = tries.last() else { return };
        at = last + 1;
        let scores = score(&tries.iter().map(|(_, t)| t.clone()).collect::<Vec<T>>());
        for ((j, new), score) in tries.into_iter().zip(scores) {
            if score.is_some_and(|score| take(new, score)) {
                // Those after it start from there.
                at = 2 * (j / 2 + 1);
                break;
            }
        }
    }
}

/// [`climb`]; with `even`, both sides of the em change together.
fn climb_by(pair: &Pair, mut s: Setting, steps: [f64; 4], rounds: usize, even: bool) -> (Setting, f64) {
    let (mut best, mut sharp) = pair.score(s);
    let [mut shift, mut lift, mut size, mut blur] = steps;
    for _ in 0..rounds {
        for _ in 0..3 {
            let before = best;
            let tries: [&dyn Fn(Setting, f64) -> Setting; 7] = [
                &|s, d| Setting { base: s.base + d * lift, ..s },
                &|s, d| Setting { sigma: s.sigma.map(|v| (v + d * blur).max(0.0)), ..s },
                &|s, d| Setting { sigma: [(s.sigma[0] + d * blur).max(0.0), (s.sigma[1] - d * blur).max(0.0)], ..s },
                &|s, d| {
                    let across = s.em.across * (1.0 + d * size);
                    Setting { em: Em { across, down: if even { across } else { s.em.down } }, ..s }
                },
                &|s, d| Setting { em: Em { down: if even { s.em.down } else { s.em.down * (1.0 + d * size) }, ..s.em }, ..s },
                &|s, d| Setting { dx: s.dx + d * shift, ..s },
                &|s, d| Setting { track: s.track + d * size, ..s },
            ];
            // Letters aren't set apart unless they start out so: kerning would pass for it.
            let tries = if s.track == 0.0 { &tries[..6] } else { &tries[..] };
            let now = std::cell::RefCell::new((s, best, sharp.clone()));
            go_through(
                tries.len(),
                |k, direction| {
                    let next = tries.get(k)?(now.borrow().0, direction);
                    let uneven = |s: &Setting| (s.sigma[0] - s.sigma[1]).abs();
                    let more = uneven(&next) > MOST_UNEVEN.max(uneven(&now.borrow().0));
                    (!pair.crossed || !more).then_some(next)
                },
                |tries| {
                    let (s, _, sharp) = now.borrow().clone();
                    pair.scores(tries.to_vec(), Some((s, &sharp)))
                },
                |next, (score, sharp)| {
                    let better = score > now.borrow().1;
                    if better {
                        now.replace((next, score, sharp));
                    }
                    better
                },
            );
            (s, best, sharp) = now.into_inner();
            if best - before < 2e-4 {
                break;
            }
        }
        shift *= 0.5;
        lift *= 0.5;
        size *= 0.5;
        blur *= 0.5;
    }
    (s, best)
}

/// The most a face is thickened or thinned, in ems: past this it is another face.
const MAX_WEIGHT: f64 = 0.03;

/// How much thicker than `shapes` the print is, with the blur that goes with it: a heavy face and a
/// blurred one look alike at a glance, so they are measured together. `near`: how much it was found to be a moment before, for
/// which `best` is how alike they are.
fn weigh(pair: &Pair, s: Setting, best: f64, near: Option<Weight>) -> (Weight, Setting, f64) {
    const WAYS: [[f64; 2]; 3] = [[1.0, 1.0], [1.0, 0.0], [0.0, 1.0]];
    let now = std::cell::Cell::new(((near.unwrap_or_default(), s, best), if near.is_some() { 0.002 } else { 0.008 }));
    for _ in 0..if near.is_some() { 2 } else { 4 } {
        let make = |k: usize, direction: f64| {
            let (((weight, ..), step), [x, y]): ((_, f64), _) = (now.get(), *WAYS.get(k)?);
            let weight: Weight = weight;
            let next: Weight = [weight[0] + direction * x * step, weight[1] + direction * y * step];
            next.iter().all(|w| w.abs() <= MAX_WEIGHT).then_some(next)
        };
        let score = |tries: &[Weight]| {
            let ((_, s, _), _) = now.get();
            let Pair { samples, shapes, .. } = pair.clone();
            super::crew::each(tries.to_vec(), move |weight| {
                let shapes: Vec<Shape> = shapes.iter().map(|shape| shape.thickened(weight)).collect();
                let drawn = drawn(&samples, &shapes, s);
                let blurs = [0.0, -0.1, 0.1].map(|d| Setting { sigma: s.sigma.map(|v| (v + d).max(0.0)), ..s });
                blurs.into_iter().map(|s| (s, blurred(&samples, &drawn, s.sigma))).max_by(|a, b| a.1.total_cmp(&b.1))
            })
        };
        let take = |weight: Weight, found: Option<(Setting, f64)>| {
            let ((.., best), step) = now.get();
            let found = found.filter(|(_, score)| *score > best);
            if let Some((s, score)) = found {
                now.set(((weight, s, score), step));
            }
            found.is_some()
        };
        go_through(WAYS.len(), make, score, take);
        let (found, step) = now.get();
        now.set((found, 0.5 * step));
    }
    now.get().0
}

/// How good a fit is, for choosing between faces: a narrow face stretched to the line's width can
/// match as well as the real one, but print is rarely stretched.
fn standing(s: Setting, score: f64) -> f64 {
    score - 0.08 * (s.em.across / s.em.down).ln().abs()
}

fn shapes(face: &Face, words: &[Word]) -> Option<Vec<Shape>> {
    face.read(words.iter().flat_map(|w| w.chars.iter().copied()));
    words.iter().map(|w| Shape::of(face, &w.chars)).collect()
}

/// Run `work` on each of `items` on a few threads, keeping their order.
pub(super) fn spread<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> Option<R> + Sync) -> Vec<R> {
    let threads = super::crew::threads();
    if threads < 2 || items.len() < 2 {
        return items.iter().filter_map(work).collect();
    }
    // Each has one of the threads there are.
    let work = |part: &[T]| super::crew::with_threads(1, || part.iter().filter_map(&work).collect::<Vec<R>>());
    std::thread::scope(|scope| {
        let handles: Vec<_> = items.chunks(items.len().div_ceil(threads)).map(|part| scope.spawn(|| work(part))).collect();
        handles.into_iter().filter_map(|h| h.join().ok()).flatten().collect()
    })
}

/// How letters are made to look otherwise: first tried so, then by so much more or less, and at most so.
const DRESSES: [(Dress, Dress, Dress); 2] = [
    (Dress { leans: 0.21, ..PLAIN }, Dress { leans: 0.05, ..PLAIN }, Dress { leans: 0.45, ..PLAIN }),
    (Dress { hollow: 0.02, ..PLAIN }, Dress { hollow: 0.008, ..PLAIN }, Dress { hollow: 0.08, ..PLAIN }),
];
const PLAIN: Dress = Dress { leans: 0.0, hollow: 0.0, stacked: false };

/// The faces a line's is looked for among.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Among {
    /// Those there are.
    All,
    /// The usual ones, for a line whose ink isn't told from what crosses it yet.
    Usual,
    /// Those there are, and these with their letters made to look otherwise, as those of a mark across a page often are.
    Dressed,
    /// Those there are, with their letters standing one under the other.
    Stacked,
    /// The one it is thought to be, however close that is.
    This,
}

/// The face, size and blur of `line`; the closest one when none is the line's own (see
/// [`Fit::score`]). `like` is tried first, and taken when it is good: that of another line of the text.
/// `faces` are looked at before all the others, and one is taken when the line is surely set in it: those of the page.
pub(super) fn fit(line: &Line, like: Option<&Arc<Face>>, (faces, among): (&[Arc<Face>], Among)) -> Option<Fit> {
    let text: String = line.words.iter().flat_map(|w| w.chars.iter()).collect();
    if text.is_empty() || line.bottom - line.top < 3.0 {
        return None;
    }
    let shrink = ((line.bottom - line.top) / COMPARE_HEIGHT).floor().max(1.0) as usize;
    let n = shrink as f64;
    let mut samples = cut(line, shrink);
    // The longest words say the most about the face.
    let mut order: Vec<usize> = (0..samples.len()).collect();
    let chars = |s: &Sample| line.words.get(s.word).map_or(0, |w| w.chars.len());
    order.sort_by_key(|i| std::cmp::Reverse(samples.get(*i).map_or(0, chars)));
    let mut left = FIRST_CHARS;
    order.retain(|i| {
        let take = left > 0;
        left = left.saturating_sub(samples.get(*i).map_or(0, chars));
        take
    });
    let few: Vec<Sample> = {
        let mut kept = Vec::new();
        let mut index = 0;
        samples.retain(|_| {
            index += 1;
            order.contains(&(index - 1))
        });
        kept.append(&mut samples);
        kept
    };
    let ends = (line.top / n, line.bottom / n);
    let specks = among != Among::All;
    let steps = [0.5, 0.5, 0.02, 0.35];
    let close = |samples: &[Sample], face: &Arc<Face>, start: Setting| -> Option<(Arc<Face>, Setting, f64)> {
        let (s, score) = climb(&Pair::new(samples, shapes(face, line.words)?, specks), start, steps, 4);
        Some((face.clone(), s, score))
    };
    let known = like.and_then(|like| {
        let shapes = shapes(like, line.words)?;
        close(&few, like, guess(&few, &shapes, ends, true, specks)?.0).filter(|(_, _, score)| *score >= GOOD || among == Among::This)
    });
    let known = known.or_else(|| {
        let tried = spread(if among == Among::This { &[] } else { faces }, |face| {
            let shapes = shapes(face, line.words)?;
            close(&few, face, guess(&few, &shapes, ends, true, specks)?.0).filter(|(_, s, score)| standing(*s, *score) >= SURE)
        });
        tried.into_iter().max_by(|a, b| standing(a.1, a.2).total_cmp(&standing(b.1, b.2)))
    });
    let (face, setting, _) = match known {
        Some(known) => known,
        None if among == Among::This => return None,
        None => {
            let best_first = |a: &(Arc<Face>, Setting, f64), b: &(Arc<Face>, Setting, f64)| standing(b.1, b.2).total_cmp(&standing(a.1, a.2));
            // By all the words, or by those that are as wide as the face has them when some aren't.
            let words = |face: &Face, all: bool| {
                let shapes = shapes(face, line.words)?;
                let samples = if all { Cow::Borrowed(&few[..]) } else { Cow::Owned(agreeing(&few, &shapes)?.0) };
                Some((samples, shapes))
            };
            let search = |faces: &[Arc<Face>], all: bool| {
                let mut ranked = spread(faces, |face| {
                    let (samples, shapes) = words(face, all)?;
                    let (guess, score) = guess(&samples, &shapes, ends, false, specks)?;
                    Some((face.clone(), guess, score))
                });
                ranked.sort_by(best_first);
                ranked.truncate(ENTRANTS);
                let mut ranked = spread(&ranked, |(face, guess, _)| {
                    let (samples, shapes) = words(face, all)?;
                    let (s, score) = climb(&Pair::new(&samples, shapes, specks), *guess, [0.5, 0.5, 0.02, 0.4], 1);
                    Some((face.clone(), s, score))
                });
                ranked.sort_by(best_first);
                ranked.truncate(FINALISTS);
                spread(&ranked, |(face, s, _)| close(&words(face, all)?.0, face, *s)).into_iter().min_by(best_first)
            };
            let own = |found: &(Arc<Face>, Setting, f64)| standing(found.1, found.2) >= CLOSE;
            let mut usual = candidates(&text);
            if among == Among::Stacked {
                usual = usual.iter().map(|face| face.dressed(Dress { stacked: true, ..PLAIN })).collect();
            }
            let found = search(&usual, true);
            if found.as_ref().is_some_and(own) || among == Among::Usual {
                found?
            } else {
                // Ink that looks like none of the usual ones is in too poor a state to be told from hundreds of others.
                let poor = specks && found.as_ref().is_none_or(|(_, s, score)| standing(*s, *score) < 0.8);
                let others = if among == Among::Stacked || poor { &[][..] } else { others() };
                let found = found.into_iter().chain(search(others, true)).min_by(best_first);
                // One word misread makes every face look wrong, the line's own among them.
                let without = if found.as_ref().is_some_and(own) { None } else { search(&usual, false).filter(own) };
                let found = without.or(found);
                let mut found = found;
                // Then letters that a program made to look otherwise.
                for (first, by, most) in if among == Among::Dressed { &DRESSES[..] } else { &[] } {
                    if found.as_ref().is_some_and(own) {
                        break;
                    }
                    let dressed: Vec<Arc<Face>> = usual.iter().map(|face| face.dressed(*first)).collect();
                    let mut best = search(&dressed, true);
                    // By how much, more exactly.
                    let mut share = 1.0;
                    while share > 0.1 {
                        let Some((face, s, score)) = &best else { break };
                        let (dress, by) = (face.dress(), [by.leans, by.hollow].map(|v| v * share));
                        let step = |way: f64| Dress { leans: dress.leans + way * by[0], hollow: dress.hollow + way * by[1], ..dress };
                        let within = |d: &Dress| {
                            d.leans.abs() <= most.leans && (0.0..=most.hollow).contains(&d.hollow) && (first.hollow == 0.0 || d.hollow > 0.004)
                        };
                        let tries: Vec<(Arc<Face>, Setting)> =
                            [step(-1.0), step(1.0)].into_iter().filter(within).map(|d| (face.dressed(d), *s)).collect();
                        let better = spread(&tries, |(face, s)| close(&few, face, *s)).into_iter().min_by(best_first);
                        match better.filter(|(_, _, other)| other > score) {
                            Some(better) => best = Some(better),
                            None => share *= 0.5,
                        }
                    }
                    let clearly =
                        |new: &(Arc<Face>, Setting, f64)| found.as_ref().is_none_or(|f| standing(new.1, new.2) > standing(f.1, f.2) + 0.015);
                    found = best.filter(clearly).or(found);
                }
                found?
            }
        }
    };
    let fit = settle(line, face, (setting, shrink), None, specks)?;
    Some(if fit.face.dress().hollow > 0.0 { outlined(line, fit) } else { fit })
}

/// `fit` with its outlines as thick as the line's are: that hardly shows on ink made as small as faces are looked for on.
fn outlined(line: &Line, fit: Fit) -> Fit {
    let n = ((line.bottom - line.top) / LARGEST).ceil().max(1.0);
    let ink = line.ink.shrunk(n as usize);
    let words: Vec<Word> = line.words.iter().map(|w| Word { left: w.left / n, right: w.right / n, ..w.clone() }).collect();
    let samples = cut(&Line { ink: &ink, words: &words, top: line.top / n, bottom: line.bottom / n }, 1);
    let s = fit.setting;
    let em = Em { across: s.em.across / n, down: s.em.down / n };
    let s =
        Setting { dx: s.dx / n, base: s.base / n, em, sigma: s.sigma.map(|v| (v * v / n / n + if n > 1.0 { 1.0 / 12.0 } else { 0.0 }).sqrt()), ..s };
    let drawn = |hollow: f64| {
        let face = fit.face.dressed(Dress { hollow, ..fit.face.dress() });
        let shapes: Vec<Shape> = shapes(&face, line.words)?.iter().map(|shape| shape.thickened(fit.weight)).collect();
        Some((compare(&samples, &shapes, s), hollow))
    };
    let start = fit.face.dress().hollow;
    let Some(mut best) = drawn(start) else { return fit };
    for by in [0.5, 0.25, 0.12, 0.06] {
        for _ in 0..4 {
            let tries: Vec<f64> = [1.0 / (1.0 + by), 1.0 + by].map(|by| best.1 * by).into_iter().filter(|hollow| *hollow > 0.002).collect();
            match spread(&tries, |hollow| drawn(*hollow)).into_iter().max_by(|a, b| a.0.total_cmp(&b.0)).filter(|better| better.0 > best.0) {
                Some(better) => best = better,
                None => break,
            }
        }
    }
    if best.1 == start {
        return fit;
    }
    let face = fit.face.dressed(Dress { hollow: best.1, ..fit.face.dress() });
    again(line, &Fit { face, ..fit.clone() }).filter(|better| better.score > fit.score).unwrap_or(fit)
}

/// [`fit`] again after the line's ink was told better from what crosses it: `was` is what it gave before.
pub(super) fn again(line: &Line, was: &Fit) -> Option<Fit> {
    settle(line, was.face.clone(), (was.setting, 1), Some(was.weight), true)
}

/// How much `line` still falls, down to across, by how far up or down each of its letters is from where `fit` has it. `None` when
/// it has too few to tell.
pub(super) fn falls(line: &Line, fit: &Fit) -> Option<f64> {
    let letters: Vec<(char, [f64; 2])> = line
        .words
        .iter()
        .zip(&fit.pens)
        .enumerate()
        .filter(|(i, _)| !fit.odd.contains(i))
        .flat_map(|(_, (word, pens))| word.chars.iter().copied().zip(pens.iter().copied()))
        .collect();
    let off = spread(&letters, |(c, pen)| {
        let glyph = thickened(fit.face.glyph(*c)?.as_ref(), fit.weight);
        let alike = |down: f64| {
            let stamp = stamp(&glyph, fit.em, [pen[0], pen[1] + down], fit.sigma);
            let sum = stamp.ink.v.iter().enumerate().fold([0.0f64; 3], |sum, (i, v)| {
                let ink = line.ink.at(stamp.x + (i % stamp.ink.w) as i64, stamp.y + (i / stamp.ink.w) as i64);
                let (v, ink) = (f64::from(*v), f64::from(ink));
                [sum[0] + v * ink, sum[1] + v * v, sum[2] + ink * ink]
            });
            (sum[0] / (sum[1] * sum[2]).sqrt().max(1e-9), sum[1])
        };
        const STEP: f64 = 0.6;
        let ((up, _), (here, much), (down, _)) = (alike(-STEP), alike(0.0), alike(STEP));
        let bend = up - 2.0 * here + down;
        let off = STEP * 0.5 * (up - down) / bend;
        // One that something else covers says nothing.
        (here > 0.8 && bend < -1e-4 && off.abs() < 1.5).then_some((pen[0], off, much * -bend))
    });
    if off.len() < 4 {
        return None;
    }
    let all: f64 = off.iter().map(|(.., much)| much).sum();
    let middle = off.iter().map(|(x, y, much)| [x * much / all, y * much / all]).fold([0.0; 2], |a, b| [a[0] + b[0], a[1] + b[1]]);
    let (both, own) = off.iter().fold((0.0, 0.0), |(both, own), (x, y, much)| {
        let x = x - middle[0];
        (both + much * x * (y - middle[1]), own + much * x * x)
    });
    Some(both / own.max(1e-9))
}

/// The samples whose width says the same size as most of the line's do: a word misread, a letter
/// missing or one too many, would spoil the fit of the others. All of them when no more than half
/// of the text agrees. With them, the em they say.
fn agreeing(samples: &[Sample], shapes: &[Shape]) -> Option<(Vec<Sample>, f64)> {
    let em = |s: &Sample| shapes.get(s.word).map_or(0.0, |shape| s.width / (shape.right - shape.left));
    let size = |s: &Sample| shapes.get(s.word).map_or(0, |shape| shape.glyphs.len());
    let mut all: Vec<(f64, usize)> = samples.iter().map(|s| (em(s), size(s))).collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half = all.iter().map(|(_, n)| n).sum::<usize>() / 2;
    let mut seen = 0;
    let usual = all.iter().find(|(_, n)| {
        seen += n;
        seen > half
    })?;
    let kept: Vec<Sample> = samples.iter().filter(|s| (em(s) / usual.0 - 1.0).abs() < 0.05).cloned().collect();
    (kept.iter().map(size).sum::<usize>() > half && kept.len() < samples.len()).then_some((kept, usual.0))
}

/// The fit at the line's full size, with each word and character where the scan has it. `s` is about how it is set at
/// 1/`shrink` of its size; when `near` is given just about so, and its letters are as much thicker than the face.
fn settle(line: &Line, face: Arc<Face>, (s, shrink): (Setting, usize), near: Option<Weight>, crossed: bool) -> Option<Fit> {
    // Letters as large as a hand are compared no finer than others are.
    let coarse = ((line.bottom - line.top) / LARGEST).ceil().max(1.0) as usize;
    if coarse > 1 {
        let n = coarse as f64;
        let ink = line.ink.shrunk(coarse);
        let words: Vec<Word> = line.words.iter().map(|w| Word { left: w.left / n, right: w.right / n, ..w.clone() }).collect();
        let small = Line { ink: &ink, words: &words, top: line.top / n, bottom: line.bottom / n };
        // The guess is of the line at 1/`shrink` of its size.
        let shrink_small = (shrink / coarse).max(1);
        let by = shrink as f64 / (coarse * shrink_small) as f64;
        let em = Em { across: s.em.across * by, down: s.em.down * by };
        let s = Setting { dx: s.dx * by, base: s.base * by, em, sigma: s.sigma.map(|v| v * by), track: s.track };
        let found = settle(&small, face, (s, shrink_small), near, crossed)?;
        let sigma = found.sigma.map(|v| ((v * v - 1.0 / 12.0).max(0.0) * n * n).max(0.04).sqrt());
        let em = Em { across: found.em.across * n, down: found.em.down * n };
        let setting =
            Setting { dx: found.setting.dx * n, base: found.setting.base * n, em, sigma: found.setting.sigma.map(|v| v * n), ..found.setting };
        let pens = found.pens.iter().map(|word| word.iter().map(|pen| pen.map(|v| v * n)).collect()).collect();
        let found = Fit { em, sigma, pens, setting, ..found };
        // Then once more on all of the ink, close to that.
        let exact = settle_whole(line, found.face.clone(), (found.setting, 1), Some(found.weight), crossed);
        return Some(exact.filter(|exact| exact.score > found.score).unwrap_or(found));
    }
    settle_whole(line, face, (s, shrink), near, crossed)
}

/// [`settle`] on all of the line's ink, however large it is.
fn settle_whole(line: &Line, face: Arc<Face>, (s, shrink): (Setting, usize), near: Option<Weight>, crossed: bool) -> Option<Fit> {
    let n = shrink as f64;
    let shapes = shapes(&face, line.words)?;
    let samples = cut(line, 1);
    let mut full = Setting {
        dx: s.dx * n,
        base: s.base * n,
        em: Em { across: s.em.across * n, down: s.em.down * n },
        sigma: s.sigma.map(|v| (v * v * n * n - if shrink > 1 { n * n / 12.0 } else { 0.0 }).max(0.0).sqrt()),
        track: s.track,
    };
    if crossed && (full.sigma[0] - full.sigma[1]).abs() > MOST_UNEVEN {
        full.sigma = [0.5 * (full.sigma[0] + full.sigma[1]); 2];
    }
    let (steps, rounds) = if near.is_some() { ([0.2, 0.2, 0.002, 0.1], 2) } else { ([0.4, 0.4, 0.004, 0.3 * n], if shrink > 1 { 3 } else { 2 }) };
    let mut pair =
        Pair::new(&samples, shapes.iter().map(|shape| near.map_or_else(|| shape.clone(), |weight| shape.thickened(weight))).collect(), crossed);
    let (mut s, mut score) = climb(&pair, full, steps, rounds);
    if score < GOOD
        && let Some((kept, em)) = agreeing(&samples, &pair.shapes)
    {
        full.em = Em { across: em, down: em * full.em.down / full.em.across };
        pair.samples = Arc::new(kept);
        (s, score) = climb(&pair, full, [0.5, 1.0, 0.02, 0.4 * n], 4);
    }
    // Type is rarely stretched: as wide as it is high, unless the print clearly says otherwise.
    if (s.em.across / s.em.down - 1.0).abs() < 0.03 {
        let even = Setting { em: Em { across: s.em.across, down: s.em.across }, ..s };
        let (even, close) = climb_even(&pair, even);
        if close > score - 0.0015 {
            (s, score) = (even, close);
        }
    }
    let sound = pair.samples.clone();
    let (weight, s, score) = weigh(&Pair { shapes: Arc::new(shapes.clone()), ..pair }, s, score, near);
    let shapes: Vec<Shape> = shapes.iter().map(|shape| shape.thickened(weight)).collect();
    let words: Vec<(usize, &Shape)> = shapes.iter().enumerate().collect();
    let pens = spread(&words, |(index, shape)| {
        let sample = samples.iter().find(|sample| sample.word == *index);
        Some(sample.map_or_else(|| shape.pens.iter().map(|_| [0.0, s.base]).collect(), |sample| settle_word(sample, shape, s)))
    });
    let odd = (0..line.words.len()).filter(|i| !sound.iter().any(|sample| sample.word == *i)).collect();
    Some(Fit { face, em: s.em, sigma: s.sigma, weight, score, pens, odd, setting: s })
}

/// Move a word, then each of its characters, to where they match the scan best.
fn settle_word(sample: &Sample, shape: &Shape, s: Setting) -> Vec<[f64; 2]> {
    let size = (sample.ink.w, sample.ink.h);
    let mut at = origin(sample, shape, s);
    let score = |at: [f64; 2]| Match::of(&sample.ink, &draw(shape, s, at, size)).score();
    let mut best = score(at);
    let mut step = (0.03 * s.em.across).max(0.5);
    for _ in 0..4 {
        for [x, y] in [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]] {
            let next = [at[0] + x * step, at[1] + y * step];
            let new = score(next);
            // The line's baseline is straight unless a word clearly says otherwise.
            if new > best + if y == 0.0 { 0.0 } else { 0.004 } {
                (at, best) = (next, new);
            }
        }
        step *= 0.5;
    }
    let mut pens: Vec<f64> = shape.set(s).map(|p| at[0] + p).collect();
    let place = |glyph: &GlyphOutline, pen: f64| {
        let mut field = Field::new(size.0, size.1);
        put(&mut field, &stamp(glyph, s.em, [pen, at[1]], s.sigma), 0, 0);
        field
    };
    let mut drawn: Vec<Field> = shape.glyphs.iter().zip(&pens).map(|(g, p)| place(g, *p)).collect();
    let mut all = Field::new(size.0, size.1);
    for field in &drawn {
        all.v.iter_mut().zip(&field.v).for_each(|(t, v)| *t += v);
    }
    let whole = Match::of(&sample.ink, &all);
    let gain = if whole.drawn > 1e-9 { (whole.both / whole.drawn) as f32 } else { 1.0 };
    let unit = (0.02 * s.em.across).max(0.25);
    for ((glyph, pen), own) in shape.glyphs.iter().zip(&mut pens).zip(&mut drawn) {
        if glyph.contours.is_empty() {
            continue;
        }
        let rest: Vec<f32> = sample.ink.v.iter().zip(&all.v).zip(&own.v).map(|((ink, all), own)| ink - gain * (all - own)).collect();
        let miss = |field: &Field| rest.iter().zip(&field.v).map(|(r, f)| f64::from(r - gain * f).powi(2)).sum::<f64>();
        let still = miss(own);
        let (mut found, mut least) = (*pen, still);
        for k in [-3.0, -2.0, -1.0, 1.0, 2.0, 3.0] {
            let next = place(glyph, *pen + k * unit);
            let left = miss(&next);
            if left < least && left < 0.97 * still {
                (found, least) = (*pen + k * unit, left);
            }
        }
        // Then finer, for the letters set beside it.
        for step in [0.5 * unit, 0.25 * unit] {
            let around = [found - step, found + step].map(|x| (x, miss(&place(glyph, x))));
            if let Some(better) = around.into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).filter(|(_, left)| *left < 0.995 * least) {
                (found, least) = better;
            }
        }
        if found != *pen {
            let next = place(glyph, found);
            all.v.iter_mut().zip(&next.v).zip(&own.v).for_each(|((all, new), old)| *all += new - old);
            *own = next;
            *pen = found;
        }
    }
    pens.iter().map(|x| [x + sample.x, at[1] + sample.y]).collect()
}

/// How a channel shows ink: moved across and down, blurred across and down, and its curve.
type Seen = [f64; 5];

/// How each colour channel shows the ink of a line set as `fit` says: the channels are measured one
/// by one, from what they lose to the ink. A channel the ink hardly darkens says nothing about
/// itself and is taken to be like the strongest. `near`: how they were found to a moment before, on nearly the same ink.
pub(super) fn lens(taken: &[[f32; 3]], (w, h): (usize, usize), words: &[Word], fit: &Fit, near: Option<&Lens>) -> Lens {
    let plain = Lens::plain(fit.sigma);
    // Only the line's own box, with room for the blur.
    let room = 4.0 + 3.0 * fit.sigma[0].max(fit.sigma[1]);
    let (Some(first), Some(last)) = (words.first(), words.last()) else { return plain };
    let Some(base) = fit.pens.iter().flatten().map(|p| p[1]).reduce(f64::max) else { return plain };
    let clamp = |v: f64, max: usize| v.clamp(0.0, max as f64) as usize;
    let (x0, x1) = (clamp(first.left - room, w), clamp((last.right + room).ceil(), w));
    let (y0, y1) = (clamp(base - 1.15 * fit.em.down - room, h), clamp((base + 0.4 * fit.em.down + room).ceil(), h));
    if x1 <= x0 || y1 <= y0 || taken.len() != w * h {
        return plain;
    }
    let channel = |c: usize| {
        let mut field = Field::new(x1 - x0, y1 - y0);
        for (y, row) in field.v.chunks_mut(x1 - x0).enumerate() {
            row.iter_mut().zip(taken.iter().skip((y0 + y) * w + x0)).for_each(|(v, t)| *v = t[c].abs());
            for word in fit.odd.iter().filter_map(|i| words.get(*i)) {
                let (from, to) = (clamp(word.left - x0 as f64, x1 - x0), clamp((word.right - x0 as f64).ceil(), x1 - x0));
                row.iter_mut().take(to).skip(from).for_each(|v| *v = 0.0);
            }
        }
        field
    };
    let seen = [0, 1, 2].map(channel);
    let power = |f: &Field| f.v.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>().sqrt();
    let powers = [0, 1, 2].map(|c: usize| power(&seen[c]));
    let strongest = powers.iter().copied().fold(0.0, f64::max);
    let glyphs: Vec<(GlyphOutline, [f64; 2])> = words
        .iter()
        .zip(&fit.pens)
        .enumerate()
        .filter(|(i, _)| !fit.odd.contains(i))
        .flat_map(|(_, (word, pens))| word.chars.iter().zip(pens))
        .filter_map(|(c, pen)| Some((thickened(fit.face.glyph(*c)?.as_ref(), fit.weight), *pen)))
        .collect();
    let (glyphs, em) = (Arc::new(glyphs), fit.em);
    let start = |c: usize| -> Seen {
        near.map_or([0.0, 0.0, fit.sigma[0], fit.sigma[1], 1.0], |lens| {
            [lens.shift[c][0], lens.shift[c][1], lens.blur[c][0], lens.blur[c][1], lens.curve[c]]
        })
    };
    let (first, rounds) = if near.is_some() { (0.1, 3) } else { (0.4, 5) };
    let threads = super::crew::threads();
    let measured = spread(&[0usize, 1, 2], |c| {
        if powers[*c] < 0.2 * strongest {
            return Some(None);
        }
        let seen = Arc::new(seen[*c].clone());
        // The letters before they are blurred, and how alike they are then.
        type Drawn = (f64, Arc<Field>);
        let scores = |tries: &[Seen], known: Option<(Seen, Arc<Field>)>| -> Vec<Option<Drawn>> {
            let (seen, glyphs) = (seen.clone(), glyphs.clone());
            super::crew::each(tries.to_vec(), move |[dx, dy, across, down, power]: Seen| {
                let sharp = known.as_ref().filter(|(of, _)| of[0] == dx && of[1] == dy).map(|(_, sharp)| sharp.clone());
                let sharp = sharp.unwrap_or_else(|| {
                    let mut drawn = Field::new(seen.w, seen.h);
                    for (glyph, pen) in glyphs.iter() {
                        put(&mut drawn, &stamp(glyph, em, [pen[0] + dx, pen[1] + dy], [0.0; 2]), x0 as i64, y0 as i64);
                    }
                    Arc::new(drawn)
                });
                let mut drawn = Field::clone(&sharp).blurred([across, down]);
                curve(&mut drawn, power);
                (Match::of(&seen, &drawn).score(), sharp)
            })
        };
        let at = start(*c);
        let (best, sharp) = scores(&[at], None).pop()??;
        let now = std::cell::RefCell::new((at, best, sharp));
        let mut step = first;
        super::crew::with_threads(threads.div_ceil(3), || {
            for _ in 0..rounds {
                for _ in 0..3 {
                    let before = now.borrow().1;
                    let make = |k: usize, direction: f64| {
                        let mut next = now.borrow().0;
                        *next.get_mut(k)? += direction * step;
                        Some([next[0], next[1], next[2].max(0.0), next[3].max(0.0), next[4].clamp(0.5, 1.5)])
                    };
                    let score = |tries: &[Seen]| {
                        let (at, _, sharp) = now.borrow().clone();
                        scores(tries, Some((at, sharp)))
                    };
                    let take = |next: Seen, (score, sharp): Drawn| {
                        let better = score > now.borrow().1;
                        if better {
                            now.replace((next, score, sharp));
                        }
                        better
                    };
                    go_through(at.len(), make, score, take);
                    if now.borrow().1 - before < 1e-5 {
                        break;
                    }
                }
                step *= 0.5;
            }
        });
        Some(Some(now.into_inner().0))
    });
    let like = powers.iter().zip(&measured).max_by(|a, b| a.0.total_cmp(b.0)).and_then(|(_, m)| *m).unwrap_or(start(0));
    let all = [0, 1, 2].map(|c: usize| measured.get(c).copied().flatten().unwrap_or(like));
    Lens { shift: all.map(|m| [m[0], m[1]]), blur: all.map(|m| [m[2], m[3]]), curve: all.map(|m| m[4]) }
}

/// Kinds of characters whose sizes differ from face to face, whatever the em.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Digit,
    Capital,
    /// A small letter as high as an "x", or one that hangs below the line.
    Low,
    /// A small letter as high as an "l".
    Tall,
    Square,
    Other,
}

impl Kind {
    pub fn of(c: char) -> Kind {
        match c {
            '0'..='9' => Kind::Digit,
            'b' | 'd' | 'f' | 'h' | 'i' | 'j' | 'k' | 'l' | 't' => Kind::Tall,
            _ if super::is_cjk(c) => Kind::Square,
            _ if c.is_uppercase() => Kind::Capital,
            _ if c.is_lowercase() => Kind::Low,
            _ => Kind::Other,
        }
    }
}

/// How to draw letters in a face that isn't the line's own so that they pass for the line's: as
/// large, heavy and soft as the line's letters are next to the same ones in that face.
#[derive(Clone, Debug)]
pub(super) struct Guise {
    em: Em,
    kinds: Vec<(Kind, Em)>,
    pub base: f64,
    pub weight: Weight,
    pub blur: f64,
}

impl Guise {
    /// The em `c` is drawn at.
    pub fn em(&self, c: char) -> Em {
        self.kinds.iter().find(|(kind, _)| *kind == Kind::of(c)).map_or(self.em, |(_, em)| *em)
    }
}

/// A letter's ink on a grid of its own, whose top is at `y` on the line's.
pub(super) struct Cut {
    pub c: char,
    pub ink: Field,
    pub y: f64,
}

/// How many letters are compared to learn a guise, and how alike a letter has to be to the face's
/// for its size to count.
const COMPARED: usize = 24;
const LIKE: f64 = 0.85;

/// Learn how `face`'s letters are drawn to look like `letters`. `None` when too few are alike.
pub(super) fn guise(face: &Face, letters: &[Cut], em: Em, sigma: f64) -> Option<Guise> {
    face.read(letters.iter().map(|l| l.c));
    let mut seen = Vec::new();
    let few: Vec<&Cut> = letters
        .iter()
        .filter(|l| {
            let new = !seen.contains(&l.c);
            seen.push(l.c);
            new
        })
        .take(COMPARED)
        .collect();
    let steps = [0.5, 0.5, 0.03, 0.2];
    let found = spread(&few, |cut| {
        let shape = Shape::of(face, &[cut.c])?;
        let (left, right) = super::extent(&super::profile(&cut.ink, 0..cut.ink.w, 0..cut.ink.h, true))?;
        let (top, bottom) = super::extent(&super::profile(&cut.ink, 0..cut.ink.w, 0..cut.ink.h, false))?;
        let own = Em { across: (right - left) / (shape.right - shape.left), down: (bottom - top) / (shape.top - shape.bottom) };
        // Strokes such as a dash's say little about the em.
        let near = |a: f64, b: f64| (0.6..=1.6).contains(&(a / b));
        if !near(own.across, em.across) || !near(own.down, em.down) {
            return None;
        }
        let sample = Sample { ink: cut.ink.clone(), x: 0.0, y: 0.0, centre: 0.5 * (left + right), width: right - left, word: 0 };
        let base = 0.5 * (top + bottom) + 0.5 * (shape.top + shape.bottom) * own.down;
        let start = Setting { dx: 0.0, base, em: own, sigma: [sigma; 2], track: 0.0 };
        let pair = Pair::new(std::slice::from_ref(&sample), vec![shape], false);
        let (s, score) = climb(&pair, start, steps, 4);
        let shape = Arc::into_inner(pair.shapes)?.pop()?;
        // Thick strokes widen narrow letters more than high ones: that is weight, not size.
        let s = Setting { em: Em { across: s.em.across.clamp(0.94 * s.em.down, 1.06 * s.em.down), ..s.em }, ..s };
        (score >= LIKE).then_some(((Kind::of(cut.c), s.base + cut.y), sample, shape, s))
    });
    let usual = |of: &dyn Fn(&Setting) -> f64, kind: Option<Kind>| {
        super::middle(found.iter().filter(|((own, _), ..)| kind.is_none_or(|k| k == *own)).map(|(.., s)| of(s)).collect())
    };
    let size = |kind| Some(Em { across: usual(&|s| s.em.across, kind)?, down: usual(&|s| s.em.down, kind)? });
    let all = size(None)?;
    // A kind whose size is far from the others' is drawn another way, such as numerals as low as
    // small letters: its size says nothing about the ones the line lacks.
    let close = |em: &Em| (em.across / all.across - 1.0).abs() < 0.25 && (em.down / all.down - 1.0).abs() < 0.25;
    let kinds = [Kind::Digit, Kind::Capital, Kind::Low, Kind::Tall, Kind::Square];
    let kinds = kinds.into_iter().filter_map(|k| Some((k, size(Some(k)).filter(close)?))).collect();
    let base = super::middle(found.iter().map(|((_, base), ..)| *base).collect())?;
    // As much ink as the letters have: how strokes of another shape line up says little about how
    // thick they are, and how soft they look says nothing.
    let ink: f64 = found.iter().map(|(_, sample, ..)| sum(&sample.ink)).sum();
    let drawn = |weight: f64| -> f64 {
        found
            .iter()
            .map(|(_, _, shape, s)| shape.glyphs.iter().map(|g| sum(&stamp(&thickened(g, [weight; 2]), s.em, [0.0; 2], [0.0; 2]).ink)).sum::<f64>())
            .sum()
    };
    let (mut thin, mut thick) = (-MAX_WEIGHT, 1.5 * MAX_WEIGHT);
    for _ in 0..8 {
        let weight = 0.5 * (thin + thick);
        if drawn(weight) < ink { thin = weight } else { thick = weight }
    }
    let weight = [0.5 * (thin + thick); 2];
    // And as gathered: ink spread over more pixels looks paler. Not far from how soft the edges are.
    let dense = |fields: &mut dyn Iterator<Item = Field>| {
        let (all, squares) =
            fields.fold((0.0, 0.0), |(all, squares), f| (all + sum(&f), squares + f.v.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>()));
        squares / f64::max(all, 1e-9)
    };
    let wanted = dense(&mut found.iter().map(|(_, sample, ..)| sample.ink.clone()));
    let heavy: Vec<(Shape, Em)> = found.iter().map(|(_, _, shape, s)| (shape.thickened(weight), s.em)).collect();
    let (mut sharp, mut soft) = (0.6 * sigma, 1.15 * sigma);
    for _ in 0..6 {
        let blur = 0.5 * (sharp + soft);
        let drawn = dense(&mut heavy.iter().flat_map(|(shape, em)| shape.glyphs.iter().map(move |g| stamp(g, *em, [0.0; 2], [blur; 2]).ink)));
        if drawn > wanted { sharp = blur } else { soft = blur }
    }
    Some(Guise { em: all, kinds, base, weight, blur: 0.5 * (sharp + soft) })
}

fn sum(field: &Field) -> f64 {
    field.v.iter().map(|v| f64::from(*v)).sum()
}
