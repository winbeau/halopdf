//! A page is paper with layers of ink on it: a watermark, the text, a seal. Where they cross, the ink of the line that is
//! read is told from the others' by its strength and colour and by standing in a row where they run on; and what the others
//! have under it, or it under them, is put together from what is seen beside it.

use std::sync::Arc;

use halopdf_geom::Tilted;

use super::kinds::{Ink, NEARLY_AS_DARK, mixed_up};
use super::pixels::{Box4, Crossed, Field, Lifted, Paper, Picture, blur_of, grown, length, lift_crossed, paper_under, percentile, sub};

/// How many inks are told apart.
const INKS: usize = 4;
/// The least a mark takes from the paper to be ink (as [`length`] measures it), and by how much it has to stand out of the
/// paper's own noise.
const LEAST: f32 = 0.035;
const OUT_OF_NOISE: f32 = 3.5;
/// What the strokes of a line's or a mark's ink take at least.
const CLEAR: f32 = 0.07;
/// The directions looked along for what goes on under other ink.
const WAYS: usize = 24;

/// Another row near a line, and what its ink takes from the paper where that covers it, when that is known.
#[derive(Clone, Copy, Debug)]
pub(super) struct Beside {
    pub at: Tilted,
    pub ink: Option<Ink>,
}

/// How a line's ink goes with another where they cross. Ink covers a part of a pixel and leaves the rest of it as it is; under
/// or over the lighter of two inks the darker one can look another colour: a veil laid over the page makes black grey.
#[derive(Clone, Debug)]
pub(super) struct Mix {
    colours: Colours,
    /// The paper at every pixel.
    paper: Arc<Vec<[f32; 3]>>,
    /// Which of the darker inks is at each pixel, counted from 1, or 0 for none ([`Colours::others`]).
    which: Arc<Vec<u8>>,
    /// Where these pixels are on the page: left, top, right, bottom; and the height of the line there.
    at: [usize; 4],
    line: f64,
}

/// The colours of a [`Mix`].
#[derive(Clone, Debug)]
pub(super) struct Colours {
    /// The colour of the line's ink on paper, when it is the darker one.
    dark: [f32; 3],
    /// What the lighter one takes from the paper where it covers all of a pixel.
    light: [f32; 3],
    /// By how much the darker one is lighter there.
    veil: [f32; 3],
    /// Whether the line's ink is the darker one.
    own_dark: bool,
    /// When it is the lighter one: the darker ones, such as red letters among black ones, by their colour on paper and by how
    /// much lighter each is with the line's.
    others: Vec<([f32; 3], [f32; 3])>,
}

impl Colours {
    /// The same with a darker ink that takes `solid` from `paper`.
    fn with_dark(&self, paper: [f32; 3], solid: [f32; 3]) -> Colours {
        Colours { dark: [0, 1, 2].map(|c: usize| (paper[c] - solid[c]).max(0.0)), ..self.clone() }
    }
}

impl Mix {
    pub(super) fn colours(&self) -> &Colours {
        &self.colours
    }

    /// The same, of the part `at` of a page, with the middle of its line `line` pixels below the top of that.
    pub(super) fn at(self, at: [usize; 4], line: f64) -> Mix {
        Mix { at, line: at[1] as f64 + line, ..self }
    }

    /// How far the page's row of pixels `y` is from the line.
    pub(super) fn off(&self, y: usize) -> f64 {
        (y as f64 - self.line).abs()
    }

    /// The page with the line's ink on it at the page's pixel `x`, `y`, where it is `under` without; see [`Mix::laid_at`]. Outside
    /// the part it was measured on the paper is as at its edge.
    pub(super) fn laid(&self, [x, y]: [usize; 2], under: [f32; 3], taken: [f32; 3]) -> [f32; 3] {
        let [x0, y0, x1, y1] = self.at;
        let inside = (x0..x1).contains(&x) && (y0..y1).contains(&y);
        let i = (y.clamp(y0, y1.max(y0 + 1) - 1) - y0) * (x1 - x0) + x.clamp(x0, x1.max(x0 + 1) - 1) - x0;
        self.laid_at(i, under, taken, inside)
    }

    /// How much of a pixel the lighter ink covers, when it takes `taken` from the paper.
    fn covered(&self, taken: [f32; 3]) -> f32 {
        let square = self.colours.light.iter().map(|v| v * v).sum::<f32>().max(1e-4);
        (self.colours.light.iter().zip(taken).map(|(a, b)| a * b).sum::<f32>() / square).clamp(0.0, 1.1)
    }

    /// What ink that is `dark` on paper takes from it where it covers all of pixel `i`.
    fn whole(&self, i: usize, dark: [f32; 3]) -> [f32; 3] {
        [0, 1, 2].map(|c: usize| (self.paper[i][c] - dark[c]).max(0.05))
    }

    /// How much of each colour of pixel `i` ink that is `dark` on paper covers, when it takes `taken` from that. A colour it hardly
    /// takes anything of says nothing, and goes by the others.
    fn parts(&self, i: usize, dark: [f32; 3], taken: [f32; 3]) -> [f32; 3] {
        let whole = self.whole(i, dark);
        let square = whole.iter().map(|v| v * v).sum::<f32>();
        let all = whole.iter().zip(taken).map(|(a, b)| a * b).sum::<f32>() / square;
        let most = whole.iter().copied().fold(0.0, f32::max);
        [0, 1, 2].map(|c: usize| if whole[c] > 0.4 * most { taken[c] / whole[c] } else { all }.clamp(0.0, 1.1))
    }

    /// The darker ink at pixel `i` that the line's crosses: its colour on paper, and by how much lighter it is there.
    fn other(&self, i: usize) -> Option<([f32; 3], [f32; 3])> {
        self.colours.others.get(usize::from(*self.which.get(i)?).checked_sub(1)?).copied()
    }

    /// The darker ink that looks most like what takes `taken` from the paper of pixel `i`, when that is more than the line's does.
    fn likely(&self, i: usize, taken: [f32; 3]) -> Option<([f32; 3], [f32; 3])> {
        let off = |(dark, _): &([f32; 3], [f32; 3])| 1.0 - hue(self.whole(i, *dark), taken);
        let most = self.colours.others.iter().min_by(|a, b| off(a).total_cmp(&off(b)))?;
        (length(taken) > 1.2 * length(self.colours.light)).then_some(*most)
    }

    /// What the darker ink looks like at pixel `i` where the page without it is `under`.
    fn dark_on(&self, i: usize, under: [f32; 3]) -> [f32; 3] {
        let covered = self.covered(sub(self.paper[i], under));
        [0, 1, 2].map(|c: usize| self.colours.dark[c] + covered * self.colours.veil[c])
    }

    /// The page at pixel `i` with the line's ink on it, which takes `taken` from bare paper, where it is `under` without.
    /// `known`: what is there was looked at; else it is told by its colour.
    fn laid_at(&self, i: usize, under: [f32; 3], taken: [f32; 3], known: bool) -> [f32; 3] {
        let paper = self.paper[i];
        if length(sub(paper, under)) < 0.03 {
            return sub(under, taken);
        }
        if self.colours.own_dark {
            let (parts, dark) = (self.parts(i, self.colours.dark, taken), self.dark_on(i, under));
            return [0, 1, 2].map(|c: usize| under[c] - parts[c] * (under[c] - dark[c]));
        }
        let other = if known { self.other(i) } else { self.likely(i, sub(paper, under)) };
        let Some((dark, veil)) = other else { return sub(under, taken) };
        let (parts, covered) = (self.parts(i, dark, sub(paper, under)), self.covered(taken));
        [0, 1, 2].map(|c: usize| under[c] - taken[c] * (1.0 - parts[c]).max(0.0) + covered * parts[c] * veil[c])
    }

    /// How much of the lighter ink there is at pixel `i`, which is `seen` there and which the darker, the line's, covers `much` of;
    /// and how sure that is, from 0 to 1. Its paper shows it, and a veil does on the darker ink itself.
    fn through(&self, i: usize, seen: [f32; 3], much: f32) -> (f32, f32) {
        let paper = self.paper[i];
        // What all of the lighter ink changes of the pixel, and what this one is off from one without any.
        let changes = [0, 1, 2].map(|c: usize| much * self.colours.veil[c] - (1.0 - much) * self.colours.light[c]);
        let off = [0, 1, 2].map(|c: usize| seen[c] - (1.0 - much) * paper[c] - much * self.colours.dark[c]);
        let dot = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>();
        let square = dot(changes, changes);
        if square < 1e-5 {
            return (0.0, 0.0);
        }
        // Of two colours, how much of the pixel the line's ink covers shows too, more exactly than it was drawn.
        let own = sub(self.colours.dark, paper);
        if hue(own.map(|v| -v), self.colours.light) < HUE {
            let (a, both) = (1.02 * dot(own, own).max(1e-4), dot(own, changes));
            let alone = square - both * both / a;
            if alone < 1e-5 {
                return (0.0, 0.0);
            }
            let there = ((dot(changes, off) - both * dot(own, off) / a) / alone).clamp(0.0, 1.0);
            return (there, ((alone - 4e-4) / (alone + 4e-4)).max(0.0));
        }
        let there = (dot(changes, off) / square).clamp(0.0, 1.0);
        // At its edges it is least known how much of a pixel the line's ink covers.
        let unknown = (0.02 + 0.35 * much * (1.0 - much)).powi(2);
        (there, ((square - unknown) / (square + unknown)).max(0.0))
    }

    /// The page at pixel `i`, which is `seen` there, without the line's ink, which takes `taken` from bare paper.
    fn without(&self, i: usize, seen: [f32; 3], taken: [f32; 3]) -> [f32; 3] {
        let paper = self.paper[i];
        let within = |c: usize, v: f32| v.clamp(0.0, paper[c].max(seen[c]));
        // Each says something of the other: a few rounds are enough.
        if self.colours.own_dark {
            let parts = self.parts(i, self.colours.dark, taken).map(|v| v.min(0.9));
            return (0..3).fold(paper, |under, _| {
                let dark = self.dark_on(i, under);
                [0, 1, 2].map(|c: usize| within(c, (seen[c] - parts[c] * dark[c]) / (1.0 - parts[c])))
            });
        }
        let Some((dark, veil)) = self.other(i) else { return [0, 1, 2].map(|c: usize| within(c, seen[c] + taken[c])) };
        let covered = self.covered(taken);
        (0..4).fold(seen, |under, _| {
            let parts = self.parts(i, dark, sub(paper, under)).map(|v| v.min(1.0));
            [0, 1, 2].map(|c: usize| within(c, seen[c] + taken[c] * (1.0 - parts[c]) - covered * parts[c] * veil[c]))
        })
    }
}

/// The inks around a line: what each takes from the paper, which are the line's, and which others lie over that, or hide it.
struct Inks {
    centres: Vec<[f32; 3]>,
    own: Vec<bool>,
    /// Which of the others each that lies over the line's is: itself, the one it is the edge of, or that of two crossing ones that
    /// is seen.
    over: Vec<Option<usize>>,
    /// Which are what two others look like where they cross.
    crossed: Vec<bool>,
    /// Those that are known to be another row's.
    theirs: Vec<bool>,
    /// There is one ink, but another row in it crosses the line.
    same: bool,
}

