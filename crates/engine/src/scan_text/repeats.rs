//! A mark that is all over a page shows in one place what other ink is over in another. Its copies are found by their text;
//! where exactly each lies beside another is seen from their ink.

use halopdf_geom::Tilted;
use halopdf_render::PageInfo;

use super::layers::hue;
use super::pixels::{length, sub};
use super::slant::{Pixels, Scan, cubic};

/// The least characters of a text that is looked for again, and the most copies of it that are looked at.
const LEAST_CHARS: usize = 3;
const COPIES: usize = 8;
/// A cell in which the paper is taken to be of one colour (pixels).
const CELL: usize = 32;
/// How far a copy may be from where its text says it is: pixels, and as a share of how high it is.
const ASTRAY: f64 = 4.0;
const ASTRAY_SHARE: f64 = 0.12;
/// What the grain of paper may look like it takes.
const GRAIN: f32 = 0.05;
/// How far two copies may be apart, as a share of their ink.
const ALIKE: f32 = 0.5;

/// The marks of a page that are there more than once.
#[derive(Debug)]
pub(super) struct Repeats {
    page: Scan,
    /// The paper of each cell, and how many there are in a row.
    paper: Vec<[f32; 3]>,
    cells: usize,
    /// Where the rows that say the same and run the same way are (pixels of the page).
    marks: Vec<Vec<Tilted>>,
}

/// The recognized rows of a page beside those of paragraph `block`, by where they are as the page is seen (points): all of them,
/// and by what they say those that say the same as another, when they are the paragraph's own or run another way than its text
/// does, `along`.
pub(super) fn rows(cos: &halopdf_cos::Document, info: &PageInfo, page: usize, block: usize, along: [f64; 2]) -> (Vec<Tilted>, Vec<Vec<Tilted>>) {
    let blocks = halopdf_edit::text_blocks(cos, page).unwrap_or_default();
    let place = |b: &halopdf_edit::TextBlock| b.frame.mapped(|[x, y]| info.user_to_view_f64(x, y));
    let all = blocks.iter().enumerate().filter(|(i, b)| *i != block && b.invisible).map(|(_, b)| place(b)).collect();
    let mut found: Vec<(&str, bool, Vec<Tilted>)> = Vec::new();
    for (i, b) in blocks.iter().enumerate().filter(|(_, b)| b.invisible && b.rows.len() == 1 && b.editor_text.chars().count() >= LEAST_CHARS) {
        let at = place(b);
        let same = |other: &Tilted| {
            (other.along[0] * at.along[1] - other.along[1] * at.along[0]).abs() < 0.01
                && other.along[0] * at.along[0] + other.along[1] * at.along[1] > 0.0
        };
        match found.iter_mut().find(|(text, _, all)| *text == b.editor_text && all.first().is_some_and(same)) {
            Some((_, ours, all)) => {
                *ours |= i == block;
                all.push(at);
            }
            None => found.push((&b.editor_text, i == block, vec![at])),
        }
    }
    let crosses = |at: &Tilted| (at.along[0] * along[1] - at.along[1] * along[0]).abs() > 0.08;
    (all, found.into_iter().filter(|(_, ours, all)| all.len() > 1 && (*ours || all.iter().any(crosses))).map(|(.., all)| all).collect())
}

impl Repeats {
    /// `marks`, by where they are on `page`, whose pixels are `scale` to the point.
    pub(super) fn new(page: Scan, marks: Vec<Vec<Tilted>>, scale: f64) -> Repeats {
        let cells = page.w.div_ceil(CELL).max(1);
        let rows = page.h.div_ceil(CELL).max(1);
        let paper = (0..cells * rows).map(|k| {
            let (x, y) = (k % cells * CELL, k / cells * CELL);
            let near = (y.saturating_sub(CELL)..(y + 2 * CELL).min(page.h)).step_by(5);
            let near = near.flat_map(|y| (x.saturating_sub(CELL)..(x + 2 * CELL).min(page.w)).step_by(5).map(move |x| (x, y)));
            let mut all: Vec<[u8; 3]> = near.map(|(x, y)| page.px[y * page.w + x]).collect();
            // Most of what is lightest is bare.
            all.sort_unstable_by_key(|p| p.iter().map(|v| u32::from(*v)).sum::<u32>());
            let part = &all[all.len() * 6 / 10..all.len() - all.len() / 20];
            [0, 1, 2].map(|c: usize| part.iter().map(|p| f32::from(p[c])).sum::<f32>() / part.len().max(1) as f32 / 255.0)
        });
        let paper = paper.collect();
        let marks = marks.into_iter().map(|all| all.into_iter().map(|at| at.mapped(|p| p.map(|v| v * scale))).collect()).collect();
        Repeats { page, paper, cells, marks }
    }

