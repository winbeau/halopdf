//! How wide the letters of a typeface nobody here has are, read off the scan.
//!
//! The nearest face says it only roughly, and what it is out by adds up along a word. The scan shows
//! more: from the middle of one letter's ink to the middle of the next one's is the first one's
//! width, less where its own middle lies, plus where the next one's does. All neighbours of all lines
//! in the type together tell each letter's width and middle; the nearest face says what they don't.

use super::faces::{is_cjk, thickened};
use super::{Letter, Old, Row, middle};

/// How exactly the middle of a letter's ink is known (pixels), and how much more it is out by (ems).
const SEEN: [f64; 2] = [0.15, 0.008];
/// How far off a face like the row's is about a letter's width and middle, and a guess without a
/// face (ems).
const LIKE: [f64; 2] = [0.025, 0.015];
const GUESSED: [f64; 2] = [0.06, 0.03];
/// The same for letters that are all as wide as each other, once it is known how wide that is.
const SAME: f64 = 0.004;
/// How far off all widths may be alike: by a share of them, and by an amount (ems); and how far off
/// the digits' may be.
const SHARE: f64 = 0.02;
const AMOUNT: f64 = 0.03;
const DIGITS: f64 = 0.03;
/// Neighbours further than this from what the face says (ems) were cut or read wrong.
const WILD: f64 = 0.15;

/// From the middle of a letter's ink to the middle of the next one's.
#[derive(Clone, Copy, Debug)]
pub(super) struct Gap {
    pair: [char; 2],
    wide: f64,
}

/// A letter's width, and from its origin to the middle of its ink (pixels).
#[derive(Clone, Copy, Debug)]
struct Wide {
    c: char,
    width: f64,
    middle: f64,
}

/// How far off all of a row's letters are alike.
#[derive(Clone, Copy, Debug, Default)]
struct Others {
    share: f64,
    amount: f64,
    /// Digits, besides.
    digits: f64,
}

impl Others {
    fn add(&self, wide: &Wide) -> f64 {
        self.share * wide.width + self.amount + if wide.c.is_ascii_digit() { self.digits } else { 0.0 }
    }
}

/// What is known of a row's letters.
#[derive(Clone, Debug, Default)]
pub(super) struct Widths {
    known: Vec<Wide>,
    /// How the other letters' widths differ from what the row's face says.
    others: Option<Others>,
    /// What other lines in the same type show.
    lent: Vec<Vec<Gap>>,
}

/// What to add to each letter's width and middle: the least that explains by how much the pairs in
/// `seen` are wider than supposed. All widths can also be out alike, by a share and by an amount.
fn least(supposed: &[(Wide, [f64; 2])], seen: &[([usize; 2], f64)], em: f64) -> (Vec<[f64; 2]>, Others) {
    let n = supposed.len();
    let (share, amount, digits) = (2 * n, 2 * n + 1, 2 * n + 2);
    // How far each number may be off: they are solved for in these units.
    let mut off: Vec<f64> = supposed.iter().flat_map(|(_, off)| *off).collect();
    off.extend([SHARE, AMOUNT * em, DIGITS * em]);
    let trust = 1.0 / SEEN[0].hypot(SEEN[1] * em);
    let pairs: Vec<([(usize, f64); 6], f64)> = seen
        .iter()
        .map(|([a, b], by)| {
            let wide = &supposed[*a].0;
            let digit = f64::from(u8::from(wide.c.is_ascii_digit()));
            let parts = [(2 * a, 1.0), (2 * a + 1, -1.0), (2 * b + 1, 1.0), (share, wide.width), (amount, 1.0), (digits, digit)];
            (parts.map(|(k, v)| (k, trust * v * off[k])), trust * by)
        })
        .collect();
    // Conjugate gradients.
    let normal = |x: &[f64]| {
        let mut out = x.to_vec();
        for (parts, _) in &pairs {
            let sum: f64 = parts.iter().map(|(k, v)| v * x[*k]).sum();
            parts.iter().for_each(|(k, v)| out[*k] += v * sum);
        }
        out
    };
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    let mut x = vec![0.0; off.len()];
    let mut rest = x.clone();
    for (parts, by) in &pairs {
        parts.iter().for_each(|(k, v)| rest[*k] += v * by);
    }
    let mut way = rest.clone();
    let mut left = dot(&rest, &rest);
    for _ in 0..4 * off.len() {
        if left < 1e-10 {
            break;
        }
        let along = normal(&way);
        let step = left / dot(&way, &along);
        x.iter_mut().zip(&way).for_each(|(x, w)| *x += step * w);
        rest.iter_mut().zip(&along).for_each(|(r, a)| *r -= step * a);
        let now = dot(&rest, &rest);
        way.iter_mut().zip(&rest).for_each(|(w, r)| *w = r + now / left * *w);
        left = now;
    }
    x.iter_mut().zip(&off).for_each(|(x, off)| *x *= off);
    let others = Others { share: x[share], amount: x[amount], digits: x[digits] };
    (supposed.iter().enumerate().map(|(k, (wide, _))| [x[2 * k] + others.add(wide), x[2 * k + 1]]).collect(), others)
}