/// The two of `centres` that make up ink `k` where they lie on each other, when there are two: how much there is of each says so.
fn crossing(centres: &[[f32; 3]], k: usize, pure: &[bool]) -> Option<[usize; 2]> {
    let dot = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>();
    let both = centres[k];
    let pairs = (0..centres.len()).flat_map(|i| (0..i).map(move |j| [i, j])).filter(|[i, j]| *i != k && *j != k && pure[*i] && pure[*j]);
    let made = |[i, j]: [usize; 2]| {
        let (a, b) = (centres[i], centres[j]);
        let (aa, bb, ab) = (dot(a, a), dot(b, b), dot(a, b));
        // Of two of one colour any third could be made.
        if ab * ab > 0.93 * aa * bb {
            return None;
        }
        let whole = aa * bb - ab * ab;
        let (x, y) = ((dot(a, both) * bb - dot(b, both) * ab) / whole, (dot(b, both) * aa - dot(a, both) * ab) / whole);
        let off = length([0, 1, 2].map(|c: usize| both[c] - x * a[c] - y * b[c])) / length(both).max(1e-3);
        ((0.3..=1.3).contains(&x) && (0.2..=1.3).contains(&y) || (0.2..=1.3).contains(&x) && (0.3..=1.3).contains(&y)).then_some((off, [i, j]))
    };
    pairs.filter_map(made).filter(|(off, _)| *off < 0.12).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, pair)| pair)
}

/// Which ink takes `taken` from the paper: one of its colour, however much of the pixel it covers, and of two of one colour
/// the one that would cover more of it.
fn nearest(centres: &[[f32; 3]], taken: [f32; 3]) -> usize {
    let far = |c: &[f32; 3]| {
        let square = c.iter().map(|v| v * v).sum::<f32>().max(1e-6);
        let share = (c.iter().zip(taken).map(|(a, b)| a * b).sum::<f32>() / square).clamp(0.0, 1.1);
        length(sub(c.map(|v| v * share), taken)) / length(taken).max(1e-3) + 0.15 * (1.0 - share).max(0.0)
    };
    centres.iter().enumerate().min_by(|a, b| far(a.1).total_cmp(&far(b.1))).map_or(0, |(k, _)| k)
}

/// The pixels of `within` whose ink is as strong as any beside them.
fn crests(strength: &[f32], w: usize, within: [usize; 4], least: f32) -> Vec<usize> {
    let h = strength.len() / w.max(1);
    let top = |i: usize| {
        let (x, y) = (i % w, i / w);
        let near = (y.saturating_sub(1)..=(y + 1).min(h - 1)).flat_map(|y| (x.saturating_sub(1)..=(x + 1).min(w - 1)).map(move |x| y * w + x));
        let beaten = near.filter(|n| strength[*n] > strength[i] + 1e-4).count();
        beaten <= 2
    };
    let all = (within[1]..within[3]).flat_map(|y| (within[0]..within[2]).map(move |x| y * w + x));
    all.filter(|i| strength[*i] > least && top(*i)).collect()
}

/// `centres` with those that are one ink, printed a little stronger here and weaker there, put together.
fn merged(centres: Vec<[f32; 3]>) -> Vec<[f32; 3]> {
    let mut all: Vec<(Vec<[f32; 3]>, [f32; 3])> = centres.into_iter().map(|c| (vec![c], c)).collect();
    loop {
        let alike = |a: &[f32; 3], b: &[f32; 3]| length(sub(*a, *b)) < 0.2 * length(*a).max(length(*b));
        let pair = (0..all.len()).flat_map(|i| (0..i).map(move |j| (i, j))).find(|(i, j)| alike(&all[*i].1, &all[*j].1));
        let Some((i, j)) = pair else { return all.into_iter().map(|(_, c)| c).collect() };
        let (more, _) = all.remove(i);
        let (own, centre) = &mut all[j];
        own.extend(more);
        *centre = [0, 1, 2].map(|c: usize| own.iter().map(|o| o[c]).sum::<f32>() / own.len() as f32);
    }
}

/// The inks of `away` (what is missing of the paper) near `line`, whose characters are in `cells` across; `None` when there is
/// but one, or none that is the line's.
fn inks(
    away: &[[f32; 3]],
    strength: &[f32],
    (w, h): (usize, usize),
    (line, cells, (around, ink)): (Box4, &[[f32; 2]], Rows),
    faint: f32,
) -> Option<Inks> {
    let rows: Vec<Tilted> = around.iter().map(|row| row.at).collect();
    let high = line[3] - line[1];
    let zone = grown(line, 0.3 * high, 1.05 * high, w, h);
    // The grain of the paper is no ink, however much of it there is.
    let strongest = percentile((zone[1]..zone[3]).flat_map(|y| strength[y * w + zone[0]..y * w + zone[2]].iter().copied()).collect(), 0.98);
    let marks = crests(strength, w, zone, (1.6 * faint).max(CLEAR).max(0.12 * strongest));
    if marks.len() < 24 {
        return None;
    }
    // As far apart as they can be, but for a few that are of no ink.
    let step = (marks.len() / 6000).max(1);
    let few: Vec<[f32; 3]> = marks.iter().step_by(step).map(|i| away[*i]).collect();
    let mut centres: Vec<[f32; 3]> = Vec::new();
    for _ in 0..INKS {
        let mut far: Vec<(f32, [f32; 3])> = few
            .iter()
            .map(|c| (if centres.is_empty() { length(*c) } else { centres.iter().map(|o| length(sub(*o, *c))).fold(f32::MAX, f32::min) }, *c))
            .collect();
        let at = ((far.len() as f32 * 0.97) as usize).min(far.len() - 1);
        centres.push(far.select_nth_unstable_by(at, |a, b| a.0.total_cmp(&b.0)).1.1);
    }
    for _ in 0..12 {
        let mut sums = vec![([0.0f32; 3], 0.0f32); INKS];
        for c in &few {
            let (sum, n) = &mut sums[nearest(&centres, *c)];
            *sum = [sum[0] + c[0], sum[1] + c[1], sum[2] + c[2]];
            *n += 1.0;
        }
        centres.iter_mut().zip(sums).filter(|(_, (_, n))| *n > 0.0).for_each(|(c, (sum, n))| *c = sum.map(|v| v / n));
    }
    let centres = merged(centres);
    let count = centres.len();
    // The line's own ink is found at most of its characters, and none of it just above and below the line; what crosses the
    // line runs on.
    let middle = 0.5 * (line[1] + line[3]);
    let scores: Vec<f32> = (0..count)
        .map(|k| {
            let mine: Vec<usize> = marks.iter().copied().filter(|i| nearest(&centres, away[*i]) == k).collect();
            let mut rows = vec![0.0f32; h];
            let inside = |x: f32| cells.iter().position(|c| c[0] <= x && x < c[1]);
            let mut found = vec![false; cells.len()];
            for i in &mine {
                let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                if let Some(cell) = inside(x) {
                    rows[i / w] += 1.0;
                    found[cell] |= (y - middle).abs() < 0.45 * high;
                }
            }
            let window = (0.12 * high).max(1.5);
            let dense = |y: f32| {
                let (from, to) = ((y - window).max(0.0) as usize, ((y + window) as usize + 1).min(h));
                rows.get(from..to).map_or(0.0, |r| r.iter().sum::<f32>() / r.len().max(1) as f32)
            };
            let steps = |from: f32, to: f32| (0..=24).map(move |s| middle + high * (from + (to - from) * s as f32 / 24.0));
            let band = steps(-0.35, 0.35).map(dense).fold(0.0, f32::max);
            let gap = |from: f32, to: f32| steps(from, to).map(dense).fold(f32::MAX, f32::min);
            let runs_on = gap(-1.0, -0.35).max(gap(0.35, 1.0)) / band.max(1e-6);
            let covered = found.iter().filter(|f| **f).count() as f32 / found.len().max(1) as f32;
            if band <= 0.0 { 0.0 } else { covered * (1.0 - runs_on).max(0.0) }
        })
        .collect();
    // Ink there is as much of in the rows that cross the line, and don't go through the pixel looked at, is theirs.
    let level = Tilted::level(line.map(f64::from));
    let crosses = |at: &&Tilted| at.along[1].abs() > 0.08 && at.grown(high as f64, high as f64).overlaps(&level);
    let (crossing_rows, others): (Vec<&Tilted>, Vec<&Tilted>) = rows.iter().partition(|at| at.along[1].abs() > 0.08);
    let crossing_rows: Vec<&Tilted> = crossing_rows.into_iter().filter(crosses).collect();
    let mut scores = scores;
    if !crossing_rows.is_empty() {
        #[derive(PartialEq)]
        enum Place {
            Ours,
            Theirs,
            Both,
            Neither,
        }
        let place = |x: f32, y: f32| {
            let p = [f64::from(x), f64::from(y)];
            let crossed = crossing_rows.iter().any(|at| at.contains(p));
            if level.contains(p) {
                return if crossed { Place::Both } else { Place::Ours };
            }
            let ours = (y - middle).abs() < 0.55 * high || others.iter().any(|at| at.grown(0.0, 0.2 * at.size[1]).contains(p));
            if crossed && !ours { Place::Theirs } else { Place::Neither }
        };
        let step = 4usize;
        let mut areas = [0.0f32; 3];
        for (x, y) in (zone[1]..zone[3]).step_by(step).flat_map(|y| (zone[0]..zone[2]).step_by(step).map(move |x| (x, y))) {
            match place(x as f32 + 0.5, y as f32 + 0.5) {
                Place::Ours => areas[0] += (step * step) as f32,
                Place::Theirs => areas[1] += (step * step) as f32,
                Place::Both => areas[2] += (step * step) as f32,
                Place::Neither => {}
            }
        }
        // Around letters far larger than what crosses them there is little of that alone. The line's own ink is found where the
        // others cross it as much as beside them. Around others that says nothing: the dark rims a sharpened picture has around
        // large coloured letters look like the ink of what crosses them.
        let far_larger = crossing_rows.iter().all(|at| at.size[1] < 0.15 * f64::from(high));
        let enough = |area: f32| area > if far_larger { 0.3 } else { 1.0 } * high * high;
        let (inside, most) = if enough(areas[1]) || !far_larger { (false, 0.9) } else { (true, 2.5) };
        if inside {
            areas[1] += areas[2];
        }
        if areas[..2].iter().all(|a| enough(*a)) {
            let mut dense = vec![[0.0f32; 2]; count];
            for i in &marks {
                match place((i % w) as f32 + 0.5, (i / w) as f32 + 0.5) {
                    Place::Ours => dense[nearest(&centres, away[*i])][0] += 1.0 / areas[0],
                    Place::Theirs => dense[nearest(&centres, away[*i])][1] += 1.0 / areas[1],
                    Place::Both if inside => dense[nearest(&centres, away[*i])][1] += 1.0 / areas[1],
                    Place::Both | Place::Neither => {}
                }
            }
            // Rows in one ink that cross say nothing: there has to be another that is the line's.
            let theirs: Vec<bool> = dense.iter().map(|[ours, theirs]| *theirs > most * ours).collect();
            if scores.iter().zip(&theirs).any(|(score, theirs)| !theirs && *score > 0.5) {
                scores.iter_mut().zip(theirs).filter(|(_, theirs)| *theirs).for_each(|(score, _)| *score = 0.0);
            }
        }
    }
    let others = others_inks(around, line);
    let mixed = mixed_up(ink, &others);
    let told = if mixed { whose(&centres, ink, &others) } else { vec![None; count] };
    for (score, told) in scores.iter_mut().zip(&told) {
        match told {
            Some(true) => *score = score.max(0.9),
            Some(false) => *score = 0.0,
            None => {}
        }
    }
    // Where two inks lie on each other there is a third, which is no ink of its own.
    let mut pure = vec![true; count];
    let mut crossings: Vec<Option<[usize; 2]>> = vec![None; count];
    for k in 0..count {
        crossings[k] = crossing(&centres, k, &pure);
        pure[k] = crossings[k].is_none();
    }
    let best = scores.iter().zip(&pure).filter(|(_, pure)| **pure).map(|(s, _)| *s).fold(0.0, f32::max);
    let mut own: Vec<bool> = scores.iter().map(|s| *s >= 0.62 * best).collect();
    // Another ink is seen by itself somewhere. What is only found on the line's own strokes and at their edges is no other.
    // The same goes for the edges of ink that lies over it. So the strongest are looked at first.
    let mut near = vec![0u8; w * h];
    (0..count).filter(|k| !pure[*k]).for_each(|k| own[k] = false);
    let kinds: Vec<usize> = marks.iter().map(|i| nearest(&centres, away[*i])).collect();
    let beside = |near: &mut [u8], of: &dyn Fn(usize) -> bool, whose: u8| {
        for (i, _) in marks.iter().zip(&kinds).filter(|(_, k)| of(**k)) {
            let (x, y) = (i % w, i / w);
            for y in y.saturating_sub(3)..(y + 4).min(h) {
                near[y * w + x.saturating_sub(3)..y * w + (x + 4).min(w)].iter_mut().filter(|v| **v == 0).for_each(|v| *v = whose);
            }
        }
    };
    // Whose edges are around a pixel: the line's ink's, or those of ink `k` that lies over it.
    const OURS: u8 = 1;
    let theirs = |k: usize| k as u8 + 2;
    beside(&mut near, &|k| own[k], OURS);
    let mut order: Vec<usize> = (0..count).filter(|k| pure[*k] && !own[*k]).collect();
    order.sort_by(|a, b| length(centres[*b]).total_cmp(&length(centres[*a])));
    let strongest = (0..count).filter(|k| own[*k]).map(|k| length(centres[k])).fold(0.0, f32::max);
    let mut over: Vec<Option<usize>> = vec![None; count];
    for k in order {
        let mut around = vec![0usize; count + 2];
        marks.iter().zip(&kinds).filter(|(_, own)| **own == k).for_each(|(i, _)| around[usize::from(near[*i])] += 1);
        let (alone, all) = (around[0], around.iter().sum::<usize>());
        if alone < 12 || alone * 4 < all {
            match (0..count).filter(|j| around[j + 2] > around[usize::from(OURS)]).max_by_key(|j| around[j + 2]) {
                Some(of) => over[k] = over[of],
                None => own[k] = true,
            }
        } else {
            over[k] = (length(centres[k]) > 1.12 * strongest).then_some(k);
            beside(&mut near, &|other| other == k, theirs(k));
        }
    }
    // Of two that cross, the darker one is what is seen.
    for (k, [i, j]) in crossings.iter().enumerate().filter_map(|(k, pair)| Some((k, (*pair)?))) {
        let darker = if length(centres[i]) > length(centres[j]) { i } else { j };
        (own[k], over[k]) = (own[darker], over[darker]);
    }
    // What the rows are printed in says it more surely than any of that.
    for (k, told) in told.iter().enumerate().filter_map(|(k, told)| Some((k, (*told)?))) {
        let darker = ink.is_some_and(|ink| length(centres[k]) > 1.12 * length(ink.taken));
        (own[k], over[k]) = if told { (true, None) } else { (false, over[k].or(Some(k)).filter(|_| darker)) };
    }
    for k in 0..if mixed { count } else { 0 } {
        if over[k].is_some_and(|of| over[of] != Some(of)) {
            over[k] = Some(k);
        }
    }
    // A row in the same ink that crosses the line is told from it by its letters, once these are known.
    // One that is known to be in another ink isn't that.
    let other = |row: &Beside| mixed && row.ink.zip(ink).is_some_and(|(a, b)| another(a.taken, b.taken));
    let same = !own.contains(&false) && around.iter().any(|row| row.at.along[1].abs() > 0.08 && row.at.overlaps(&level) && !other(row));
    (best > 0.35 && (same || own.contains(&false))).then_some(Inks {
        own,
        over,
        centres,
        same,
        crossed: crossings.iter().map(Option::is_some).collect(),
        theirs: told.iter().map(|told| *told == Some(false)).collect(),
    })
}

