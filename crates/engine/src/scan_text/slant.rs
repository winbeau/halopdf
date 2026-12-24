//! A line scanned askew is turned level to be read and changed, and only what changes is turned back onto
//! the page: the letters that stay keep the pixels the scan has.

use super::BoxedRow;
use super::pixels::Picture;

/// How far apart two pixels are when a change shows.
const SHOWS: f32 = 1.5 / 255.0;

/// How a page lies: everything on it is turned about `centre`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Turn {
    centre: [f64; 2],
    cos: f64,
    sin: f64,
}

impl Turn {
    /// Of a page whose lines fall by `slope`, down to across.
    pub(super) fn new(slope: f64, centre: [f64; 2]) -> Turn {
        let (sin, cos) = slope.atan().sin_cos();
        Turn { centre, cos, sin }
    }

    /// How much its lines fall, down to across.
    pub(super) fn slope(&self) -> f64 {
        self.sin / self.cos
    }

    /// Where a point of the level page is on the scan.
    pub(super) fn askew(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let (x, y) = (x - self.centre[0], y - self.centre[1]);
        [self.centre[0] + x * self.cos - y * self.sin, self.centre[1] + x * self.sin + y * self.cos]
    }

    /// Where a point of the scan is on the level page.
    fn level(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let (x, y) = (x - self.centre[0], y - self.centre[1]);
        [self.centre[0] + x * self.cos + y * self.sin, self.centre[1] - x * self.sin + y * self.cos]
    }

    /// The page made level.
    pub(super) fn levelled(&self, page: &Picture) -> Picture {
        let points = (0..page.h).flat_map(|y| (0..page.w).map(move |x| [x as f64 + 0.5, y as f64 + 0.5]));
        Picture { w: page.w, h: page.h, px: points.map(|p| cubic(page, self.askew(p))).collect() }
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

    /// `page` with what the level page `now` has that `was` hasn't, among the pixels `changed`; and which of
    /// the page's pixels that changes.
    pub(super) fn turned_back(&self, page: &Picture, was: &Picture, now: &Picture, changed: &[bool]) -> (Vec<[f32; 3]>, Vec<bool>) {
        let differs = |i: usize| changed[i] && (0..3).any(|c| (was.px[i][c] - now.px[i][c]).abs() > SHOWS);
        // A pixel more on every side: ink that goes left some of itself between the pixels.
        let mut shows = vec![0.0f32; changed.len()];
        for i in (0..changed.len()).filter(|i| differs(*i)) {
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
        let points = (0..page.h).flat_map(|y| (0..page.w).map(move |x| [x as f64 + 0.5, y as f64 + 0.5]));
        let turned = points.zip(&page.px).map(|(p, own)| {
            let level = self.level(p);
            let share = share(level);
            if share <= 0.0 {
                return (*own, false);
            }
            let new = cubic(now, level);
            ([0, 1, 2].map(|c| own[c] * (1.0 - share) + new[c] * share), true)
        });
        turned.unzip()
    }
}

/// The box around a row's words.
pub(super) fn around(row: &BoxedRow) -> [f64; 4] {
    row.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, (_, at, _)| [b[0].min(at[0]), b[1].min(at[1]), b[2].max(at[2]), b[3].max(at[3])])
}

/// The colour of `page` at a point between its pixels, whose middles are at halves.
fn cubic(page: &Picture, [x, y]: [f64; 2]) -> [f32; 3] {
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
        let row = within(iy - 1.0 + j as f64, page.h) * page.w;
        for (i, a) in across.into_iter().enumerate() {
            let p = page.px[row + within(ix - 1.0 + i as f64, page.w)];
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
        let (back, touched) = turn.turned_back(&scan, &level, &now, &changed);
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
