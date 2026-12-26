//! A line that doesn't run level is turned level to be read and changed, and only what changes is turned back onto
//! the page: the letters that stay keep the pixels the scan has.

use super::BoxedRow;
use super::pixels::Picture;

/// How far apart two pixels are when a change shows.
const SHOWS: f32 = 1.5 / 255.0;

/// A page's pixels, from 0 to 1.
pub(super) trait Pixels {
    fn size(&self) -> (usize, usize);
    fn colour(&self, i: usize) -> [f32; 3];
}

impl Pixels for Picture {
    fn size(&self) -> (usize, usize) {
        (self.w, self.h)
    }

    fn colour(&self, i: usize) -> [f32; 3] {
        self.px[i]
    }
}

/// A part of the page as it was scanned. It can be all of a large page, so its pixels are kept small.
#[derive(Clone, Debug, Default)]
pub(super) struct Scan {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[u8; 3]>,
}

impl Scan {
    pub(super) fn of(page: &Picture) -> Scan {
        Scan { w: page.w, h: page.h, px: page.px.iter().map(|p| p.map(|v| (v * 255.0).round() as u8)).collect() }
    }
}

impl Pixels for Scan {
    fn size(&self) -> (usize, usize) {
        (self.w, self.h)
    }

    fn colour(&self, i: usize) -> [f32; 3] {
        self.px[i].map(|c| f32::from(c) / 255.0)
    }
}

/// How a line lies on the scan: everything on it is turned about `centre`, which is at `own` on the level page.
#[derive(Clone, Copy, Debug)]
pub(super) struct Turn {
    centre: [f64; 2],
    own: [f64; 2],
    cos: f64,
    sin: f64,
}

impl Turn {
    /// Of a page whose lines fall by `slope`, down to across.
    pub(super) fn new(slope: f64, centre: [f64; 2]) -> Turn {
        let (sin, cos) = slope.atan().sin_cos();
        Turn { centre, own: centre, cos, sin }
    }

    /// Of a line that runs `along` (one long); the corner of its level picture is at `corner` on the scan.
    pub(super) fn along([cos, sin]: [f64; 2], corner: [f64; 2]) -> Turn {
        Turn { centre: corner, own: [0.0; 2], cos, sin }
    }

    /// How much its lines fall, down to across.
    pub(super) fn slope(&self) -> f64 {
        self.sin / self.cos
    }

    /// Where a point of the level page is on the scan.
    pub(super) fn askew(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let (x, y) = (x - self.own[0], y - self.own[1]);
        [self.centre[0] + x * self.cos - y * self.sin, self.centre[1] + x * self.sin + y * self.cos]
    }

    /// Where a point of the scan is on the level page.
    pub(super) fn level(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let (x, y) = (x - self.centre[0], y - self.centre[1]);
        [self.own[0] + x * self.cos + y * self.sin, self.own[1] - x * self.sin + y * self.cos]
    }

    /// The page made level.
    pub(super) fn levelled(&self, page: &impl Pixels) -> Picture {
        self.strip(page, page.size())
    }

    /// The part of the level page from its corner on that is `w` wide and `h` high.
    pub(super) fn strip(&self, page: &impl Pixels, (w, h): (usize, usize)) -> Picture {
        let points = (0..h).flat_map(|y| (0..w).map(move |x| [x as f64 + 0.5, y as f64 + 0.5]));
        Picture { w, h, px: points.map(|p| cubic(page, self.askew(p))).collect() }
    }

    /// The box around the part `[left, top, right, bottom]` of the level page on a scan of `w` by `h` pixels, and `more` around it.
    pub(super) fn reach(&self, part: [usize; 4], more: f64, (w, h): (usize, usize)) -> [usize; 4] {
        let [l, t, r, b] = part.map(|v| v as f64);
        let corners = [[l, t], [r, t], [l, b], [r, b]].map(|p| self.askew(p));
        let ends = |k: usize, max: usize| {
            let (from, to) = corners.iter().map(|c| c[k]).fold((f64::MAX, f64::MIN), |(a, z), v| (a.min(v), z.max(v)));
            [(from - more).floor(), (to + more).ceil()].map(|v| v.clamp(0.0, max as f64) as usize)
        };
        let ([x0, x1], [y0, y1]) = (ends(0, w), ends(1, h));
        [x0, y0, x1, y1]
    }