/// The rows around a line, and what the line's own ink takes from the paper, as far as that is known.
type Rows<'a> = (&'a [Beside], Option<Ink>);

/// Whether two rows, whose inks take `a` and `b` from the paper, are in different ones.
pub(super) fn another(a: [f32; 3], b: [f32; 3]) -> bool {
    length(sub(a, b)) > 0.3 * length(a).max(length(b))
}

/// The inks of the rows around that reach into the line at `line`.
fn others_inks(around: &[Beside], line: Box4) -> Vec<Ink> {
    let high = f64::from(line[3] - line[1]);
    let (inside, near) = (Tilted::level(line.map(f64::from)).grown(0.0, -0.12 * high), 0.3 * high);
    let reaches = |row: &&Beside| if row.at.along[1].abs() > 0.08 { row.at.grown(near, near) } else { row.at }.overlaps(&inside);
    around.iter().filter(reaches).filter_map(|row| row.ink).collect()
}

/// Ink of the same colour is at least as alike as this ([`hue`]).
pub(super) const SAME: f32 = 0.975;
/// How much darker than a line's ink one is that can't be the line's.
const FAR_DARKER: f32 = 1.8;

/// Whether each of the inks `centres` is the line's, whose own is `own`, or one of the rows' around it, `others`. `None` for one that
/// is like neither, and for all when none of these is another ink than the line's.
fn whose(centres: &[[f32; 3]], own: Option<Ink>, others: &[Ink]) -> Vec<Option<bool>> {
    let apart = |a: [f32; 3], b: [f32; 3]| length(sub(a, b));
    let Some(Ink { taken: own, .. }) = own else { return vec![None; centres.len()] };
    let others: Vec<Ink> = others.iter().copied().filter(|other| another(own, other.taken)).collect();
    let of = |c: &[f32; 3]| {
        let Ink { taken: theirs, most } = others.iter().copied().min_by(|a, b| apart(a.taken, *c).total_cmp(&apart(b.taken, *c)))?;
        if length(*c) > FAR_DARKER * length(own) && length(theirs) > length(own) {
            return Some(false);
        }
        let ours = apart(own, *c) < apart(theirs, *c);
        // The soft edges of small letters are darker than a pale mark is anywhere.
        if !ours && length(theirs) < length(own) && length(*c) > 1.15 * most {
            return None;
        }
        // The faintest is of no sure colour.
        let like = if ours { own } else { theirs };
        (c.iter().sum::<f32>() > 0.0 && (length(*c) < 0.25 || hue(*c, like) > SAME)).then_some(ours)
    };
    centres.iter().map(of).collect()
}

/// `core` and the soft edge around it, as far as the ink gets fainter, and no further than `reach` pixels; and what hangs
/// on it by most of its rim, as the thinnest strokes of a letter do.
/// `barred` pixels don't hang on it: their ink is of another colour.
fn with_rim(core: &[bool], strength: &[f32], w: usize, faint: f32, (reach, small): (usize, usize), barred: &[bool]) -> Vec<bool> {
    let h = core.len() / w.max(1);
    let beside = |i: usize| {
        let (x, y) = (i % w, i / w);
        [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)].into_iter().flatten()
    };
    let mut out = core.to_vec();
    let mut edge: Vec<usize> = (0..core.len()).filter(|i| core[*i]).collect();
    for step in 0..reach {
        let mut next = Vec::new();
        for i in edge {
            for n in beside(i) {
                // The two pixels right beside it are always its edge.
                if !out[n] && (step < 2 || (strength[n] > faint && strength[n] < 0.86 * strength[i])) {
                    out[n] = true;
                    next.push(n);
                }
            }
        }
        edge = next;
    }
    let mut seen = out.clone();
    for start in 0..core.len() {
        if seen[start] || strength[start] <= faint || small == 0 || barred[start] {
            continue;
        }
        let mut part = vec![start];
        seen[start] = true;
        let (mut next, mut rim, mut held) = (0, 0usize, 0usize);
        while let Some(&i) = part.get(next) {
            next += 1;
            for n in beside(i) {
                if out[n] {
                    (rim, held) = (rim + 1, held + 1);
                } else if strength[n] <= faint || barred[n] {
                    rim += 1;
                } else if !seen[n] {
                    seen[n] = true;
                    part.push(n);
                }
            }
        }
        if part.len() <= small && held * 3 > rim {
            part.into_iter().for_each(|i| out[i] = true);
        }
    }
    out
}

/// The pixels within `by` of one that is `set`, across and down.
fn spread(set: &[bool], w: usize, by: usize) -> Vec<bool> {
    let h = set.len() / w.max(1);
    let along = |set: &[bool], count: usize, len: usize, at: &dyn Fn(usize, usize) -> usize| {
        let mut out = vec![false; set.len()];
        for line in 0..count {
            let mut last = None;
            for i in 0..len + by {
                if i < len && set[at(line, i)] {
                    last = Some(i);
                }
                // The pixel `by` back is reached from here on as well as from before.
                if let Some(k) = i.checked_sub(by).filter(|_| last.is_some_and(|last| last + 2 * by >= i)) {
                    out[at(line, k)] = true;
                }
            }
        }
        out
    };
    let across = along(set, h, w, &|y, x| y * w + x);
    along(&across, w, h, &|x, y| y * w + x)
}

/// How far each pixel is from one that is `set`, as long as that is less than `most`.
fn distance(set: &[bool], w: usize, most: usize) -> Vec<f32> {
    let (h, most) = (set.len() / w.max(1), most as f32);
    let mut out: Vec<f32> = set.iter().map(|set| if *set { 0.0 } else { most }).collect();
    let slant = std::f32::consts::SQRT_2;
    for i in 0..out.len() {
        let (x, y) = (i % w, i / w);
        let (left, right, above) = (x > 0, x + 1 < w, y > 0);
        let near = [left.then(|| (i - 1, 1.0)), above.then(|| (i - w, 1.0)), (left && above).then(|| (i - w - 1, slant))];
        let near = near.into_iter().chain([(right && above).then(|| (i - w + 1, slant))]).flatten();
        out[i] = near.map(|(n, far)| out[n] + far).fold(out[i], f32::min);
    }
    for i in (0..out.len()).rev() {
        let (x, y) = (i % w, i / w);
        let (left, right, below) = (x > 0, x + 1 < w, y + 1 < h);
        let near = [right.then(|| (i + 1, 1.0)), below.then(|| (i + w, 1.0)), (right && below).then(|| (i + w + 1, slant))];
        let near = near.into_iter().chain([(left && below).then(|| (i + w - 1, slant))]).flatten();
        out[i] = near.map(|(n, far)| out[n] + far).fold(out[i], f32::min);
    }
    out
}

/// How much of a pixel ink covers that is `far` from where it covers [`WHOLE`] of one, when its edges are soft by `blur`.
fn edge_at(far: f32, blur: f32) -> f32 {
    // The logistic curve closest to a Gaussian's, with a little room for how the edge lies on the pixels.
    let from_edge = (far - 0.7) / blur.max(0.6) - 0.84;
    1.0 / (1.0 + (1.7 * from_edge).exp())
}