/// Where a letter's ink starts, has its middle and ends (pixels).
#[derive(Clone, Copy, Debug)]
struct Reach {
    start: f64,
    middle: f64,
    end: f64,
}

/// The most of the ink left out at either side, as blur has no edge.
const FAINT: f64 = 0.03;

/// The reach of ink of these amounts, in rows `w` long from `x`.
fn reach(ink: impl Iterator<Item = f64>, w: usize, x: i64) -> Option<Reach> {
    let mut columns = vec![0.0; w.max(1)];
    ink.enumerate().for_each(|(i, v)| columns[i % w.max(1)] += v.max(0.0));
    let all: f64 = columns.iter().sum();
    if all <= 0.0 {
        return None;
    }
    let up_to = |share: f64| {
        let mut before = 0.0;
        for (i, v) in columns.iter().enumerate() {
            if before + v >= share * all {
                return i as f64 - 0.5 + (share * all - before) / v.max(1e-9);
            }
            before += v;
        }
        columns.len() as f64 - 0.5
    };
    let middle = columns.iter().enumerate().map(|(i, v)| i as f64 * v).sum::<f64>() / all;
    let x = x as f64;
    Some(Reach { start: x + up_to(FAINT), middle: x + middle, end: x + up_to(1.0 - FAINT) })
}

fn reach_of(letter: &Letter) -> Option<Reach> {
    reach(letter.taken.iter().map(|t| f64::from(t.iter().sum::<f32>())), letter.w, letter.x)
}

/// Where the middle of the letter's ink is.
fn centre(letter: &Letter) -> Option<f64> {
    reach_of(letter).map(|r| r.middle)
}

/// The row's neighbours that stand in one word, each with ink of its own.
pub(super) fn gaps(chars: &[Old]) -> Vec<Gap> {
    let whole = |o: &Old| o.letter.as_ref().filter(|l| l.clean).and_then(centre);
    let next = chars.iter().zip(chars.iter().skip(1)).filter(|(_, b)| !b.apart);
    next.filter_map(|(a, b)| Some(Gap { pair: [a.c, b.c], wide: whole(b)? - whole(a)? })).collect()
}

impl Row {
    /// Whether its letters' widths come from a face that isn't its own, or from none.
    pub(super) fn foreign(&self) -> bool {
        !self.sure || self.guise.is_some()
    }

    /// Whether all digits are as wide as each other, as in most faces.
    fn even_digits(&self) -> bool {
        let wide = |c: char| self.face.as_ref().and_then(|f| f.glyph(c)).map(|g| g.width);
        wide('0').zip(wide('1')).is_some_and(|(a, b)| (a - b).abs() < 0.01)
    }

    /// What the row's face says of `c`, and how far off that may be. The scan shows how wide its ink
    /// is; only the room beside it has to be the face's. Han letters and digits stand in the middle
    /// of a room that is the same for all.
    fn supposed(&self, c: char) -> (Wide, [f64; 2]) {
        let em = self.em_of(c);
        let digit = c.is_ascii_digit() && self.even_digits();
        let own = self.chars.iter().filter_map(|o| o.letter.as_ref()).chain(&self.lent).filter(|l| l.c == c && l.clean);
        let seen: Vec<Reach> = own.filter_map(reach_of).collect();
        let usual = |part: fn(&Reach) -> f64| middle(seen.iter().map(part).collect());
        let seen = usual(|r| r.end - r.start).zip(usual(|r| r.middle - r.start));
        let drawn = self.face.as_ref().and_then(|f| f.glyph(c)).and_then(|glyph| {
            let ink = self.lens.stamp(1, &thickened(&glyph, self.weight), em, [0.0; 2]);
            let drawn = reach(ink.ink.v.iter().map(|v| f64::from(*v)), ink.ink.w, ink.x)?;
            Some((glyph.width, drawn))
        });
        let like = if drawn.is_some() { LIKE } else { GUESSED };
        let (long, half) =
            seen.or(drawn.as_ref().map(|(_, d)| (d.end - d.start, d.middle - d.start))).unwrap_or((0.45 * em.across, 0.225 * em.across));
        let (mut width, mut start) = (long + 0.1 * em.across, 0.05 * em.across);
        if let Some((wide, drawn)) = drawn {
            let wider = long - (drawn.end - drawn.start);
            (width, start) = (wide * em.across + wider, drawn.start);
            if digit || is_cjk(c) {
                (width, start) = (wide * self.em.across, drawn.start - 0.5 * wider);
            }
        }
        if is_cjk(c) {
            width = self.em.across;
        }
        let same = if digit || is_cjk(c) { SAME } else { like[0] };
        (Wide { c, width, middle: start + half }, [same * em.across, like[1] * em.across])
    }