    fn holds(&self, [x, y]: [f64; 2]) -> bool {
        x >= 1.0 && y >= 1.0 && x < self.page.w as f64 - 1.0 && y < self.page.h as f64 - 1.0
    }

    fn paper(&self, [x, y]: [f64; 2]) -> [f32; 3] {
        // Between the middles of four cells.
        let (x, y) = ((x / CELL as f64 - 0.5).max(0.0), (y / CELL as f64 - 0.5).max(0.0));
        let rows = self.paper.len() / self.cells;
        let (fx, fy) = (x.fract() as f32, y.fract() as f32);
        let at = |i: usize, j: usize| self.paper[(y as usize + j).min(rows - 1) * self.cells + (x as usize + i).min(self.cells - 1)];
        let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
        [0, 1, 2].map(|k: usize| (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy)
    }

    /// What ink takes from the paper at the pixel at `p`.
    fn taken(&self, p: [f64; 2]) -> [f32; 3] {
        sub(self.paper(p), self.page.colour(p[1] as usize * self.page.w + p[0] as usize))
    }

    /// Whether nothing but paper and ink like `light`, no stronger than `most`, is around `p`.
    fn clear(&self, p: [f64; 2], (light, most): ([f32; 3], f32)) -> bool {
        const AROUND: [[f64; 2]; 9] =
            [[0.0, 0.0], [3.0, 0.0], [-3.0, 0.0], [0.0, 3.0], [0.0, -3.0], [2.0, 2.0], [-2.0, 2.0], [2.0, -2.0], [-2.0, -2.0]];
        let alike = |taken: [f32; 3]| length(taken) < 0.15 || hue(taken, light) > 0.92;
        AROUND.iter().map(|d| [p[0] + d[0], p[1] + d[1]]).all(|p| self.holds(p) && length(self.taken(p)) < most && alike(self.taken(p)))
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
                                let taken = sub(self.paper(there), cubic(&self.page, there));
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
        let step = ((part[3] - part[1]) / 28.0).max(1.0);
        let (columns, rows) = (((part[2] - part[0]) / step) as usize, ((part[3] - part[1]) / step) as usize);
        let points = (0..rows).flat_map(|j| (0..columns).map(move |i| [part[0] + (i as f64 + 0.5) * step, part[1] + (j as f64 + 0.5) * step]));
        // The ink where nothing is over it.
        let here: Vec<([f64; 2], f32)> = points
            .filter_map(|p| {
                let q = own.point(p);
                self.clear(q, most).then(|| (p, length(self.taken(q))))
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
                if !self.holds(q) {
                    continue;
                }
                let other = length(sub(self.paper(q), between(&self.page, q)));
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

/// The colour of `page` between its four pixels nearest to a point.
fn between(page: &Scan, [x, y]: [f64; 2]) -> [f32; 3] {
    let (x, y) = ((x - 0.5).max(0.0), (y - 0.5).max(0.0));
    let (fx, fy) = (x.fract() as f32, y.fract() as f32);
    let at = |i: usize, j: usize| page.colour((y as usize + j).min(page.h - 1) * page.w + (x as usize + i).min(page.w - 1));
    let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
    [0, 1, 2].map(|k: usize| (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy)
}

#[cfg(test)]
mod tests {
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
        let scan = Scan { w, h, px: px.collect() };
        let repeats = Repeats::new(scan, vec![vec![first, second]], 1.0);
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
        assert!(Repeats::new(repeats.page, vec![vec![first]], 1.0).seen(&wanted, [0.25; 3]).iter().all(Option::is_none));
    }
}