/// The pixels that are `set`, by what hangs together of them.
pub(super) fn pieces(set: &[bool], w: usize) -> Vec<Vec<usize>> {
    let h = set.len() / w.max(1);
    let mut seen = vec![false; set.len()];
    let mut out = Vec::new();
    for start in 0..set.len() {
        if !set[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        let (mut piece, mut next) = (vec![start], 0);
        while let Some(&i) = piece.get(next) {
            next += 1;
            let (x, y) = (i % w, i / w);
            for n in (y.saturating_sub(1)..(y + 2).min(h)).flat_map(|y| (x.saturating_sub(1)..(x + 2).min(w)).map(move |x| y * w + x)) {
                if set[n] && !seen[n] {
                    seen[n] = true;
                    piece.push(n);
                }
            }
        }
        out.push(piece);
    }
    out
}

/// Smooth `taken` at the pixels `at`: each becomes what is in the middle of the nine around it, so that specks go and edges stay.
fn smooth(taken: &mut [[f32; 3]], w: usize, at: &[usize]) {
    let h = taken.len() / w.max(1);
    let middle = |i: usize| {
        let (x, y) = (i % w, i / w);
        let near = (y.saturating_sub(1)..(y + 2).min(h)).flat_map(|y| (x.saturating_sub(1)..(x + 2).min(w)).map(move |x| y * w + x));
        let mut near: Vec<[f32; 3]> = near.map(|i| taken[i]).collect();
        let k = near.len() / 2;
        *near.select_nth_unstable_by(k, |a, b| (a[0] + a[1] + a[2]).total_cmp(&(b[0] + b[1] + b[2]))).1
    };
    let new: Vec<[f32; 3]> = at.iter().map(|i| middle(*i)).collect();
    at.iter().zip(new).for_each(|(i, v)| taken[*i] = v);
}

/// Fill `taken`, what ink takes from the paper, where it is `hidden` and `wanted`: strokes that end at the hidden part and go
/// on behind it are joined, and there is nothing between others. `strong` is what the ink usually takes, `far` how far across
/// the hidden part can be.
fn go_on(taken: &mut [[f32; 3]], w: usize, hidden: &[bool], wanted: &[usize], strong: f32, far: usize) {
    let h = hidden.len() / w.max(1);
    let seen: &[[f32; 3]] = taken;
    // Which way strokes run where they are seen: the ink's slopes, multiplied.
    let slopes = |i: usize| {
        let (x, y) = (i % w, i / w);
        let mut sum = [0.0f32; 3];
        for y in y.saturating_sub(2)..(y + 3).min(h.saturating_sub(1)) {
            for x in x.saturating_sub(2)..(x + 3).min(w - 1) {
                let i = y * w + x;
                if hidden[i] || hidden[i + 1] || hidden[i + w] {
                    continue;
                }
                let (a, b) = (length(seen[i + 1]) - length(seen[i]), length(seen[i + w]) - length(seen[i]));
                sum = [sum[0] + a * a, sum[1] + b * b, sum[2] + a * b];
            }
        }
        sum
    };
    // How far a stroke seen at `i` runs along `way`, from 0 to 1; one half where there is no telling.
    let along = |i: usize, way: [f32; 2]| {
        let [xx, yy, xy] = slopes(i);
        let all = xx + yy;
        if all < 0.02 * strong * strong {
            return 0.5;
        }
        // The slope across the way against the whole.
        1.0 - (xx * way[0] * way[0] + yy * way[1] * way[1] + 2.0 * xy * way[0] * way[1]) / all
    };
    let ways: Vec<[f32; 2]> = (0..WAYS).map(|k| (std::f32::consts::PI * k as f32 / WAYS as f32).sin_cos()).map(|(s, c)| [c, s]).collect();
    let end = |i: usize, way: [f32; 2]| {
        let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
        let at = |d: f32| {
            let (x, y) = (x + d * way[0], y + d * way[1]);
            (x >= 0.0 && y >= 0.0 && x < w as f32 && y < h as f32).then(|| y as usize * w + x as usize)
        };
        let first = (1..=far).map(|d| d as f32).map_while(|d| Some((d, at(d)?))).find(|(_, i)| !hidden[*i])?;
        let next = at(first.0 + 1.0).filter(|i| !hidden[*i]).unwrap_or(first.1);
        // Between the pixels that are seen: that way a stroke goes on just where it would.
        let between = |d: f32| {
            let (x, y) = (x + d * way[0] - 0.5, y + d * way[1] - 0.5);
            let (fx, fy) = (x - x.floor(), y - y.floor());
            let near = [(0.0, 0.0, (1.0 - fx) * (1.0 - fy)), (1.0, 0.0, fx * (1.0 - fy)), (0.0, 1.0, (1.0 - fx) * fy), (1.0, 1.0, fx * fy)];
            let (mut sum, mut all) = ([0.0f32; 3], 0.0f32);
            for (a, b, share) in near {
                let (x, y) = (x.floor() + a, y.floor() + b);
                if x >= 0.0 && y >= 0.0 && x < w as f32 && y < h as f32 && !hidden[y as usize * w + x as usize] {
                    let colour = seen[y as usize * w + x as usize];
                    (0..3).for_each(|c| sum[c] += share * colour[c]);
                    all += share;
                }
            }
            (all > 1e-3).then(|| sum.map(|v| v / all))
        };
        let ends = [between(first.0).unwrap_or(seen[first.1]), between(first.0 + 1.0).unwrap_or(seen[next])];
        Some((first.0, next, [0, 1, 2].map(|c: usize| 0.5 * (ends[0][c] + ends[1][c]))))
    };
    let fill = |i: usize| {
        let mut found: Vec<(f32, [f32; 3])> = Vec::with_capacity(WAYS);
        for way in &ways {
            let back = way.map(|v| -v);
            let (Some(a), Some(b)) = (end(i, *way), end(i, back)) else { continue };
            let apart = length(sub(a.2, b.2)) / strong;
            let both = (length(a.2).min(length(b.2)) / strong).min(1.0);
            let runs = if both > 0.25 { along(a.1, *way).min(along(b.1, back)) } else { 0.0 };
            let cost = apart + 0.3 * (a.0 + b.0) / far as f32 - 2.0 * both * (runs - 0.35).max(0.0);
            let share = a.0 / (a.0 + b.0);
            found.push((cost, [0, 1, 2].map(|c: usize| a.2[c] * (1.0 - share) + b.2[c] * share)));
        }
        let least = found.iter().map(|(cost, _)| *cost).fold(f32::MAX, f32::min);
        let (mut sum, mut all) = ([0.0f32; 3], 0.0f32);
        for (cost, colour) in found {
            let weight = (-(cost - least) / 0.03).exp();
            (0..3).for_each(|c| sum[c] += weight * colour[c]);
            all += weight;
        }
        if all > 0.0 { sum.map(|v| v / all) } else { [0.0; 3] }
    };
    let threads = super::crew::threads();
    let filled: Vec<[f32; 3]> = std::thread::scope(|scope| {
        let parts: Vec<_> = wanted
            .chunks(wanted.len().div_ceil(threads).max(1))
            .map(|part| scope.spawn(move || part.iter().map(|i| fill(*i)).collect::<Vec<_>>()))
            .collect();
        parts.into_iter().flat_map(|part| part.join().unwrap_or_default()).collect()
    });
    for (i, colour) in wanted.iter().zip(filled) {
        taken[*i] = colour;
    }
}

/// A line and the inks around it, told apart.
pub(super) struct Layers<'a> {
    picture: &'a Picture,
    line: Box4,
    near: [usize; 4],
    faint: f32,
    paper: Arc<Vec<[f32; 3]>>,
    /// What all ink takes from the paper.
    away: Vec<[f32; 3]>,
    /// How the inks look alone doesn't tell them apart ([`mixed_up`]).
    pub(super) mixed: bool,
    /// A worn mark is why.
    pub(super) worn: bool,
    /// Which pixels aren't bare paper, which are the line's own ink, and which are ink that lies over it.
    inked: Vec<bool>,
    own: Vec<bool>,
    over: Vec<bool>,
    /// Which are ink of quite another colour than the line's, and which ink that it lies over.
    hued: Vec<bool>,
    /// The same, and the ink of other rows where these are.
    barred: Vec<bool>,
    lit: Vec<bool>,
    /// The same with what may be a soft edge of the line's.
    any_lit: Vec<bool>,
    /// What the line's ink takes where it covers all of a pixel, and what one that it lies over does; `None` when there is none.
    strong: [f32; 3],
    light: Option<[f32; 3]>,
    /// The same of those that lie over the line's, and which of them each pixel looks to be, counted from 1.
    darks: Vec<[f32; 3]>,
    which: Vec<u8>,
    /// How far from its strokes the soft edge of ink reaches (pixels).
    rim: usize,
    /// The most of each pixel that the line's ink can cover by how far it is from its strokes, where another row is. Empty when no
    /// lighter one crosses it.
    most: Vec<f32>,
    /// What the lighter ink takes where the darker one is over it, when that is seen elsewhere ([`Layers::look_elsewhere`]).
    seen: Vec<Option<[f32; 3]>>,
}

/// Gives what ink that takes so much where it is whole takes from the paper at pixels where other ink is over it, as copies of
/// the same mark show it.
pub(super) type Elsewhere<'a> = &'a dyn Fn(&[usize], [f32; 3]) -> Vec<Option<[f32; 3]>>;

/// What is known of a line's ink when its typeface is: what it takes from bare paper at each pixel and where it covers one
/// whole, and how it goes with the others.
pub(super) struct Drawn<'a> {
    pub taken: Vec<[f32; 3]>,
    pub solid: [f32; 3],
    pub colours: &'a Colours,
}

/// An ink darker than the lighter one of two: its colour on paper; and at each pixel where that one crosses it, how much of the
/// pixel that covers and what is seen there.
struct Dark {
    colour: [f32; 3],
    seen: Vec<(f32, [f32; 3])>,
}

/// What is found of the ink under a line's while it is looked for.
struct Beneath {
    /// What it takes from the paper, and which pixels the line's ink covers.
    under: Vec<[f32; 3]>,
    covers: Vec<bool>,
    /// Where it has to go by what is around; and where it is seen a little, how much there is and how sure that is.
    blind: Vec<bool>,
    half_seen: Vec<(usize, (f32, f32))>,
    /// What is close to a stroke on other ink. Where nothing shows it, it isn't the stroke's.
    edge: Vec<usize>,
}

/// Fewer pixels than this say too little of how two inks look where they cross.
const ENOUGH: usize = 24;

/// By how much each of the `darks` is lighter where the lighter ink crosses it, which takes `light` from `paper`. Each is given by
/// its colour on paper, and by how much of a pixel the lighter one covers and what is seen there. The lighter ink lies over all of
/// them, more or less thick; or it is under them; or it is seen through, as a stamp's is. Which of these it is they say together, as
/// there may be little of one.
fn veils((paper, light): ([f32; 3], [f32; 3]), darks: &[Dark]) -> Vec<[f32; 3]> {
    let dot = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>();
    if darks.iter().map(|dark| dark.seen.len()).sum::<usize>() < ENOUGH {
        return vec![[0.0; 3]; darks.len()];
    }
    // How thick it is: so much of what is under it is gone, and its own colour there instead.
    let thick = darks.iter().flat_map(|Dark { colour: dark, seen }| {
        let gone = sub(paper, *dark);
        seen.iter().map(move |(much, seen)| dot([0, 1, 2].map(|c: usize| (seen[c] - dark[c]) / much + light[c]), gone) / dot(gone, gone).max(1e-3))
    });
    let least = [0, 1, 2].map(|c: usize| light[c] / paper[c].max(0.05)).into_iter().fold(0.0, f32::max);
    let thick = percentile(thick.collect(), 0.4).clamp(least.min(1.0), 1.0);
    let over = |dark: [f32; 3]| [0, 1, 2].map(|c: usize| thick * (paper[c] - dark[c]) - light[c]);
    let through = |dark: [f32; 3]| [0, 1, 2].map(|c: usize| -dark[c] * light[c] / paper[c].max(0.05));
    let off = |veil: &dyn Fn([f32; 3]) -> [f32; 3]| {
        let one = |Dark { colour: dark, seen }: &Dark| {
            let veil = veil(*dark);
            seen.iter().map(|(much, seen)| length([0, 1, 2].map(|c: usize| seen[c] - dark[c] - much * veil[c])).min(0.2)).sum::<f32>()
        };
        darks.iter().map(one).sum::<f32>()
    };
    let ways: [&dyn Fn([f32; 3]) -> [f32; 3]; 3] = [&|_| [0.0; 3], &through, &over];
    let off = ways.map(off);
    // Edges are lighter whatever lies over what: that alone is no veil.
    let best = if off[2] < 0.8 * off[0].min(off[1]) {
        2
    } else if off[1] < 0.95 * off[0] {
        1
    } else {
        0
    };
    darks.iter().map(|dark| ways[best](dark.colour)).collect()
}