    /// How far `c` moves the pen, when the scan shows it.
    pub(super) fn width_of(&self, c: char) -> Option<f64> {
        if let Some(known) = self.widths.known.iter().find(|w| w.c == c) {
            return Some(known.width);
        }
        let others = self.widths.others.filter(|_| self.face.as_ref().is_some_and(|f| f.glyph(c).is_some()))?;
        let supposed = self.supposed(c).0;
        Some(supposed.width + others.add(&supposed))
    }

    /// Also go by `gaps` of another line in the same type.
    pub(super) fn heed(&mut self, gaps: Vec<Gap>) {
        self.widths.lent.push(gaps);
    }

    /// Measure the letters, and put the origins of the row's own and those lent to it where these
    /// widths have them.
    pub(super) fn measured(mut self) -> Row {
        if !self.foreign() {
            return self;
        }
        let own = gaps(&self.chars);
        let mut letters: Vec<char> = own.iter().chain(self.widths.lent.iter().flatten()).flat_map(|g| g.pair).collect();
        letters.extend(self.chars.iter().filter(|o| o.letter.is_some()).map(|o| o.c).chain(self.lent.iter().map(|l| l.c)));
        letters.sort_unstable();
        letters.dedup();
        let supposed: Vec<(Wide, [f64; 2])> = letters.iter().map(|c| self.supposed(*c)).collect();
        let find = |c: char| letters.binary_search(&c).ok();
        // By how much each pair is wider than supposed, and by how much they usually are: a line may
        // be set wider or tighter as a whole.
        let wider = |gaps: &[Gap]| {
            let wider = gaps.iter().filter_map(|g| {
                let (a, b) = (find(g.pair[0])?, find(g.pair[1])?);
                Some(([a, b], g.wide - (supposed.get(a)?.0.width - supposed.get(a)?.0.middle + supposed.get(b)?.0.middle)))
            });
            let wider: Vec<([usize; 2], f64)> = wider.collect();
            let usual = middle(wider.iter().map(|(_, by)| *by).collect()).unwrap_or(0.0);
            let near = wider.into_iter().map(|(pair, by)| (pair, by - usual)).filter(|(_, by)| by.abs() < WILD * self.em.across);
            (near.collect::<Vec<_>>(), usual)
        };
        let (mut seen, usual) = wider(&own);
        self.widths.lent.iter().for_each(|line| seen.extend(wider(line).0));
        let (add, others) = least(&supposed, &seen, self.em.across);
        self.widths.others = Some(Others { amount: others.amount + usual, ..others });
        self.widths.known =
            supposed.iter().zip(&add).map(|((w, _), by)| Wide { c: w.c, width: w.width + usual + by[0], middle: w.middle + by[1] }).collect();
        self.settle();
        self
    }

    /// Put every letter's origin where its ink says it is.
    fn settle(&mut self) {
        let known = std::mem::take(&mut self.widths.known);
        let find = |c: char| known.iter().find(|w| w.c == c);
        let settle = |l: &mut Letter| {
            if let Some((wide, x)) = find(l.c).zip(centre(l)) {
                l.pen[0] = x - wide.middle;
            }
        };
        self.lent.iter_mut().for_each(settle);
        let mut end = None;
        let mut spaces = Vec::new();
        for old in &mut self.chars {
            if let Some(letter) = &mut old.letter {
                settle(letter);
                old.pen[0] = letter.pen[0];
                if let Some(start) = end.filter(|_| spaces.last().is_some_and(|s: &(bool, f64)| s.0)) {
                    spaces.push((false, old.pen[0] - start));
                }
                end = find(old.c).map(|w| old.pen[0] + w.width);
            } else if let Some(end) = end {
                old.pen[0] = end;
                spaces.push((true, 0.0));
            }
        }
        let usual = self.space;
        let spaces = spaces.into_iter().filter(|(open, wide)| !open && *wide > 0.4 * usual && *wide < 3.0 * usual).map(|(_, wide)| wide);
        self.space = middle(spaces.collect()).unwrap_or(usual);
        self.widths.known = known;
    }
}
