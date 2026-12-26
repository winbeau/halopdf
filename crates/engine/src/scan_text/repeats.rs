//! A mark that is all over a page shows in one place what other ink is over in another. Its copies are found by their text;
//! where exactly each lies beside another is seen from their ink.

use halopdf_geom::Tilted;

use super::layers::hue;
use super::pixels::{length, sub};
use super::sight::{SeenRow, Sight};
use super::slant::cubic;

/// The least characters of a text that is looked for again, and the most copies of it that are looked at.
const LEAST_CHARS: usize = 3;
const COPIES: usize = 5;
/// How far a copy may be from where its text says it is: pixels, and as a share of how high it is.
const ASTRAY: f64 = 4.0;
const ASTRAY_SHARE: f64 = 0.12;
/// About how many points two copies are compared at.
const POINTS: f64 = 700.0;
/// What the grain of paper may look like it takes.
const GRAIN: f32 = 0.05;
/// How far two copies may be apart, as a share of their ink.
const ALIKE: f32 = 0.5;

/// The marks of a page that are there more than once.
#[derive(Debug)]
pub(super) struct Repeats<'a> {
    page: &'a Sight,
    /// Where the rows that say the same and run the same way are (pixels of the page).
    marks: Vec<Vec<Tilted>>,
}

/// The rows among `rows` that say the same as another, by what they say, when they are paragraph `block`'s own or run another way
/// than its text does, `along`.
pub(super) fn marks(rows: &[SeenRow], block: usize, along: [f64; 2]) -> Vec<Vec<Tilted>> {
    let mut found: Vec<(&str, bool, Vec<Tilted>)> = Vec::new();
    for row in rows.iter().filter(|r| r.whole && r.text.chars().count() >= LEAST_CHARS) {
        let at = row.at;
        let same = |other: &Tilted| {
            let (a, b) = (other.along, at.along);
            (a[0] * b[1] - a[1] * b[0]).abs() < 0.01 && a[0] * b[0] + a[1] * b[1] > 0.0
        };
        match found.iter_mut().find(|(text, _, all)| *text == row.text && all.first().is_some_and(same)) {
            Some((_, ours, all)) => {
                *ours |= row.block == block;
                all.push(at);
            }
            None => found.push((&row.text, row.block == block, vec![at])),
        }
    }
    let crosses = |at: &Tilted| (at.along[0] * along[1] - at.along[1] * along[0]).abs() > 0.08;
    found.into_iter().filter(|(_, ours, all)| all.len() > 1 && (*ours || all.iter().any(crosses))).map(|(.., all)| all).collect()
}