/// How much of a pixel each of two inks of different colours covers, when they take `taken` from the paper together, and `a` and
/// `b` where they are whole.
fn shares(taken: [f32; 3], a: [f32; 3], b: [f32; 3]) -> [f32; 2] {
    let dot = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>();
    let (aa, bb, ab) = (dot(a, a).max(1e-4), dot(b, b).max(1e-4), dot(a, b));
    let (ta, tb) = (dot(taken, a), dot(taken, b));
    let whole = (aa * bb - ab * ab).max(1e-4);
    let (x, y) = ((ta * bb - tb * ab) / whole, (tb * aa - ta * ab) / whole);
    match (x > 0.0, y > 0.0) {
        (true, true) => [x, y],
        (_, false) => [(ta / aa).max(0.0), 0.0],
        (false, _) => [0.0, (tb / bb).max(0.0)],
    }
}

/// How alike the colours of two inks are: 1 for one colour, however strong each is.
pub(super) fn hue(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>() / (length(a) * length(b)).max(1e-4)
}

/// Ink that lies over the line's has some pixels at least this dark, as a share of what it usually is.
const DEEP: f32 = 0.6;
/// Inks less alike than this are told apart by their colour in every pixel.
const HUE: f32 = 0.95;
/// Where a line's ink covers more of a pixel than this, what is under it is not to be seen.
const COVERS: f32 = 0.55;
/// Where it covers less than this, what is under it is seen as well as beside it. Where it covers more, that goes by what is
/// beside too, the more so the less can be told ([`Mix::through`]).
const SEEN: f32 = 0.1;
/// From this share of what its ink takes on a pixel is one of a line's darkest, and how many of these together are a stroke.
const WHOLE: f32 = 0.8;
const FIRM: usize = 12;
/// Less than this of a pixel is no ink of the line's, but the noise of a compressed picture, where another colour is.
const BARELY: f32 = 0.08;
/// How far apart two colours are that look the same on a scan.
const ALIKE: f32 = 0.08;
/// How far the light edge around ink of a sharpened picture reaches (pixels).
const HALO: usize = 4;

