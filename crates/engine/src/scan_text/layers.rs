//! A page is paper with layers of ink on it: a watermark, the text, a seal. Where they cross, the ink of the line that is
//! read is told from the others' by its strength and colour and by standing in a row where they run on; and what the others
//! have under it, or it under them, is put together from what is seen beside it.

use super::pixels::{Box4, Crossed, Lifted, Paper, Picture, grown, length, lift_crossed, paper_under, percentile, sub};

/// How many inks are told apart.
const INKS: usize = 3;
/// The least a mark takes from the paper to be ink (as [`length`] measures it), and by how much it has to stand out of the
/// paper's own noise.
const LEAST: f32 = 0.035;
const OUT_OF_NOISE: f32 = 3.5;
/// What the strokes of a line's or a mark's ink take at least.
const CLEAR: f32 = 0.07;
/// The directions looked along for what goes on under other ink.
const WAYS: usize = 16;

/// How ink that is lifted or laid goes with what is under or over it. A page's colour is its paper's, less what each ink takes;
/// where two inks lie on each other the lighter takes less than on paper, as the darker one hides it.
#[derive(Clone, Debug)]
pub(super) struct Mix {
    /// The paper at every pixel.
    paper: Vec<[f32; 3]>,
    /// The colour of the darker of the inks on paper.
    dark: [f32; 3],
    /// By how much it is lighter under the other, as a share of what that takes from the paper: a veil laid over the page
    /// makes black grey.
    veil: [f32; 3],
}

impl Mix {
    /// How much of what an ink takes from the paper it takes at pixel `i`, where the page without it is `under`.
    pub(super) fn share(&self, i: usize, under: [f32; 3]) -> [f32; 3] {
        let paper = self.paper[i];
        if length(sub(paper, under)) < 0.03 {
            return [1.0; 3];
        }
        [0, 1, 2].map(|c: usize| {
            let whole = (paper[c] - self.dark[c]).max(0.05);
            ((under[c] - self.dark[c] - self.veil[c] * (paper[c] - under[c])) / whole).clamp(-1.0, 1.0)
        })
    }

    /// The page at pixel `i`, which is `seen` there, without an ink that takes `taken` from the paper.
    fn without(&self, i: usize, seen: [f32; 3], taken: [f32; 3]) -> [f32; 3] {
        let paper = self.paper[i];
        [0, 1, 2].map(|c: usize| {
            let share = (taken[c] / (paper[c] - self.dark[c]).max(0.05)).clamp(0.0, 0.9);
            let less = share * (1.0 + self.veil[c]);
            ((seen[c] - share * (self.dark[c] + self.veil[c] * paper[c])) / (1.0 - less).max(0.1)).clamp(0.0, paper[c].max(seen[c]))
        })
    }
}

/// The inks around a line, and which of them are the line's.
struct Inks {
    centres: Vec<[f32; 3]>,
    own: Vec<bool>,
}

impl Inks {
    fn nearest(&self, taken: [f32; 3]) -> usize {
        nearest(&self.centres, taken)
    }

    /// Whether ink `k` is another one that is stronger than the line's.
    fn over(&self, k: usize) -> bool {
        let own = self.centres.iter().zip(&self.own).filter(|(_, own)| **own).map(|(c, _)| length(*c)).fold(0.0, f32::max);
        !self.own[k] && length(self.centres[k]) > 1.12 * own
    }

    fn has(&self, over: bool) -> bool {
        (0..self.centres.len()).any(|k| !self.own[k] && self.over(k) == over)
    }
}