    /// The boxes of a row's words on the level page. Theirs on the scan are level, around the whole of
    /// the row they are in or as high as its letters.
    pub(super) fn boxes(&self, row: &BoxedRow) -> BoxedRow {
        let all = around(row);
        let (centre, wide, high) = ([0.5 * (all[0] + all[2]), 0.5 * (all[1] + all[3])], all[2] - all[0], all[3] - all[1]);
        let (cos, sin) = (self.cos, self.sin.abs());
        // As high as a box that touches a level one of these sides when it is turned.
        let own = (high * cos - wide * sin) / (cos * cos - sin * sin);
        let own = if own > 0.12 * high { own } else { high };
        let middle = self.level(centre);
        let along = |x: f64| middle[0] + (x - centre[0]) / cos;
        row.iter()
            .map(|(text, at, joined)| (text.clone(), [along(at[0]), middle[1] - 0.5 * own, along(at[2]), middle[1] + 0.5 * own], *joined))
            .collect()
    }

    /// The part `within` of `page` with what the level page `now` has that `was` hasn't, among the pixels `changed`, all of them
    /// in its part `own`; and which of its pixels that changes.
    pub(super) fn turned_back(
        &self,
        within: [usize; 4],
        own: [usize; 4],
        page: &impl Pixels,
        [was, now]: [&Picture; 2],
        changed: &[bool],
    ) -> (Vec<[f32; 3]>, Vec<bool>) {
        let differs = |i: usize| changed[i] && (0..3).any(|c| (was.px[i][c] - now.px[i][c]).abs() > SHOWS);
        // A pixel more on every side: ink that goes left some of itself between the pixels.
        let mut shows = vec![0.0f32; changed.len()];
        let looked_at = (own[1]..own[3]).flat_map(|y| (own[0]..own[2]).map(move |x| y * now.w + x));
        for i in looked_at.filter(|i| differs(*i)) {
            let (x, y) = (i % now.w, i / now.w);
            for y in y.saturating_sub(1)..(y + 2).min(now.h) {
                shows[y * now.w + x.saturating_sub(1)..y * now.w + (x + 2).min(now.w)].fill(1.0);
            }
        }
        let share = |[x, y]: [f64; 2]| {
            let (x, y) = (x - 0.5, y - 0.5);
            let (ix, iy) = (x.floor(), y.floor());
            let (fx, fy) = ((x - ix) as f32, (y - iy) as f32);
            let at = |x: f64, y: f64| {
                if x < 0.0 || y < 0.0 || x >= now.w as f64 || y >= now.h as f64 { 0.0 } else { shows[y as usize * now.w + x as usize] }
            };
            let row = |y: f64| at(ix, y) * (1.0 - fx) + at(ix + 1.0, y) * fx;
            row(iy) * (1.0 - fy) + row(iy + 1.0) * fy
        };
        let wide = page.size().0;
        let count = (within[2] - within[0]) * (within[3] - within[1]);
        let (mut px, mut touched) = (Vec::with_capacity(count), vec![false; count]);
        for y in within[1]..within[3] {
            px.extend((within[0]..within[2]).map(|x| page.colour(y * wide + x)));
            // Where this row of the page goes through the part of the level page.
            let start = self.level([0.5, y as f64 + 0.5]);
            let reach = |at: f64, by: f64, from: usize, to: usize| {
                let (from, to) = (from as f64 - 2.0 - at, to as f64 + 2.0 - at);
                if by.abs() < 1e-9 {
                    return if from <= 0.0 && 0.0 <= to { (f64::MIN, f64::MAX) } else { (f64::MAX, f64::MIN) };
                }
                ((from / by).min(to / by), (from / by).max(to / by))
            };
            let (a, b) = (reach(start[0], self.cos, own[0], own[2]), reach(start[1], -self.sin, own[1], own[3]));
            let (from, to) = (a.0.max(b.0).floor().max(within[0] as f64), a.1.min(b.1).ceil().min(within[2] as f64));
            for x in from as usize..to.max(from) as usize {
                let level = self.level([x as f64 + 0.5, y as f64 + 0.5]);
                let share = share(level);
                if share > 0.0 {
                    let (at, new) = ((y - within[1]) * (within[2] - within[0]) + x - within[0], cubic(now, level));
                    px[at] = [0, 1, 2].map(|c| px[at][c] * (1.0 - share) + new[c] * share);
                    touched[at] = true;
                }
            }
        }
        (px, touched)
    }
}

/// The box around a row's words.
pub(super) fn around(row: &BoxedRow) -> [f64; 4] {
    row.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, (_, at, _)| [b[0].min(at[0]), b[1].min(at[1]), b[2].max(at[2]), b[3].max(at[3])])
}