impl<'a> Layers<'a> {
    /// The inks around the line in `line`, whose characters are in `cells` across. `None` when there is none but its own: then
    /// [`super::pixels::lift`] takes it off.
    /// `rows`: where other rows of text are on the picture, as far as they are known.
    pub(super) fn of(picture: &'a Picture, line: Box4, cells: &[[f32; 2]], (rows, ink): Rows) -> Option<Layers<'a>> {
        let (w, h) = (picture.w, picture.h);
        let high = line[3] - line[1];
        if w < 3 || h < 3 || picture.px.len() != w * h || high < 6.0 || line[2] <= line[0] || cells.is_empty() {
            return None;
        }
        let plane = Paper::of(picture, grown(line, high, 0.8 * high, w, h))?;
        let near = grown(line, 3.0 * high, 1.6 * high, w, h);
        let faint = LEAST.max(OUT_OF_NOISE * plane.noise);
        let inside = |i: usize| (near[0]..near[2]).contains(&(i % w)) && (near[1]..near[3]).contains(&(i / w));
        // The paper, by what is bare of it.
        let inked = super::crew::map(w * h, |i| inside(i) && length(sub(plane.at(i % w, i / w), picture.px[i])) > faint);
        // Close to strong ink the paper of a compressed picture is too light or too dark.
        let inked = spread(&inked, w, 4);
        let owner: Vec<u8> = inked.iter().map(|i| u8::from(*i) * 2).collect();
        let mut paper = paper_under(picture, &plane, &owner, near, high);
        for i in (0..paper.len()).filter(|i| !inside(*i)) {
            paper[i] = plane.at(i % w, i / w);
        }
        let away: Vec<[f32; 3]> = super::crew::map(w * h, |i| sub(paper[i], picture.px[i]));
        let strength: Vec<f32> = super::crew::map(w * h, |i| if inside(i) { length(away[i]) } else { 0.0 });
        let inks = inks(&away, &strength, (w, h), (line, cells, (rows, ink)), faint)?;
        let kind: Vec<Option<usize>> = super::crew::map(w * h, |i| (strength[i] > faint).then(|| nearest(&inks.centres, away[i])));
        let is = |of: &[bool]| kind.iter().map(|k| k.is_some_and(|k| of[k])).collect();
        let strongest = |of: &dyn Fn(usize) -> bool| {
            let all = (0..inks.centres.len()).filter(|k| of(*k)).map(|k| inks.centres[k]);
            all.max_by(|a, b| length(*a).total_cmp(&length(*b)))
        };
        let strong = strongest(&|k| inks.own[k])?;
        let light = if inks.same { Some(strong) } else { strongest(&|k| !inks.own[k] && inks.over[k].is_none()) };
        // The softest edges are of no sure colour: they go with what they are the edge of.
        let clear = |of: &[bool], least: f32| -> Vec<bool> {
            kind.iter().zip(&strength).map(|(k, v)| k.is_some_and(|k| of[k] && *v > least * length(inks.centres[k]))).collect()
        };
        let over: Vec<bool> = inks.over.iter().map(Option::is_some).collect();
        let (mut own, mut over) = (clear(&inks.own, 0.12), clear(&over, 0.3));
        // The strongest of the line's ink can look like the edge of darker ink. That has some ink as dark as it is close by.
        let deep = |i: usize| over[i] && kind[i].and_then(|k| inks.over[k]).is_some_and(|k| strength[i] > DEEP * length(inks.centres[k]));
        let deep: Vec<bool> = (0..w * h).map(deep).collect();
        let near_deep = spread(&deep, w, (0.1 * high).clamp(4.0, 12.0) as usize);
        for (i, (over, own)) in over.iter_mut().zip(&mut own).enumerate().filter(|(i, (over, _))| **over && !near_deep[*i]) {
            (*over, *own) = (false, hue(away[i], strong) > HUE);
        }
        // The dark rims of coloured letters in a sharpened picture look like darker ink, and so do the darkest parts of a worn mark.
        // Ink of another row is as dark as that somewhere near.
        let darkest = |a: &[f32; 3], b: &[f32; 3]| length(*a).total_cmp(&length(*b));
        let known = (0..inks.centres.len()).filter(|k| inks.over[*k].is_some() && inks.theirs[*k]).map(|k| inks.centres[k]).max_by(darkest);
        let own_most = ink.map_or(0.0, |ink| ink.most).max(length(strong));
        if let Some(dark) = known.filter(|dark| own_most > NEARLY_AS_DARK * length(*dark)) {
            let share = |i: usize| if hue(dark, strong) < SAME { shares(away[i], dark, strong)[0] } else { strength[i] / length(dark) };
            let whole: Vec<bool> = (0..w * h).map(|i| over[i] && share(i) > WHOLE).collect();
            let mut firm = vec![false; w * h];
            pieces(&whole, w).into_iter().filter(|piece| piece.len() >= FIRM).flatten().for_each(|i| firm[i] = true);
            let beside = spread(&firm, w, (0.1 * high).clamp(4.0, 12.0) as usize);
            for i in (0..w * h).filter(|i| !beside[*i]) {
                (over[i], own[i]) = (false, own[i] || over[i]);
            }
        }
        // Where the page has no other row, and nothing that is larger than a letter of this one, it is this one's too: a pale mark
        // that was printed, photographed and sharpened has specks as dark as text.
        let around: Vec<Tilted> = rows.iter().map(|row| row.at.grown(0.1 * row.at.size[1], 0.1 * row.at.size[1])).collect();
        let room = 0.15 * high;
        let ours = |i: usize| {
            let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
            x > line[0] - room && x < line[2] + room && y > line[1] - room && y < line[3] + room
        };
        let of_others: Vec<bool> =
            super::crew::map(w * h, |i| over[i] && ours(i) && around.iter().any(|at| at.contains([(i % w) as f64 + 0.5, (i / w) as f64 + 0.5])));
        let here: Vec<bool> = (0..w * h).map(|i| over[i] && ours(i) && !of_others[i]).collect();
        for piece in pieces(&here, w) {
            let (x0, x1) = piece.iter().map(|i| i % w).fold((w, 0), |(a, b), x| (a.min(x), b.max(x)));
            let (y0, y1) = (piece.iter().map(|i| i / w).min().unwrap_or(0), piece.iter().map(|i| i / w).max().unwrap_or(0));
            let long = (x1 - x0).max(y1 - y0) as f32;
            let beside = |i: &usize| {
                let (x, y) = (i % w, i / w);
                (y.saturating_sub(1)..(y + 2).min(h)).flat_map(move |y| (x.saturating_sub(1)..(x + 2).min(w)).map(move |x| y * w + x))
            };
            // A line that goes on beyond the row isn't its, nor is the end of a stroke of another row's letter.
            let goes_on = piece.iter().flat_map(beside).any(|n| over[n] && !ours(n));
            let touches = piece.iter().flat_map(beside).any(|n| of_others[n]);
            if long <= high && !goes_on && !(touches && long < 0.25 * high) {
                for i in piece.into_iter().filter(|i| hue(away[*i], strong) > 0.9) {
                    (over[i], own[i]) = (false, true);
                }
            }
        }
        let hued = inks.centres.iter().zip(&inks.own).zip(&inks.over).map(|((c, own), over)| !own && over.is_none() && hue(*c, strong) < HUE);
        let hued: Vec<bool> = hued.collect();
        let hued = is(&hued);
        // Where another row is, ink of its kind doesn't hang on the line's letters; and what isn't as dark as these, nor right beside
        // something that is, is the other row's too: a worn mark is nearly as dark as text in places.
        let mut theirs: Vec<bool> = is(&inks.theirs);
        let in_theirs = super::crew::map(w * h, |i| inked[i] && around.iter().any(|at| at.contains([(i % w) as f64 + 0.5, (i / w) as f64 + 0.5])));
        let pale = |other: &Ink| length(other.taken) < length(strong) && other.most > NEARLY_AS_DARK * length(strong);
        let worn = ink.is_some() && others_inks(rows, line).iter().any(pale);
        if worn {
            let whole: Vec<bool> = (0..w * h).map(|i| own[i] && strength[i] > WHOLE * length(strong)).collect();
            let mut firm = vec![false; w * h];
            pieces(&whole, w).into_iter().filter(|piece| piece.len() >= FIRM).flatten().for_each(|i| firm[i] = true);
            let beside = spread(&firm, w, (0.06 * high).clamp(3.0, 7.0) as usize);
            let given_back: Vec<usize> = (0..w * h).filter(|i| own[*i] && in_theirs[*i] && !beside[*i]).collect();
            for i in given_back {
                (own[i], theirs[i]) = (false, true);
            }
        }
        let barred: Vec<bool> = (0..w * h).map(|i| hued[i] || (theirs[i] && in_theirs[i])).collect();
        let by_colour = light.is_some_and(|light| hue(light, strong) < HUE);
        let lies_over: Vec<bool> = inks.over.iter().map(Option::is_some).collect();
        let lighter =
            inks.own.iter().zip(&lies_over).zip(&inks.crossed).map(|((own, over), crossed)| inks.same || (!own && !over) || (by_colour && *crossed));
        let lit = clear(&lighter.collect::<Vec<_>>(), 0.4);
        let lit: Vec<bool> = lit.into_iter().zip(&barred).zip(&hued).map(|((lit, barred), hued)| lit || (*barred && !hued)).collect();
        // The soft edges of the line's ink look like a lighter one of its colour.
        let edges = if inks.same || by_colour { vec![false; w * h] } else { spread(&own, w, 3) };
        let any_lit = lit.clone();
        let lit: Vec<bool> = lit.into_iter().zip(edges).map(|(lit, edge)| lit && !edge).collect();
        let themselves: Vec<usize> = (0..inks.centres.len()).filter(|k| inks.over[*k] == Some(*k)).collect();
        let dark = strongest(&|k| themselves.contains(&k));
        let darks: Vec<[f32; 3]> = themselves.iter().map(|k| inks.centres[*k]).collect();
        let place = |k: usize| themselves.iter().position(|own| inks.over[k] == Some(*own)).map_or(0, |at| at as u8 + 1);
        let which = kind.iter().map(|k| k.map_or(0, place)).collect();
        // The edge of ink is as soft as its steepest edges are.
        let whole = dark.map_or(length(strong), length);
        let soft = Field { w, h, v: strength.iter().map(|v| v / whole).collect() };
        let blur = blur_of(&soft);
        let rim = (1.5 + 1.6 * blur).ceil().clamp(3.0, 8.0) as usize;
        // The soft edge of a stroke gets fainter as its blur has it. What is stronger, where another row is, is that one's.
        let whole: Vec<bool> = (0..w * h).map(|i| own[i] && strength[i] > WHOLE * length(strong)).collect();
        let far = if worn { distance(&whole, w, 2 * rim) } else { Vec::new() };
        // Inside a stroke and right beside it there is as much as there is.
        let most = |(far, theirs): (&f32, &bool)| if *theirs && *far > 1.0 { edge_at(*far, blur as f32) + 0.05 } else { f32::MAX };
        let most: Vec<f32> = far.iter().zip(&in_theirs).map(most).collect();
        let (paper, seen) = (Arc::new(paper), vec![None; w * h]);
        Some(Layers {
            picture,
            line,
            near,
            faint,
            paper,
            away,
            mixed: mixed_up(ink, &others_inks(rows, line)),
            worn: super::kinds::worn(ink, &others_inks(rows, line)),
            inked,
            own,
            over,
            which,
            hued,
            barred,
            lit,
            any_lit,
            strong,
            light,
            darks,
            rim,
            most,
            seen,
        })
    }

    /// Look at the other copies of a mark for what the darker ink is over here.
    pub(super) fn look_elsewhere(&mut self, elsewhere: Elsewhere) {
        let (w, h) = (self.picture.w, self.picture.h);
        let high = self.line[3] - self.line[1];
        let part = grown(self.line, high, 0.45 * high, w, h);
        let is_over = self.over.contains(&true);
        let (dark, Some(light)) = (if is_over { &self.over } else { &self.own }, if is_over { Some(self.strong) } else { self.light }) else {
            return;
        };
        let strength: Vec<f32> = self.away.iter().map(|c| length(*c)).collect();
        let under = with_rim(dark, &strength, w, self.faint, (self.rim, (0.12 * high * high) as usize), &vec![false; w * h]);
        let wanted: Vec<usize> = (part[1]..part[3]).flat_map(|y| (part[0]..part[2]).map(move |x| y * w + x)).filter(|i| under[*i]).collect();
        for (i, seen) in wanted.iter().zip(elsewhere(&wanted, light)) {
            self.seen[*i] = seen;
        }
    }

    /// Whether pixel `i` is near enough to the line for its ink to be looked at.
    fn inside(&self, i: usize) -> bool {
        let (w, near) = (self.picture.w, self.near);
        (near[0]..near[2]).contains(&(i % w)) && (near[1]..near[3]).contains(&(i / w))
    }

    /// Where the ink is looked for that nothing shows: the line, and a little around it.
    fn wanted(&self) -> impl Fn(&usize) -> bool + use<> {
        let (w, h) = (self.picture.w, self.picture.h);
        let high = self.line[3] - self.line[1];
        let part = if self.mixed { grown(self.line, 0.6 * high, 0.4 * high, w, h) } else { grown(self.line, high, 0.45 * high, w, h) };
        move |i| (part[0]..part[2]).contains(&(i % w)) && (part[1]..part[3]).contains(&(i / w))
    }

    /// `taken`, when it is more than paper is off.
    fn gate(&self, taken: [f32; 3]) -> [f32; 3] {
        if length(taken) > self.faint { taken } else { [0.0; 3] }
    }

    /// Take the line's ink off the page. With `drawn`, what is known of its typeface says how much of each pixel is the line's.
    pub(super) fn split(&self, drawn: Option<Drawn>) -> Option<(Lifted, Mix)> {
        let Layers { picture, line, faint, ref paper, ref away, .. } = *self;
        let (w, h) = (picture.w, picture.h);
        let drawn = drawn.as_ref();
        let strength: Vec<f32> = super::crew::map(w * h, |i| if self.inside(i) { length(away[i]) } else { 0.0 });
        // First what lies over the line's ink, or hides it, is taken off.
        let is_over = self.over.contains(&true);
        let not_theirs: Vec<bool> = self.own.iter().zip(&self.hued).map(|(own, hued)| *own || *hued).collect();
        let hidden = if is_over { with_rim(&self.over, &strength, w, faint, (self.rim, 200), &not_theirs) } else { vec![false; w * h] };
        let which = Arc::new(self.which_dark(&hidden, drawn.map(|drawn| &drawn.taken[..])));
        let left = if is_over { self.uncovered(&hidden, &which, drawn) } else { away.clone() };
        // Then what lies under it is put in its place. What the line's ink looks like is known better from what was drawn than from
        // the few pixels it covers whole.
        let given = drawn.map(|drawn| {
            let colours = if is_over { drawn.colours.clone() } else { drawn.colours.with_dark(self.middle(), drawn.solid) };
            (drawn, Mix { colours, paper: paper.clone(), which: which.clone(), at: [0, 0, w, h], line: 0.0 })
        });
        let (under, covers) = match self.light {
            Some(light) => self.beneath(&left, &hidden, light, given.as_ref()),
            None => (vec![[0.0f32; 3]; w * h], vec![false; w * h]),
        };
        let mix = self.mixed(&left, &under, &which, given.as_ref());
        // The line's ink, as it would be on bare paper.
        let beneath: Vec<[f32; 3]> = under.iter().zip(mix.paper.iter()).map(|(u, p)| sub(*p, *u)).collect();
        let bare_ink = |i: usize| {
            let all = sub(left[i], under[i]);
            if !self.inside(i) || !covers[i] {
                return if self.inside(i) { all } else { [0.0; 3] };
            }
            if length(under[i]) < 0.03 {
                return all;
            }
            // What the line's ink takes here where it is whole, and what it takes from bare paper.
            let (dark, whole) = (if is_over { mix.colours.dark } else { mix.dark_on(i, beneath[i]) }, mix.whole(i, mix.colours.dark));
            let here = [0, 1, 2].map(|c: usize| (beneath[i][c] - dark[c]).max(0.0));
            let square = here.iter().map(|v| v * v).sum::<f32>().max(1e-3);
            let much = (here.iter().zip(all).map(|(a, b)| a * b).sum::<f32>() / square).clamp(0.0, 1.05);
            // A colour the other ink takes most of goes by the others.
            [0, 1, 2].map(|c: usize| if here[c] > 0.5 * whole[c] { (all[c] / here[c]).clamp(0.0, 1.1) } else { much } * whole[c])
        };
        let taken: Vec<[f32; 3]> = super::crew::map(w * h, bare_ink);
        let bare = (0..w * h).filter(|i| self.inside(*i) && !self.inked[*i]).map(|i| sub(picture.px[i], mix.paper[i])).collect();
        let without = |i: usize, taken| mix.without(i, picture.px[i], taken);
        // All of a letter that is known goes, however faint its edge.
        let drawn_on = drawn.map(|drawn| drawn.taken.iter().map(|t| length(*t) > 0.006).collect());
        let soft = (drawn.is_none() && self.mixed).then_some(&covers[..]);
        let lifted =
            lift_crossed(picture, line, Crossed { sure: drawn_on, soft, taken: &taken, under: &beneath, hidden, without: &without, bare, faint })?;
        Some((lifted, mix))
    }

    /// What the line's ink takes from the paper once the darker ink that lies over it, on the pixels `hidden`, is off; `which` of
    /// the darker ones is where.
    fn uncovered(&self, hidden: &[bool], which: &[u8], drawn: Option<&Drawn>) -> Vec<[f32; 3]> {
        let (w, away, wanted) = (self.picture.w, &self.away, self.wanted());
        let high = self.line[3] - self.line[1];
        let mut left: Vec<[f32; 3]> = away.iter().map(|t| self.gate(*t)).collect();
        let mut blind = hidden.to_vec();
        for i in (0..left.len()).filter(|i| hidden[*i]) {
            // Of two colours, what a pixel is where the other one isn't whole says how much of each there is.
            let by_colour = || {
                let dark = self.darks.get(usize::from(which[i]).checked_sub(1)?).filter(|dark| hue(**dark, self.strong) < HUE)?;
                let [other, own] = shares(away[i], *dark, self.strong);
                let beside = if self.mixed { 1.0 - other } else { 1.0 };
                (other < COVERS).then(|| self.strong.map(|v| v * (own / beside).min(1.0)))
            };
            if let Some(taken) = self.seen[i].or(drawn.map(|drawn| drawn.taken[i])).or_else(by_colour) {
                (left[i], blind[i]) = (self.gate(taken), false);
            }
        }
        let holes: Vec<usize> = (0..left.len()).filter(|i| blind[*i]).filter(&wanted).collect();
        go_on(&mut left, w, &blind, &holes, length(self.strong), (1.1 * high) as usize);
        for i in 0..left.len() {
            if !hidden[i] {
                left[i] = away[i];
            } else if wanted(&i) {
                // What is brighter than that has less on it.
                left[i] = [0, 1, 2].map(|c: usize| left[i][c].min(away[i][c].max(0.0) + self.faint));
            } else {
                left[i] = [0.0; 3];
            }
        }
        if drawn.is_none() {
            self.only_seen(&mut left, hidden);
        }
        left
    }

    /// What the lighter ink under the line's, which takes `light` where it is whole, takes from the paper, and which pixels the line's
    /// ink covers. `left` is what both take; `given`, the line as it is drawn and how the inks go together.
    fn beneath(&self, left: &[[f32; 3]], hidden: &[bool], light: [f32; 3], given: Option<&(&Drawn, Mix)>) -> (Vec<[f32; 3]>, Vec<bool>) {
        let (w, wanted) = (self.picture.w, self.wanted());
        let high = self.line[3] - self.line[1];
        let lit = self.lit_near(hidden, light, given.map(|(drawn, _)| *drawn));
        let mut found = Beneath {
            under: left.iter().map(|t| self.gate(*t)).collect(),
            covers: vec![false; left.len()],
            blind: hidden.to_vec(),
            half_seen: Vec::new(),
            edge: Vec::new(),
        };
        match given {
            Some((drawn, mix)) => self.beneath_drawn(&mut found, hidden, &lit, (drawn, mix)),
            None => self.beneath_ink(&mut found, left, hidden, light),
        }
        let Beneath { mut under, mut covers, blind, half_seen, edge } = found;
        let holes: Vec<usize> = (0..left.len()).filter(|i| covers[*i] && blind[*i]).filter(&wanted).collect();
        go_on(&mut under, w, &blind, &holes, length(light), (1.1 * high) as usize);
        if given.is_none() && self.mixed && hue(light, self.strong) < HUE {
            smooth(&mut under, w, &holes);
            // Its strokes are wider than a hair: what is thinner was drawn from one to the next where there was paper.
            let bare: Vec<bool> = under.iter().map(|under| length(*under) < 0.3 * length(light)).collect();
            let inside: Vec<bool> = spread(&bare, w, 1).into_iter().map(|bare| !bare).collect();
            let wide = spread(&inside, w, 1);
            holes.iter().filter(|i| !bare[**i] && !wide[**i]).for_each(|i| under[*i] = [0.0; 3]);
        }
        edge.into_iter().filter(|i| length(sub(under[*i], left[*i])) < ALIKE).for_each(|i| covers[i] = false);
        for (i, (much, sure)) in half_seen {
            let there = self.gate(light.map(|v| v * much));
            under[i] = [0, 1, 2].map(|c: usize| sure * there[c] + (1.0 - sure) * under[i][c]);
        }
        if given.is_some() {
            let guessed: Vec<usize> = (0..left.len()).filter(|i| covers[*i] && lit[*i] && self.seen[*i].is_none()).filter(&wanted).collect();
            smooth(&mut under, w, &guessed);
            if self.mixed && hue(light, self.strong) < HUE {
                self.only_joined(&mut under, &covers, light);
            }
        }
        for i in 0..left.len() {
            under[i] = if !covers[i] { left[i] } else { [0, 1, 2].map(|c: usize| under[i][c].min(left[i][c].max(0.0) + self.faint)) };
        }
        if given.is_none() {
            for (i, most) in self.most.iter().enumerate().filter(|(i, most)| covers[*i] && !hidden[*i] && **most < 1.0) {
                if length(sub(left[i], under[i])) > most * length(self.strong) + self.faint {
                    under[i] = [0, 1, 2].map(|c: usize| (left[i][c] - most * self.strong[c]).max(0.0));
                }
            }
        }
        (under, covers)
    }

    /// Take from `under`, what the lighter ink takes from the paper under the line's, the pieces that nothing of it seen beside that
    /// joins: the dark rims of coloured letters in a sharpened picture look like some of it, and run all around them.
    fn only_joined(&self, under: &mut [[f32; 3]], covers: &[bool], light: [f32; 3]) {
        let (w, h) = (self.picture.w, self.picture.h);
        let set: Vec<bool> = under.iter().zip(covers).map(|(under, covers)| *covers && length(*under) > self.faint).collect();
        let seen = |i: usize| !covers[i] && self.any_lit[i] && length(self.away[i]) > 0.4 * length(light);
        for piece in pieces(&set, w) {
            let beside = |i: &usize| {
                let (x, y) = (i % w, i / w);
                (y.saturating_sub(1)..(y + 2).min(h)).flat_map(move |y| (x.saturating_sub(1)..(x + 2).min(w)).map(move |x| y * w + x))
            };
            if !piece.iter().flat_map(beside).any(seen) {
                piece.into_iter().for_each(|i| under[i] = [0.0; 3]);
            }
        }
    }

    /// Where the lighter ink, `light`, is seen close by: where nothing of it is near a letter, there is none under it.
    fn lit_near(&self, hidden: &[bool], light: [f32; 3], drawn: Option<&Drawn>) -> Vec<bool> {
        let w = self.picture.w;
        let high = self.line[3] - self.line[1];
        let by_colour = hue(light, self.strong) < HUE;
        let own = |i: usize| !by_colour && drawn.is_some_and(|drawn| length(drawn.taken[i]) > 0.02);
        // Once the line is drawn, what is beside its strokes isn't taken for their edges.
        let seen_lit = if drawn.is_some() { &self.any_lit } else { &self.lit };
        let mut lit: Vec<bool> = (0..hidden.len()).map(|i| seen_lit[i] && !hidden[i] && !own(i)).collect();
        if let Some(drawn) = drawn.filter(|_| !by_colour) {
            // A picture that was sharpened has a rim around coloured letters that looks like other ink. That is nowhere but there.
            let letters: Vec<bool> = drawn.taken.iter().map(|taken| length(*taken) > 0.05).collect();
            let near = spread(&letters, w, 3);
            for piece in pieces(&lit, w) {
                if piece.iter().filter(|i| near[**i]).count() * 20 > 17 * piece.len() {
                    piece.into_iter().for_each(|i| lit[i] = false);
                }
            }
        }
        spread(&lit, w, if by_colour { (0.12 * high).clamp(4.0, 12.0) } else { (0.5 * high).max(9.0) } as usize)
    }

    /// [`Self::beneath`] a line that is drawn: how much of each pixel its ink covers is known.
    fn beneath_drawn(&self, found: &mut Beneath, hidden: &[bool], lit: &[bool], (drawn, mix): (&Drawn, &Mix)) {
        let (px, solid) = (&self.picture.px, length(drawn.solid).max(0.05));
        for i in (0..hidden.len()).filter(|i| !hidden[*i]) {
            let much = length(drawn.taken[i]) / solid;
            found.covers[i] = much > 0.01;
            if let Some(seen) = self.seen[i].filter(|_| much > 0.12) {
                found.under[i] = self.gate(seen);
                continue;
            }
            if found.covers[i] && !lit[i] {
                found.under[i] = [0.0; 3];
                continue;
            }
            found.blind[i] |= much > SEEN;
            if found.blind[i] {
                found.half_seen.push((i, mix.through(i, px[i], much.min(1.0))));
            } else if found.covers[i] {
                let rest = sub(self.paper[i], mix.without(i, px[i], drawn.taken[i]));
                found.under[i] = if length(rest) > self.faint + 0.12 * much { rest } else { [0.0; 3] };
            }
        }
    }

    /// [`Self::beneath`] a line of which only the ink is known.
    fn beneath_ink(&self, found: &mut Beneath, left: &[[f32; 3]], hidden: &[bool], light: [f32; 3]) {
        let high = self.line[3] - self.line[1];
        let strong: Vec<f32> = left.iter().map(|t| length(*t)).collect();
        let mine: Vec<bool> = (0..left.len()).map(|i| if hidden[i] { strong[i] > self.faint } else { self.own[i] }).collect();
        let w = self.picture.w;
        found.covers = with_rim(&mine, &strong, w, self.faint, (self.rim, (0.12 * high * high) as usize), &self.barred);
        let hued = hue(light, self.strong) < HUE;
        let covered: Vec<usize> = (0..left.len()).filter(|i| found.covers[*i]).collect();
        for i in covered {
            // Of two colours each pixel says how much of it the line's ink covers, and what is seen of the other beside that.
            let by_colour = || (hued && !hidden[i]).then(|| shares(left[i], self.strong, light));
            match (self.seen[i], by_colour()) {
                (Some(seen), _) => found.under[i] = self.gate(seen),
                // What the line's ink isn't on stays as it is seen.
                (None, Some([own, _])) if self.mixed && own < BARELY => found.covers[i] = false,
                (None, Some([own, other])) if !self.mixed && own < COVERS => found.under[i] = self.gate(light.map(|v| v * other.min(1.0))),
                _ => found.blind[i] = true,
            }
        }
        if !self.mixed {
            return;
        }
        if hued {
            // On other ink too a sharpened picture has a light edge around strokes. What goes on under them is taken from beyond that.
            let on_it = |i: usize| !hidden[i] && shares(left[i], self.strong, light)[1] > 0.3;
            let near = spread(&found.covers, w, HALO - 1);
            found.edge = (0..left.len()).filter(|i| near[*i] && !found.covers[*i] && on_it(*i)).collect();
            found.edge.iter().for_each(|i| (found.covers[*i], found.blind[*i]) = (true, true));
            let beside = spread(&found.covers, w, 1);
            found.blind.iter_mut().zip(beside).for_each(|(blind, beside)| *blind |= beside);
        }
        // A picture that was sharpened has a light edge around dark ink. It goes with that.
        let lighter = |i: usize| !hidden[i] && left[i].iter().sum::<f32>() < -self.faint;
        let mut edge: Vec<usize> = (0..left.len()).filter(|i| found.covers[*i]).collect();
        for _ in 0..HALO {
            let beside = edge.iter().flat_map(|i| [i.checked_sub(1), Some(i + 1), i.checked_sub(w), Some(i + w)]).flatten();
            let mut next: Vec<usize> = beside.filter(|n| *n < left.len() && !found.covers[*n] && lighter(*n)).collect();
            next.sort_unstable();
            next.dedup();
            next.iter().for_each(|i| (found.covers[*i], found.blind[*i]) = (true, true));
            edge = next;
        }
    }

    /// The colours of the darker inks, and how much lighter each is with the lighter one, by what they take from the paper: the
    /// line's `left`, and `under` it.
    fn mixed(&self, left: &[[f32; 3]], under: &[[f32; 3]], which: &Arc<Vec<u8>>, given: Option<&(&Drawn, Mix)>) -> Mix {
        let (w, h) = (self.picture.w, self.picture.h);
        let is_over = self.over.contains(&true);
        let lighter = |i: usize| if is_over { left[i] } else { under[i] };
        let light = if is_over { self.strong } else { self.light.unwrap_or(self.strong) };
        let middle = self.middle();
        let on_paper = |taken: [f32; 3]| [0, 1, 2].map(|c: usize| (middle[c] - taken[c]).max(0.0));
        let colours = Colours { dark: on_paper(self.strong), light, veil: [0.0; 3], own_dark: !is_over, others: Vec::new() };
        let mut mix = Mix { colours, paper: self.paper.clone(), which: which.clone(), at: [0, 0, w, h], line: 0.0 };
        if is_over {
            let known = |(k, dark): (usize, &[f32; 3])| {
                let of: Vec<bool> = self.over.iter().zip(which.iter()).map(|(over, which)| *over && usize::from(*which) == k + 1).collect();
                self.darker(&mix, &of, &lighter).unwrap_or(Dark { colour: on_paper(*dark), seen: Vec::new() })
            };
            let known: Vec<Dark> = self.darks.iter().enumerate().map(known).collect();
            let veils = veils((middle, light), &known);
            mix.colours.others = known.into_iter().zip(veils).map(|(dark, veil)| (dark.colour, veil)).collect();
            return mix;
        }
        if let Some(known) = self.darker(&mix, &self.own, &lighter) {
            mix.colours.dark = known.colour;
            mix.colours.veil = veils((middle, light), &[known]).pop().unwrap_or_default();
        }
        if let Some((drawn, given)) = given {
            // Thin strokes cover no pixel whole: what they look like on the lighter ink follows from how much they cover.
            let (solid, wanted) = (length(drawn.solid).max(0.05), self.wanted());
            let on_it = |i: usize| {
                let much = length(drawn.taken[i]) / solid;
                if !(0.55..1.1).contains(&much) || !wanted(&i) || mix.covered(under[i]) < 0.8 {
                    return None;
                }
                let (much, seen, paper) = (much.min(1.0), self.picture.px[i], self.paper[i]);
                Some((1.0, [0, 1, 2].map(|c: usize| (seen[c] - (1.0 - much) * (paper[c] - under[i][c])) / much)))
            };
            let known = Dark { colour: given.colours.dark, seen: (0..w * h).filter_map(on_it).collect() };
            if known.seen.len() >= ENOUGH {
                mix.colours.veil = veils((middle, light), &[known]).pop().unwrap_or_default();
            }
            mix.colours.dark = given.colours.dark;
        }
        mix
    }

    /// Take from `left`, what the line's ink takes from the paper, the pieces of which nothing is seen: they are all where other
    /// ink hides it, and there a stroke of that looks a little like one of the line's.
    fn only_seen(&self, left: &mut [[f32; 3]], hidden: &[bool]) {
        let (w, h) = (self.picture.w, self.picture.h);
        let ink = |left: &[[f32; 3]], i: usize| length(left[i]) > self.faint;
        let guessed = |i: usize| hidden[i] && self.seen[i].is_none();
        let set: Vec<bool> = (0..w * h).map(|i| guessed(i) && ink(left, i)).collect();
        for piece in pieces(&set, w) {
            let beside = |i: &usize| {
                let (x, y) = (i % w, i / w);
                (y.saturating_sub(1)..(y + 2).min(h)).flat_map(move |y| (x.saturating_sub(1)..(x + 2).min(w)).map(move |x| y * w + x))
            };
            let seen = piece.iter().flat_map(beside).any(|n| !guessed(n) && (self.own[n] || self.seen[n].is_some()));
            if !seen {
                piece.into_iter().for_each(|i| left[i] = [0.0; 3]);
            }
        }
    }

    /// The paper in the middle of the line.
    fn middle(&self) -> [f32; 3] {
        let [x, y] = [0.5 * (self.line[0] + self.line[2]), 0.5 * (self.line[1] + self.line[3])].map(|v| v.max(0.0) as usize);
        self.paper[y.min(self.picture.h - 1) * self.picture.w + x.min(self.picture.w - 1)]
    }

    /// Which of the inks that lie over the line's is at each of the pixels they hide, `hidden`, counted from 1. Where the line's ink
    /// is, which takes `taken`, a darker one looks another colour: there it is the one its strokes come from.
    fn which_dark(&self, hidden: &[bool], taken: Option<&[[f32; 3]]>) -> Vec<u8> {
        let (w, h) = (self.picture.w, self.picture.h);
        let mut out: Vec<u8> = self.which.iter().zip(&self.over).map(|(which, over)| if *over { *which } else { 0 }).collect();
        if let Some(taken) = taken.filter(|_| self.darks.len() > 1) {
            out.iter_mut().zip(taken).filter(|(_, taken)| length(**taken) > 0.02).for_each(|(which, _)| *which = 0);
        }
        let mut reached: std::collections::VecDeque<usize> = (0..w * h).filter(|i| out[*i] > 0).collect();
        while let Some(i) = reached.pop_front() {
            let (x, y) = (i % w, i / w);
            for n in [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)].into_iter().flatten() {
                if hidden[n] && out[n] == 0 {
                    out[n] = out[i];
                    reached.push_back(n);
                }
            }
        }
        // What nothing comes from is what it looks to be.
        out.iter_mut()
            .zip(&self.which)
            .zip(hidden)
            .filter(|((out, _), hidden)| **hidden && **out == 0)
            .for_each(|((out, which), _)| *out = (*which).max(1));
        out
    }

