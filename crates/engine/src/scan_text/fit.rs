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
}

/// The score from which the face is taken for the one the line is set in.
pub(super) const GOOD: f64 = 0.93;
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

fn draw(shape: &Shape, s: Setting, at: [f64; 2], (w, h): (usize, usize)) -> Field {
    let mut field = Field::new(w, h);
    for (glyph, pen) in shape.glyphs.iter().zip(shape.set(s)) {
        put(&mut field, &stamp(glyph, s.em, [at[0] + pen, at[1]], [0.0; 2]), 0, 0);
    }
    field.blurred(s.sigma)
}

/// Where a word's first origin is, so that its ink is centred where the scan's is.
fn origin(sample: &Sample, shape: &Shape, s: Setting) -> [f64; 2] {
    [sample.centre - 0.5 * (shape.left + shape.right + shape.gaps() * s.track) * s.em.across + s.dx, s.base - sample.y]
}

fn compare(samples: &[Sample], shapes: &[Shape], s: Setting) -> f64 {
    samples
        .iter()
        .filter_map(|sample| Some((sample, shapes.get(sample.word)?)))
        .map(|(sample, shape)| Match::of(&sample.ink, &draw(shape, s, origin(sample, shape, s), (sample.ink.w, sample.ink.h))))
        .fold(Match::default(), Match::and)
        .score()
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

/// The better of two guesses: the words as wide as they are because of the letters' size, or because
/// the letters are set further apart, as titles often are.
fn guess(samples: &[Sample], shapes: &[Shape], top: f64, bottom: f64, any_width: bool) -> Option<(Setting, f64)> {
    let scored = |s: Setting| (s, compare(samples, shapes, s));
    let plain = first_guess(samples, shapes, top, bottom, any_width).map(scored);
    let apart = apart(samples, shapes, top, bottom).map(scored);
    plain.into_iter().chain(apart).max_by(|a, b| a.1.total_cmp(&b.1))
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
fn climb_even(samples: &[Sample], shapes: &[Shape], s: Setting) -> (Setting, f64) {
    climb_by(samples, shapes, s, [0.3, 0.3, 0.004, 0.15], 3, true)
}

/// Improve `s` a step at a time, each step half the last.
fn climb(samples: &[Sample], shapes: &[Shape], s: Setting, steps: [f64; 4], rounds: usize) -> (Setting, f64) {
    climb_by(samples, shapes, s, steps, rounds, false)
}

/// [`climb`]; with `even`, both sides of the em change together.
fn climb_by(samples: &[Sample], shapes: &[Shape], mut s: Setting, steps: [f64; 4], rounds: usize, even: bool) -> (Setting, f64) {
    let mut best = compare(samples, shapes, s);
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
            for change in tries {
                for direction in [1.0, -1.0] {
                    let next = change(s, direction);
                    let score = compare(samples, shapes, next);
                    if score > best {
                        (s, best) = (next, score);
                        break;
                    }
                }
            }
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
/// blurred one look alike at a glance, so they are measured together.
fn weigh(samples: &[Sample], shapes: &[Shape], s: Setting, mut best: f64) -> (Weight, Setting, f64) {
    let heavier = |weight: Weight| shapes.iter().map(|shape| shape.thickened(weight)).collect::<Vec<_>>();
    let (mut weight, mut s): (Weight, Setting) = ([0.0; 2], s);
    let mut step = 0.008;
    for _ in 0..4 {
        for [x, y] in [[1.0, 1.0], [1.0, 0.0], [0.0, 1.0]] {
            for direction in [1.0, -1.0] {
                let next: Weight = [weight[0] + direction * x * step, weight[1] + direction * y * step];
                if next.iter().any(|w| w.abs() > MAX_WEIGHT) {
                    continue;
                }
                let drawn = heavier(next);
                let blurs = [0.0, -0.1, 0.1].map(|d| Setting { sigma: s.sigma.map(|v| (v + d).max(0.0)), ..s });
                let found = blurs.into_iter().map(|s| (s, compare(samples, &drawn, s))).max_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((setting, score)) = found.filter(|(_, score)| *score > best) {
                    (weight, s, best) = (next, setting, score);
                    break;
                }
            }
        }
        step *= 0.5;
    }
    (weight, s, best)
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
fn spread<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> Option<R> + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
    if threads < 2 || items.len() < 2 {
        return items.iter().filter_map(work).collect();
    }
    std::thread::scope(|scope| {
        let handles: Vec<_> =
            items.chunks(items.len().div_ceil(threads)).map(|part| scope.spawn(|| part.iter().filter_map(&work).collect::<Vec<R>>())).collect();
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
    /// And these with their letters made to look otherwise, as those of a mark across a page often are.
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
    let (top, bottom) = (line.top / n, line.bottom / n);
    let steps = [0.5, 0.5, 0.02, 0.35];
    let close = |samples: &[Sample], face: &Arc<Face>, start: Setting| -> Option<(Arc<Face>, Setting, f64)> {
        let shapes = shapes(face, line.words)?;
        let (s, score) = climb(samples, &shapes, start, steps, 4);
        Some((face.clone(), s, score))
    };
    let known = like.and_then(|like| {
        let shapes = shapes(like, line.words)?;
        close(&few, like, guess(&few, &shapes, top, bottom, true)?.0).filter(|(_, _, score)| *score >= GOOD || among == Among::This)
    });
    let known = known.or_else(|| {
        let tried = spread(if among == Among::This { &[] } else { faces }, |face| {
            let shapes = shapes(face, line.words)?;
            close(&few, face, guess(&few, &shapes, top, bottom, true)?.0).filter(|(_, s, score)| standing(*s, *score) >= CLOSE)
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
                    let (guess, score) = guess(&samples, &shapes, top, bottom, false)?;
                    Some((face.clone(), guess, score))
                });
                ranked.sort_by(best_first);
                ranked.truncate(ENTRANTS);
                let mut ranked = spread(&ranked, |(face, guess, _)| {
                    let (samples, shapes) = words(face, all)?;
                    let (s, score) = climb(&samples, &shapes, *guess, [0.5, 0.5, 0.02, 0.4], 1);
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
            if found.as_ref().is_some_and(own) {
                found?
            } else {
                let others = if among == Among::Stacked { &[][..] } else { others() };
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
    settle(line, face, setting, shrink)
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

/// The fit at the line's full size, with each word and character where the scan has it.
fn settle(line: &Line, face: Arc<Face>, s: Setting, shrink: usize) -> Option<Fit> {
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
        let found = settle(&small, face, s, shrink_small)?;
        let sigma = found.sigma.map(|v| ((v * v - 1.0 / 12.0).max(0.0) * n * n).max(0.04).sqrt());
        let pens = found.pens.iter().map(|word| word.iter().map(|pen| pen.map(|v| v * n)).collect()).collect();
        return Some(Fit { em: Em { across: found.em.across * n, down: found.em.down * n }, sigma, pens, ..found });
    }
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
    let (steps, rounds) = ([0.4, 0.4, 0.004, 0.3 * n], if shrink > 1 { 3 } else { 2 });
    let (mut s, mut score) = climb(&samples, &shapes, full, steps, rounds);
    let mut sound = Cow::Borrowed(&samples[..]);
    if score < GOOD
        && let Some((kept, em)) = agreeing(&samples, &shapes)
    {
        full.em = Em { across: em, down: em * full.em.down / full.em.across };
        (s, score) = climb(&kept, &shapes, full, [0.5, 1.0, 0.02, 0.4 * n], 4);
        sound = kept.into();
    }
    // Type is rarely stretched: as wide as it is high, unless the print clearly says otherwise.
    if (s.em.across / s.em.down - 1.0).abs() < 0.03 {
        let even = Setting { em: Em { across: s.em.across, down: s.em.across }, ..s };
        let (even, close) = climb_even(&sound, &shapes, even);
        if close > score - 0.0015 {
            (s, score) = (even, close);
        }
    }
    let (weight, s, score) = weigh(&sound, &shapes, s, score);
    let shapes: Vec<Shape> = shapes.iter().map(|shape| shape.thickened(weight)).collect();
    let mut pens = Vec::with_capacity(line.words.len());
    for (index, shape) in shapes.iter().enumerate() {
        let Some(sample) = samples.iter().find(|sample| sample.word == index) else {
            pens.push(shape.pens.iter().map(|_| [0.0, s.base]).collect());
            continue;
        };
        pens.push(settle_word(sample, shape, s));
    }
    let odd = (0..line.words.len()).filter(|i| !sound.iter().any(|sample| sample.word == *i)).collect();
    Some(Fit { face, em: s.em, sigma: s.sigma, weight, score, pens, odd })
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
/// itself and is taken to be like the strongest.
pub(super) fn lens(taken: &[[f32; 3]], (w, h): (usize, usize), words: &[Word], fit: &Fit) -> Lens {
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
    let score = |seen: &Field, [dx, dy, across, down, power]: Seen| {
        let mut drawn = Field::new(seen.w, seen.h);
        for (glyph, pen) in &glyphs {
            put(&mut drawn, &stamp(glyph, fit.em, [pen[0] + dx, pen[1] + dy], [0.0; 2]), x0 as i64, y0 as i64);
        }
        let mut drawn = drawn.blurred([across, down]);
        curve(&mut drawn, power);
        Match::of(seen, &drawn).score()
    };
    let start: Seen = [0.0, 0.0, fit.sigma[0], fit.sigma[1], 1.0];
    let measured = spread(&[0usize, 1, 2], |c| {
        let seen = &seen[*c];
        if powers[*c] < 0.2 * strongest {
            return Some(None);
        }
        let mut at = start;
        let mut best = score(seen, at);
        let mut step = 0.4;
        for _ in 0..5 {
            for _ in 0..3 {
                let before = best;
                for k in 0..at.len() {
                    for d in [step, -step] {
                        let mut next = at;
                        next[k] += d;
                        next = [next[0], next[1], next[2].max(0.0), next[3].max(0.0), next[4].clamp(0.5, 1.5)];
                        let new = score(seen, next);
                        if new > best {
                            (at, best) = (next, new);
                            break;
                        }
                    }
                }
                if best - before < 1e-5 {
                    break;
                }
            }
            step *= 0.5;
        }
        Some(Some(at))
    });
    let like = powers.iter().zip(&measured).max_by(|a, b| a.0.total_cmp(b.0)).and_then(|(_, m)| *m).unwrap_or(start);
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
        let start =
            Setting { dx: 0.0, base: 0.5 * (top + bottom) + 0.5 * (shape.top + shape.bottom) * own.down, em: own, sigma: [sigma; 2], track: 0.0 };
        let (samples, shapes) = ([sample], [shape]);
        let (s, score) = climb(&samples, &shapes, start, steps, 4);
        let ([sample], [shape]) = (samples, shapes);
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