/// The colour of `page` at a point between its pixels, whose middles are at halves.
pub(super) fn cubic(page: &impl Pixels, [x, y]: [f64; 2]) -> [f32; 3] {
    let (w, h) = page.size();
    let (x, y) = (x - 0.5, y - 0.5);
    let (ix, iy) = (x.floor(), y.floor());
    // Catmull and Rom's, which keeps edges as sharp as they are.
    let weights = |t: f32| {
        let (t2, t3) = (t * t, t * t * t);
        [-0.5 * t3 + t2 - 0.5 * t, 1.5 * t3 - 2.5 * t2 + 1.0, -1.5 * t3 + 2.0 * t2 + 0.5 * t, 0.5 * t3 - 0.5 * t2]
    };
    let (across, down) = (weights((x - ix) as f32), weights((y - iy) as f32));
    let within = |v: f64, max: usize| v.clamp(0.0, max.saturating_sub(1) as f64) as usize;
    let mut sum = [0.0f32; 3];
    for (j, b) in down.into_iter().enumerate() {
        let row = within(iy - 1.0 + j as f64, h) * w;
        for (i, a) in across.into_iter().enumerate() {
            let p = page.colour(row + within(ix - 1.0 + i as f64, w));
            (0..3).for_each(|c| sum[c] += a * b * p[c]);
        }
    }
    sum.map(|v| v.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page with a dark bar that falls by a tenth, and one letter-sized blot to take away.
    fn page(blot: bool) -> Picture {
        let (w, h) = (200, 80);
        let shade = |x: f64, y: f64| {
            let bar = (1.0 - ((y - 30.0 - 0.1 * x).abs() - 3.0)).clamp(0.0, 1.0);
            let blot = if blot && (x - 100.0).hypot(y - 60.0) < 6.0 { 1.0 } else { 0.0 };
            (0.9 - 0.7 * f64::max(bar, blot)) as f32
        };
        Picture { w, h, px: (0..w * h).map(|i| [shade((i % w) as f64 + 0.5, (i / w) as f64 + 0.5); 3]).collect() }
    }

    #[test]
    fn a_turned_page_is_level_and_only_what_changes_is_turned_back() {
        let scan = page(true);
        let turn = Turn::new(0.1, [100.0, 40.0]);
        for p in [[0.0, 0.0], [130.0, 20.0]] {
            let there = turn.level(turn.askew(p));
            assert!((there[0] - p[0]).abs() < 1e-9 && (there[1] - p[1]).abs() < 1e-9);
        }
        let level = turn.levelled(&scan);
        // The bar, 40 down in the middle of the page, is as far down everywhere.
        let dark = |x: usize| {
            (0..80).filter(|y| level.px[y * 200 + x][0] < 0.5).map(|y| y as f64).sum::<f64>()
                / (0..80).filter(|y| level.px[y * 200 + x][0] < 0.5).count() as f64
        };
        assert!((dark(30) - dark(170)).abs() < 0.6, "{} and {}", dark(30), dark(170));
        // Take the blot away on the level page: it goes from the scan, and all else keeps its pixels.
        let at = turn.level([100.0, 60.0]);
        let mut now = level.clone();
        let changed: Vec<bool> = (0..200 * 80).map(|i| ((i % 200) as f64 + 0.5 - at[0]).hypot((i / 200) as f64 + 0.5 - at[1]) < 9.0).collect();
        now.px.iter_mut().zip(&changed).filter(|(_, c)| **c).for_each(|(p, _)| *p = [0.9; 3]);
        let (back, touched) = turn.turned_back([0, 0, 200, 80], [0, 0, 200, 80], &scan, [&level, &now], &changed);
        let clean = page(false);
        for (i, ((back, touched), (scan, clean))) in back.iter().zip(&touched).zip(scan.px.iter().zip(&clean.px)).enumerate() {
            assert!(*touched || back == scan, "{i}");
            assert!((back[0] - clean[0]).abs() < 0.02, "{i}: {} for {}", back[0], clean[0]);
        }
        assert!(touched.iter().filter(|t| **t).count() < 300, "not much more than the blot");
    }

    #[test]
    fn a_rows_box_is_as_high_as_its_letters() {
        let row = |high: f64| {
            vec![
                ("a".to_owned(), [10.0, 50.0 - 0.5 * high, 90.0, 50.0 + 0.5 * high], false),
                ("b".to_owned(), [110.0, 50.0 - 0.5 * high, 210.0, 50.0 + 0.5 * high], false),
            ]
        };
        let turn = Turn::new(0.07, [110.0, 50.0]);
        // 20 high, and 200 wide: turned, the box around it is 14 higher.
        let around_all = turn.boxes(&row(33.9));
        assert!((around_all[0].1[3] - around_all[0].1[1] - 20.0).abs() < 0.6, "{around_all:?}");
        // A box that leaves the slant out is as high as the letters already.
        let level = turn.boxes(&row(12.0));
        assert!((level[1].1[3] - level[1].1[1] - 12.0).abs() < 1e-9, "{level:?}");
    }
}