    /// The colour on paper of ink darker than the lighter one of `mix`, whose pixels are `of`; and where that one takes `lighter`
    /// from the paper how much it covers and what is seen there. `None` when there is too little of it to tell.
    fn darker(&self, mix: &Mix, of: &[bool], lighter: &dyn Fn(usize) -> [f32; 3]) -> Option<Dark> {
        let (w, h, near) = (self.picture.w, self.picture.h, self.near);
        // The middle of its strokes.
        let deep = |i: &usize| {
            let (x, y) = (i % w, i / w);
            x > 0 && y > 0 && x + 1 < w && y + 1 < h && [*i, i - 1, i + 1, i - w, i + w].into_iter().all(|n| of[n])
        };
        let all: Vec<usize> = (near[1]..near[3]).flat_map(|y| (near[0]..near[2]).map(move |x| y * w + x)).filter(deep).collect();
        let (bare, covered): (Vec<usize>, Vec<usize>) = all.iter().partition(|i| mix.covered(lighter(**i)) < 0.15);
        let few = if bare.len() < 12 { &all } else { &bare };
        if few.len() < 12 {
            return None;
        }
        let strongest = percentile(few.iter().map(|i| length(self.away[*i])).collect(), 0.9);
        let solid = |i: &&usize| length(self.away[**i]) > 0.85 * strongest;
        let usual = |c: usize| percentile(few.iter().filter(solid).map(|i| self.picture.px[*i][c]).collect(), 0.5);
        let dark = [0, 1, 2].map(usual);
        let covered = covered.into_iter().map(|i| (mix.covered(lighter(i)), self.picture.px[i])).filter(|(much, _)| *much > 0.6);
        Some(Dark { colour: dark, seen: if bare.len() < 12 { Vec::new() } else { covered.collect() } })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Taken off a page and laid on it again, a line's ink gives the page as it was, over or under another ink, on paper and
    /// where a veil makes black lighter.
    #[test]
    fn ink_taken_off_and_laid_again_gives_the_same_page() {
        let paper = [0.95, 0.94, 0.9];
        for (light, veil) in [([0.2, 0.2, 0.18], [0.0; 3]), ([0.03, 0.27, 0.26], [0.22, 0.02, 0.02]), ([0.1, 0.75, 0.72], [-0.02, -0.06, -0.06])] {
            for own_dark in [true, false] {
                let colours = Colours { dark: [0.1; 3], light, veil, own_dark, others: vec![([0.1; 3], veil)] };
                let mix = Mix { colours, paper: Arc::new(vec![paper]), which: Arc::new(vec![1]), at: [0, 0, 1, 1], line: 0.0 };
                for (own, other) in [(0.3, 0.0), (0.5, 1.0), (0.4, 0.5), (0.1, 0.2)] {
                    let whole = mix.whole(0, mix.colours.dark);
                    let (own_takes, other_takes) = if own_dark { (whole, light) } else { (light, whole) };
                    let taken = own_takes.map(|v| v * own);
                    let under = [0, 1, 2].map(|c: usize| paper[c] - other * other_takes[c]);
                    let page = mix.laid([0, 0], under, taken);
                    let back = mix.without(0, page, taken);
                    let off = length(sub(back, under));
                    assert!(off < 0.03, "{own} over {other}, {own_dark}, {light:?}: {back:?} for {under:?}");
                }
            }
        }
    }

    #[test]
    fn what_two_inks_look_like_where_they_cross_is_no_third_ink() {
        // As a scan has them.
        let (grey, red) = ([0.32, 0.32, 0.32], [0.2, 0.81, 0.79]);
        let both = [0.19, 0.47, 0.45];
        assert_eq!(crossing(&[grey, red, both], 2, &[true; 3]), Some([1, 0]));
        assert_eq!(crossing(&[grey, red, [0.7, 0.2, 0.1]], 2, &[true; 3]), None, "blue isn't made of grey and red");
        let greys = [[0.8; 3], [0.2; 3], [0.5; 3]];
        assert_eq!(crossing(&greys, 2, &[true; 3]), None, "of one colour any shade could be");
    }

    #[test]
    fn shades_of_one_ink_are_one_and_inks_apart_stay_so() {
        let found = merged(vec![[0.82, 0.7, 0.37], [0.72, 0.62, 0.32], [0.2, 0.17, 0.09], [0.84, 0.72, 0.38]]);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found.iter().any(|c| (c[0] - 0.793).abs() < 0.01), "{found:?}");
    }