impl<'a> Repeats<'a> {
    /// `marks`, by where they are on `page` as it is seen (points).
    pub(super) fn new(page: &'a Sight, marks: &[Vec<Tilted>]) -> Repeats<'a> {
        let scale = page.scale;
        let marks = marks.iter().map(|all| all.iter().map(|at| at.mapped(|p| p.map(|v| v * scale))).collect()).collect();
        Repeats { page, marks }
    }

    /// Whether nothing but paper and ink like `light`, no stronger than `most`, is around `p`.
    fn clear(&self, p: [f64; 2], (light, most): ([f32; 3], f32)) -> bool {
        const AROUND: [[f64; 2]; 9] =
            [[0.0, 0.0], [3.0, 0.0], [-3.0, 0.0], [0.0, 3.0], [0.0, -3.0], [2.0, 2.0], [-2.0, 2.0], [2.0, -2.0], [-2.0, -2.0]];
        AROUND.iter().map(|d| [p[0] + d[0], p[1] + d[1]]).all(|p| {
            if !self.page.holds(p) {
                return false;
            }
            let strong = self.page.ink(p);
            strong < 0.15 || (strong < most && hue(self.page.taken_between(p), light) > 0.92)
        })
    }

    /// What the ink of the marks, which takes `light` where it is whole, takes at the points `wanted` of the page, as other
    /// copies show it. `None` where none does.
    pub(super) fn seen(&self, wanted: &[[f64; 2]], light: [f32; 3]) -> Vec<Option<[f32; 3]>> {
        let most = (light, 1.3 * length(light) + 0.05);
        let mut out = vec![None; wanted.len()];
        for all in &self.marks {
            for (own, at) in all.iter().enumerate() {
                let high = at.size[1];
                let whole = at.grown(0.3 * high, 0.3 * high);
                // The mark in pieces: a page that was photographed is a little bent.
                let long = (2.5 * high).max(24.0);
                let mut pieces: Vec<(i64, Vec<usize>)> = Vec::new();
                for (k, p) in wanted.iter().enumerate().filter(|(k, p)| out[*k].is_none() && whole.contains(**p)) {
                    let piece = (at.own(*p)[0] / long).floor() as i64;
                    match pieces.iter_mut().find(|(n, _)| *n == piece) {
                        Some((_, of)) => of.push(k),
                        None => pieces.push((piece, vec![k])),
                    }
                }
                for (piece, of) in pieces {
                    let part = [piece as f64 * long - 0.4 * high, -0.25 * high, (piece + 1) as f64 * long + 0.4 * high, 1.25 * high];
                    let mut others: Vec<&Tilted> = all.iter().enumerate().filter(|(i, _)| *i != own).map(|(_, o)| o).collect();
                    let off = |o: &Tilted| (o.origin[0] - at.origin[0]).hypot(o.origin[1] - at.origin[1]);
                    others.sort_by(|a, b| off(a).total_cmp(&off(b)));
                    let mut copies: Vec<(f32, Tilted)> = others.into_iter().take(COPIES).filter_map(|o| self.beside(at, o, part, most)).collect();
                    copies.sort_by(|a, b| a.0.total_cmp(&b.0));
                    for k in of {
                        let p = at.own(wanted[k]);
                        let (mut sum, mut weight) = ([0.0f32; 3], 0.0f32);
                        for (apart, copy) in copies.iter() {
                            let there = copy.point(p);
                            if self.clear(there, most) && weight < 60.0 {
                                let taken = sub(self.page.paper(there), cubic(&*self.page.picture, there));
                                let trust = 1.0 / (apart * apart).max(0.01);
                                (0..3).for_each(|c| sum[c] += trust * taken[c]);
                                weight += trust;
                            }
                        }
                        out[k] = (weight > 0.0).then(|| sum.map(|v| v / weight));
                    }
                }
            }
        }
        out
    }

    /// Where the copy `other` of the mark `own` lies so that the ink of their `part` is alike, and how far apart it still is.
    fn beside(&self, own: &Tilted, other: &Tilted, part: [f64; 4], most: ([f32; 3], f32)) -> Option<(f32, Tilted)> {
        let step = ((part[2] - part[0]) * (part[3] - part[1]) / POINTS).sqrt().max(1.0);
        let (columns, rows) = (((part[2] - part[0]) / step) as usize, ((part[3] - part[1]) / step) as usize);
        let points = (0..rows).flat_map(|j| (0..columns).map(move |i| [part[0] + (i as f64 + 0.5) * step, part[1] + (j as f64 + 0.5) * step]));
        // The ink where nothing is over it.
        let here: Vec<([f64; 2], f32)> = points
            .filter_map(|p| {
                let q = own.point(p);
                self.clear(q, most).then(|| (p, self.page.ink(q)))
            })
            .collect();
        let ink: f32 = here.iter().map(|(_, v)| v).sum();
        if here.len() < 40 || ink < 0.02 * here.len() as f32 {
            return None;
        }
        let there = Tilted { along: own.along, down: own.down, ..*other };
        let apart = |[x, y]: [f64; 2]| {
            let (mut off, mut all, mut count) = (0.0f32, 0.0f32, 0usize);
            for (p, v) in &here {
                let q = there.point([p[0] + x, p[1] + y]);
                if !self.page.holds(q) {
                    continue;
                }
                let other = self.page.ink(q);
                if other < most.1 {
                    let (v, other) = ((v - GRAIN).max(0.0), (other - GRAIN).max(0.0));
                    (off, all, count) = (off + (v - other).abs(), all + v.max(other), count + 1);
                }
            }
            if count * 3 < here.len() || all <= 0.0 { f32::MAX } else { off / all }
        };
        let mut best = ([0.0; 2], f32::MAX);
        let far = ASTRAY.max(ASTRAY_SHARE * own.size[1]);
        let stride = (far / 6.0).max(1.0);
        let steps = (far / stride).round() as i32;
        for (x, y) in (-steps..=steps).flat_map(|x| (-steps..=steps).map(move |y| (x, y))) {
            let by = [f64::from(x) * stride, f64::from(y) * stride];
            let off = apart(by);
            if off < best.1 {
                best = (by, off);
            }
        }
        let finer = std::iter::successors(Some(0.5 * stride), |step| Some(0.5 * step)).take_while(|step| *step > 0.2);
        for step in finer.flat_map(|step| [step, step]) {
            for by in [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]] {
                let next = [best.0[0] + step * by[0], best.0[1] + step * by[1]];
                let off = apart(next);
                if off < best.1 {
                    best = (next, off);
                }
            }
        }
        if std::env::var_os("HALOPDF_LAYERS").is_some() {
            eprintln!("beside {:?} off {:.3} of {} points", best.0, best.1, here.len());
        }
        (best.1 < ALIKE).then(|| (best.1, Tilted { origin: there.point(best.0), ..there }))
    }
}