/// Which ink takes `taken` from the paper: one of its colour, however much of the pixel it covers, and of two of one colour
/// the one that would cover more of it.
fn nearest(centres: &[[f32; 3]], taken: [f32; 3]) -> usize {
    let far = |c: &[f32; 3]| {
        let square = c.iter().map(|v| v * v).sum::<f32>().max(1e-6);
        let share = (c.iter().zip(taken).map(|(a, b)| a * b).sum::<f32>() / square).clamp(0.0, 1.1);
        length(sub(c.map(|v| v * share), taken)) + 0.15 * (1.0 - share).max(0.0) * square.sqrt()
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

/// The inks of `away` (what is missing of the paper) near `line`, whose characters are in `cells` across; `None` when there is
/// but one, or none that is the line's.
fn inks(away: &[[f32; 3]], strength: &[f32], (w, h): (usize, usize), line: Box4, cells: &[[f32; 2]], faint: f32) -> Option<Inks> {
    let high = line[3] - line[1];
    let zone = grown(line, 0.3 * high, 1.05 * high, w, h);
    // The grain of the paper is no ink, however much of it there is.
    let marks = crests(strength, w, zone, (1.6 * faint).max(CLEAR));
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
    // The line's own ink is found at most of its characters, and none of it just above and below the line; what crosses the
    // line runs on.
    let middle = 0.5 * (line[1] + line[3]);
    let scores: Vec<f32> = (0..INKS)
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
    let best = scores.iter().copied().fold(0.0, f32::max);
    if std::env::var_os("HALOPDF_LAYERS").is_some() {
        eprintln!("inks {centres:.2?} scores {scores:.2?} faint {faint:.3}");
    }
    let own: Vec<bool> = scores.iter().map(|s| *s >= 0.62 * best).collect();
    (best > 0.35 && own.contains(&false)).then_some(Inks { own, centres })
}

/// `core` and the soft edge around it, as far as the ink gets fainter, and no further than `reach` pixels; and what hangs
/// on it by most of its rim, as the thinnest strokes of a letter do.
fn with_rim(core: &[bool], strength: &[f32], w: usize, faint: f32, reach: usize, small: usize) -> Vec<bool> {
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
        if seen[start] || strength[start] <= faint {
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
                } else if strength[n] <= faint {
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
        let colour = [0, 1, 2].map(|c: usize| 0.5 * (seen[first.1][c] + seen[next][c]));
        Some((first.0, next, colour))
    };
    let fill = |i: usize| {
        let mut found: Vec<(f32, [f32; 3])> = Vec::with_capacity(WAYS);
        for way in &ways {
            let back = way.map(|v| -v);
            let (Some(a), Some(b)) = (end(i, *way), end(i, back)) else { continue };
            let apart = length(sub(a.2, b.2)) / strong;
            let both = (length(a.2).min(length(b.2)) / strong).min(1.0);
            let runs = if both > 0.25 { along(a.1, *way).min(along(b.1, back)) } else { 0.0 };
            let cost = apart + 0.35 * (a.0 + b.0) / far as f32 * 2.0 - 0.9 * both * (runs - 0.35).max(0.0);
            let share = a.0 / (a.0 + b.0);
            found.push((cost, [0, 1, 2].map(|c: usize| a.2[c] * (1.0 - share) + b.2[c] * share)));
        }
        let least = found.iter().map(|(cost, _)| *cost).fold(f32::MAX, f32::min);
        let (mut sum, mut all) = ([0.0f32; 3], 0.0f32);
        for (cost, colour) in found {
            let weight = (-(cost - least) / 0.06).exp();
            (0..3).for_each(|c| sum[c] += weight * colour[c]);
            all += weight;
        }
        if all > 0.0 { sum.map(|v| v / all) } else { [0.0; 3] }
    };
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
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

/// A row's ink told from what crosses it, and how the two mix.
pub(super) struct Split {
    pub lifted: Lifted,
    pub mix: Mix,
}

/// Take the ink of the line in `line` off `picture`, whose characters are in `cells` across, when other ink crosses it or its
/// own is very light. `None` when there is only its own, and [`super::pixels::lift`] does it.
pub(super) fn split(picture: &Picture, line: Box4, cells: &[[f32; 2]]) -> Option<Split> {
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
    let rough: Vec<f32> = picture.px.iter().enumerate().map(|(i, c)| if inside(i) { length(sub(plane.at(i % w, i / w), *c)) } else { 0.0 }).collect();
    let inked: Vec<bool> = rough.iter().map(|v| *v > faint).collect();
    let inked = with_rim(&inked, &rough, w, f32::MAX, 2, 0);
    let owner: Vec<u8> = inked.iter().map(|i| u8::from(*i) * 2).collect();
    let mut paper = paper_under(picture, &plane, &owner, near, high);
    for i in (0..paper.len()).filter(|i| !inside(*i)) {
        paper[i] = plane.at(i % w, i / w);
    }
    let away: Vec<[f32; 3]> = picture.px.iter().zip(&paper).map(|(c, p)| sub(*p, *c)).collect();
    let strength: Vec<f32> = away.iter().enumerate().map(|(i, c)| if inside(i) { length(*c) } else { 0.0 }).collect();
    let inks = inks(&away, &strength, (w, h), line, cells, faint)?;
    let kind: Vec<Option<usize>> = strength.iter().zip(&away).map(|(v, a)| (*v > faint).then(|| inks.nearest(*a))).collect();
    let reach = (0.12 * high).round().clamp(3.0, 8.0) as usize;
    let small = (0.12 * high * high) as usize;
    // Where the ink is looked for: the line, and a little around it.
    let wanted = grown(line, high, 0.45 * high, w, h);
    let wanted = |i: &usize| (wanted[0]..wanted[2]).contains(&(i % w)) && (wanted[1]..wanted[3]).contains(&(i / w));
    // First what lies over the line's ink, or hides it, is taken off.
    let over: Vec<bool> = kind.iter().map(|k| k.is_some_and(|k| inks.over(k))).collect();
    let own: Vec<bool> = kind.iter().map(|k| k.is_some_and(|k| inks.own[k])).collect();
    let typical = |of: &dyn Fn(usize) -> bool| {
        let strong: Vec<f32> = (0..inks.centres.len()).filter(|k| of(*k)).map(|k| length(inks.centres[k])).collect();
        strong.iter().copied().fold(0.0, f32::max).max(2.0 * faint)
    };
    let hidden = if inks.has(true) { with_rim(&over, &strength, w, faint, reach, small) } else { vec![false; w * h] };
    let gate = |taken: [f32; 3]| if length(taken) > faint { taken } else { [0.0; 3] };
    let mut left = away.clone();
    if inks.has(true) {
        left.iter_mut().for_each(|t| *t = gate(*t));
        let holes: Vec<usize> = (0..w * h).filter(|i| hidden[*i]).filter(wanted).collect();
        go_on(&mut left, w, &hidden, &holes, typical(&|k| !inks.over(k)), (1.1 * high) as usize);
        for i in 0..w * h {
            if !hidden[i] {
                left[i] = away[i];
            } else if wanted(&i) {
                // What is brighter than that has less on it.
                left[i] = [0, 1, 2].map(|c: usize| left[i][c].min(away[i][c].max(0.0) + faint));
            } else {
                left[i] = [0.0; 3];
            }
        }
    }
    // Then what lies under it is put in its place.
    let light = inks.has(false);
    let strong: Vec<f32> = left.iter().map(|t| length(*t)).collect();
    let mine: Vec<bool> = (0..w * h).map(|i| if hidden[i] { strong[i] > faint } else { own[i] }).collect();
    let covers = with_rim(&mine, &strong, w, faint, reach, small);
    let mut under = vec![[0.0f32; 3]; w * h];
    if light {
        under = left.iter().map(|t| gate(*t)).collect();
        let holes: Vec<usize> = (0..w * h).filter(|i| covers[*i]).filter(wanted).collect();
        let blind: Vec<bool> = covers.iter().zip(&hidden).map(|(a, b)| *a || *b).collect();
        go_on(&mut under, w, &blind, &holes, typical(&|k| !inks.own[k] && !inks.over(k)), (1.1 * high) as usize);
        for i in 0..w * h {
            under[i] = if !covers[i] { left[i] } else { [0, 1, 2].map(|c: usize| under[i][c].min(left[i][c].max(0.0) + faint)) };
        }
    }
    let colour = |of: &[bool], from: &dyn Fn(usize) -> bool| -> Option<([f32; 3], Vec<usize>)> {
        let deep = |i: usize| {
            let (x, y) = (i % w, i / w);
            x > 0 && y > 0 && x + 1 < w && y + 1 < h && [i, i - 1, i + 1, i - w, i + w].into_iter().all(|n| of[n])
        };
        let all: Vec<usize> = (0..w * h).filter(|i| inside(*i) && of[*i] && deep(*i)).collect();
        let bare: Vec<usize> = all.iter().copied().filter(|i| from(*i)).collect();
        let few = if bare.len() < 12 { &all } else { &bare };
        if few.len() < 12 {
            return None;
        }
        let usual = [0, 1, 2].map(|c: usize| percentile(few.iter().map(|i| picture.px[*i][c]).collect(), 0.4));
        Some((usual, all))
    };
    // The darker of the two inks, and how much lighter it is under the other one.
    let (stronger, lighter): (&[bool], &dyn Fn(usize) -> [f32; 3]) = if inks.has(true) { (&over, &|i| left[i]) } else { (&own, &|i| under[i]) };
    let known = |i: usize| length(lighter(i)) <= faint;
    let (dark, all) = colour(stronger, &known).unwrap_or(([0.1; 3], Vec::new()));
    let covered: Vec<usize> = all.into_iter().filter(|i| length(lighter(*i)) > 2.0 * faint).collect();
    let veil = if covered.len() < 30 {
        [0.0; 3]
    } else {
        [0, 1, 2].map(|c: usize| {
            let (both, square) = covered.iter().fold((0.0, 0.0), |(both, square), i| {
                let takes = lighter(*i)[c];
                (both + takes * (picture.px[*i][c] - dark[c]), square + takes * takes)
            });
            let slope = if square > 1e-3 { both / square } else { 0.0 };
            if slope > 0.08 { slope.min(2.0) } else { 0.0 }
        })
    };
    let mix = Mix { paper, dark, veil };
    // The line's ink, as it would be on bare paper.
    let beneath: Vec<[f32; 3]> = under.iter().zip(&mix.paper).map(|(u, p)| sub(*p, *u)).collect();
    let taken: Vec<[f32; 3]> = (0..w * h)
        .map(|i| {
            if !inside(i) {
                return [0.0; 3];
            }
            let all = sub(left[i], under[i]);
            if !light || !covers[i] {
                return all;
            }
            let share = mix.share(i, beneath[i]);
            if share.iter().all(|s| *s > 0.5) {
                return [0, 1, 2].map(|c: usize| all[c] / share[c]);
            }
            // Where the other ink takes most of a colour, the others say how much of the line's there is.
            let whole = [0, 1, 2].map(|c: usize| (mix.paper[i][c] - mix.dark[c]).max(0.05));
            let (sum, weight) = (0..3).fold((0.0, 0.0), |(sum, weight), c| {
                let of = share[c].max(0.0).powi(2);
                (sum + of * all[c] / (share[c].max(0.05) * whole[c]), weight + of)
            });
            let much = (sum / weight.max(1e-3)).clamp(0.0, 1.05);
            whole.map(|v| v * much)
        })
        .collect();
    let bare = (0..w * h).filter(|i| inside(*i) && !inked[*i]).map(|i| sub(picture.px[i], mix.paper[i])).collect();
    let without = |i: usize, taken| mix.without(i, picture.px[i], taken);
    let lifted = lift_crossed(picture, line, Crossed { taken: &taken, under: &beneath, hidden, without: &without, bare, faint })?;
    if std::env::var_os("HALOPDF_LAYERS").is_some() {
        eprintln!("own {:?} dark {:.2?} veil {:.2?} light {light} over {}", inks.own, mix.dark, mix.veil, inks.has(true));
    }
    Some(Split { lifted, mix })
}