    #[test]
    fn an_edge_gets_fainter_the_further_from_a_stroke_it_is() {
        let mut set = vec![false; 21 * 21];
        set[10 * 21 + 10] = true;
        let far = distance(&set, 21, 8);
        for (at, wanted) in [(10 * 21 + 14, 4.0), (6 * 21 + 10, 4.0), (13 * 21 + 13, 3.0 * std::f32::consts::SQRT_2), (0, 8.0)] {
            assert!((far[at] - wanted).abs() < 1e-3, "{} for {wanted}", far[at]);
        }
        let falls: Vec<f32> = (0..7).map(|k| edge_at(k as f32, 1.2)).collect();
        assert!(falls.windows(2).all(|pair| pair[0] > pair[1]) && falls[0] > WHOLE && falls[6] < 0.02, "{falls:?}");
    }

    #[test]
    fn spreading_reaches_as_far_every_way() {
        let (w, h) = (11, 9);
        let mut set = vec![false; w * h];
        set[4 * w + 5] = true;
        let wide = spread(&set, w, 3);
        for (i, wide) in wide.into_iter().enumerate() {
            let (x, y) = (i % w, i / w);
            assert_eq!(wide, x.abs_diff(5) <= 3 && y.abs_diff(4) <= 3, "{x}, {y}");
        }
    }

    /// A coloured mark is seen on the thin strokes and edges of black letters just as much as it is there, also when these cover a
    /// little more or less of a pixel than they were drawn to.
    #[test]
    fn a_coloured_mark_is_seen_through_the_edges_of_black_letters() {
        let paper = [0.92f32, 0.9, 0.88];
        let colours = Colours { dark: [0.1; 3], light: [0.1, 0.7, 0.68], veil: [0.03, 0.0, 0.0], own_dark: true, others: Vec::new() };
        let mix = Mix { colours: colours.clone(), paper: Arc::new(vec![paper]), which: Arc::new(vec![0]), at: [0, 0, 1, 1], line: 0.0 };
        for (covers, drawn) in [(0.3, 0.2), (0.3, 0.4), (0.6, 0.5), (0.6, 0.68), (0.15, 0.2)] {
            for wanted in [0.0, 0.5, 1.0] {
                let under = [0, 1, 2].map(|c: usize| paper[c] - wanted * colours.light[c]);
                let seen = [0, 1, 2].map(|c: usize| (1.0 - covers) * under[c] + covers * (colours.dark[c] + wanted * colours.veil[c]));
                let (there, sure) = mix.through(0, seen, drawn);
                assert!((there - wanted).abs() < 0.22 && sure > 0.8, "{covers} for {drawn}: {there} for {wanted}, {sure}");
            }
        }
    }

    /// However one ink goes over the others, what they look like there is found from their pixels, and also for one with few of them.
    #[test]
    fn how_inks_cross_is_told_by_all_of_them_together() {
        let paper = [0.95f32, 0.94, 0.9];
        let (black, red) = ([0.1f32, 0.1, 0.12], [0.75f32, 0.15, 0.18]);
        let mark = [0.3f32, 0.4, 0.9];
        let over = |under: [f32; 3], much: f32| [0, 1, 2].map(|c: usize| under[c] * (1.0 - 0.34 * much) + mark[c] * 0.34 * much);
        let through = |under: [f32; 3], much: f32| [0, 1, 2].map(|c: usize| under[c] * (1.0 - 0.6 * much * (1.0 - mark[c])));
        let under = |under: [f32; 3], _: f32| under;
        for (name, cross, on_paper) in [
            ("over", &over as &dyn Fn([f32; 3], f32) -> [f32; 3], over(paper, 1.0)),
            ("through", &through, through(paper, 1.0)),
            ("under", &under, over(paper, 1.0)),
        ] {
            let seen = |dark: [f32; 3], count: usize| -> Vec<(f32, [f32; 3])> {
                let much = |k: usize| 0.7 + 0.3 * (k % 7) as f32 / 6.0;
                (0..count).map(|k| (much(k), cross(dark, much(k)).map(|v| v + 0.01 * ((k * 5 % 11) as f32 / 5.0 - 1.0)))).collect()
            };
            let found =
                veils((paper, sub(paper, on_paper)), &[Dark { colour: black, seen: seen(black, 80) }, Dark { colour: red, seen: seen(red, 5) }]);
            for (dark, veil) in [black, red].into_iter().zip(found) {
                let wanted = sub(cross(dark, 1.0), dark);
                assert!(length(sub(veil, wanted)) < 0.04, "{name}: {veil:?} for {wanted:?}");
            }
        }
    }

    /// A stroke that goes on under a bar is joined through it, along its own way, and paper stays paper.
    #[test]
    fn a_stroke_goes_on_under_what_hides_it() {
        let (w, h) = (80, 60);
        let stroke = |x: f32, y: f32| (3.0 - (y - 12.0 - 0.6 * x).abs()).clamp(0.0, 1.0) * 0.3;
        let at = |i: usize| ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
        let whole: Vec<[f32; 3]> = (0..w * h).map(at).map(|(x, y)| [stroke(x, y); 3]).collect();
        let hidden: Vec<bool> = (0..w * h).map(at).map(|(x, _)| (36.0..44.0).contains(&x)).collect();
        let mut taken: Vec<[f32; 3]> = whole.iter().zip(&hidden).map(|(t, hidden)| if *hidden { [0.0; 3] } else { *t }).collect();
        let wanted: Vec<usize> = (0..w * h).filter(|i| hidden[*i] && (8..h - 8).contains(&(i / w))).collect();
        go_on(&mut taken, w, &hidden, &wanted, length([0.3; 3]), 30);
        let off: f32 = wanted.iter().map(|i| (taken[*i][0] - whole[*i][0]).abs()).sum();
        let all: f32 = wanted.iter().map(|i| whole[*i][0]).sum();
        assert!(off < 0.2 * all, "{off} off of {all}");
    }
}