#[cfg(test)]
mod tests {
    use super::super::slant::Scan;
    use super::*;

    /// A page with a mark of bars and a ring twice along a slant, the first one with a dark bar over it, and what the mark takes
    /// from the paper at each point of its own coordinates.
    #[test]
    fn a_covered_mark_is_seen_in_its_copy() {
        let (w, h) = (420usize, 260usize);
        let (sin, cos) = (-0.5f64).sin_cos();
        let lies = |origin: [f64; 2]| Tilted { origin, along: [cos, sin], down: [-sin, cos], size: [120.0, 30.0] };
        // The second is 2.6 pixels from where its text says.
        let (first, second) = (lies([40.0, 160.0]), lies([240.0, 190.0]));
        let there = Tilted { origin: second.point([2.0, -1.7]), ..second };
        let ink = |[x, y]: [f64; 2]| {
            let soft = |v: f64| v.clamp(0.0, 1.0);
            let bar = |at: f64| soft(3.0 - (x - at).abs()) * soft(y - 2.0) * soft(28.0 - y);
            let ring = soft(3.0 - ((x - 85.0).hypot(y - 15.0) - 10.0).abs());
            0.25 * [bar(10.0), bar(31.0), bar(47.0), bar(112.0), ring].into_iter().fold(0.0, f64::max)
        };
        let over = |p: [f64; 2]| (p[0] - 0.6 * p[1] - 35.0).abs() < 7.0;
        let px = (0..w * h).map(|i| {
            let p = [(i % w) as f64 + 0.5, (i / w) as f64 + 0.5];
            let light = 0.95 - ink(first.own(p)) - ink(there.own(p));
            [((if over(p) { 0.1 } else { light }) * 255.0).round() as u8; 3]
        });
        let page = Sight::with(1.0, std::sync::Arc::new(Scan { w, h, px: px.collect() }), Vec::new(), Vec::new());
        let repeats = Repeats::new(&page, &[vec![first, second]]);
        let hidden = |p: &[f64; 2]| over(*p) && first.contains(*p);
        let wanted: Vec<[f64; 2]> = (0..w * h).map(|i| [(i % w) as f64 + 0.5, (i / w) as f64 + 0.5]).filter(hidden).collect();
        assert!(wanted.len() > 200);
        let seen = repeats.seen(&wanted, [0.25; 3]);
        let (mut off, mut all, mut found) = (0.0, 0.0, 0);
        for (p, seen) in wanted.iter().zip(&seen) {
            let Some(seen) = seen else { continue };
            off += (f64::from(seen[1]) - ink(first.own(*p))).abs();
            all += ink(first.own(*p));
            found += 1;
        }
        assert_eq!(found, wanted.len(), "all of it is seen in the copy");
        assert!(off < 0.15 * all, "{off} off of {all}");
        // One that lies alone says nothing.
        assert!(Repeats::new(&page, &[vec![first]]).seen(&wanted, [0.25; 3]).iter().all(Option::is_none));
    }
}
