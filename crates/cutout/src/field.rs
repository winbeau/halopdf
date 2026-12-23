//! Values over the pixels of a picture, and the filters the paper and the ink are found with. All of them take time in
//! proportion to the number of pixels, whatever their radius.

use std::collections::VecDeque;

/// `N` values for each pixel, row by row.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Field<const N: usize> {
    pub(crate) w: usize,
    pub(crate) h: usize,
    pub(crate) v: Vec<[f32; N]>,
}

pub(crate) type Colours = Field<3>;
pub(crate) type Plane = Field<1>;

pub(crate) fn luma([r, g, b]: [f32; 3]) -> f32 {
    0.299 * r + 0.587 * g + 0.114 * b
}

pub(crate) fn greatest(c: [f32; 3]) -> f32 {
    c[0].max(c[1]).max(c[2])
}

pub(crate) fn least(c: [f32; 3]) -> f32 {
    c[0].min(c[1]).min(c[2])
}

pub(crate) fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// 0 up to `from`, 1 from `to` on, straight in between.
pub(crate) fn ramp(v: f32, from: f32, to: f32) -> f32 {
    ((v - from) / (to - from)).clamp(0.0, 1.0)
}

impl<const N: usize> Field<N> {
    pub(crate) fn new(w: usize, h: usize, v: Vec<[f32; N]>) -> Self {
        debug_assert_eq!(w * h, v.len());
        Self { w, h, v }
    }

    pub(crate) fn map<const M: usize>(&self, f: impl Fn([f32; N]) -> [f32; M]) -> Field<M> {
        Field { w: self.w, h: self.h, v: self.v.iter().map(|c| f(*c)).collect() }
    }

    pub(crate) fn longest(&self) -> usize {
        self.w.max(self.h)
    }

    fn turned(&self) -> Self {
        let mut v = Vec::with_capacity(self.v.len());
        for x in 0..self.w {
            v.extend((0..self.h).map(|y| self.v[y * self.w + x]));
        }
        Self { w: self.h, h: self.w, v }
    }

    /// The mean over the square reaching `r` pixels each way, the edge pixels repeated outside the picture.
    pub(crate) fn blurred(&self, r: usize) -> Self {
        if r == 0 || self.v.is_empty() {
            return self.clone();
        }
        self.blurred_across(r).turned().blurred_across(r).turned()
    }

    fn blurred_across(&self, r: usize) -> Self {
        let share = 1.0 / (2 * r + 1) as f64;
        let mut v = Vec::with_capacity(self.v.len());
        for row in self.v.chunks_exact(self.w) {
            let last = self.w - 1;
            let mut sum = [0.0f64; N];
            for i in 0..=2 * r {
                let c = row[i.saturating_sub(r).min(last)];
                (0..N).for_each(|k| sum[k] += f64::from(c[k]));
            }
            for x in 0..self.w {
                v.push(sum.map(|s| (s * share) as f32));
                let (enters, leaves) = (row[(x + r + 1).min(last)], row[x.saturating_sub(r)]);
                (0..N).for_each(|k| sum[k] += f64::from(enters[k]) - f64::from(leaves[k]));
            }
        }
        Self { w: self.w, h: self.h, v }
    }

    /// The field at another size, straight between its values.
    pub(crate) fn resized(&self, w: usize, h: usize) -> Self {
        let places = |to: usize, from: usize| -> Vec<(usize, usize, f32)> {
            let last = from.saturating_sub(1);
            (0..to)
                .map(|i| {
                    let at = ((i as f32 + 0.5) * from as f32 / to as f32 - 0.5).clamp(0.0, last as f32);
                    let low = at as usize;
                    (low, (low + 1).min(last), at - low as f32)
                })
                .collect()
        };
        let (columns, rows) = (places(w, self.w), places(h, self.h));
        let between = |a: [f32; N], b: [f32; N], t: f32| std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t);
        let mut v = Vec::with_capacity(w * h);
        for &(y0, y1, fy) in &rows {
            let (top, bottom) = (&self.v[y0 * self.w..], &self.v[y1 * self.w..]);
            v.extend(columns.iter().map(|&(x0, x1, fx)| between(between(top[x0], top[x1], fx), between(bottom[x0], bottom[x1], fx), fy)));
        }
        Self { w, h, v }
    }

    /// The field at a smaller size, each value the mean of what it covers.
    pub(crate) fn shrunk(&self, w: usize, h: usize) -> Self {
        self.shrunk_across(w).turned().shrunk_across(h).turned()
    }

    fn shrunk_across(&self, to: usize) -> Self {
        let step = self.w as f64 / to as f64;
        let mut v = Vec::with_capacity(to * self.h);
        for row in self.v.chunks_exact(self.w) {
            for i in 0..to {
                let (from, end) = (i as f64 * step, (i + 1) as f64 * step);
                let mut sum = [0.0f64; N];
                let mut x = from as usize;
                while x < self.w && (x as f64) < end {
                    let part = (end.min((x + 1) as f64) - from.max(x as f64)).max(0.0);
                    (0..N).for_each(|k| sum[k] += f64::from(row[x][k]) * part);
                    x += 1;
                }
                v.push(sum.map(|s| (s / step) as f32));
            }
        }
        Self { w: to, h: self.h, v }
    }

    /// The part of `width` by `height` pixels whose top left corner is at (`x`, `y`).
    pub(crate) fn part(&self, x: usize, y: usize, width: usize, height: usize) -> Self {
        let v = self.v.chunks_exact(self.w).skip(y).take(height).flat_map(|row| row[x..x + width].iter().copied()).collect();
        Self { w: width, h: height, v }
    }
}

impl Plane {
    /// The greatest value in the square reaching `r` pixels each way.
    pub(crate) fn widened(&self, r: usize) -> Self {
        self.picked_across(r, |a, b| a >= b).turned().picked_across(r, |a, b| a >= b).turned()
    }

    /// The least value in the square reaching `r` pixels each way.
    pub(crate) fn thinned(&self, r: usize) -> Self {
        self.picked_across(r, |a, b| a <= b).turned().picked_across(r, |a, b| a <= b).turned()
    }

    /// The value of each row that `wins` over the others within `r` pixels.
    fn picked_across(&self, r: usize, wins: impl Fn(f32, f32) -> bool) -> Self {
        let mut v = Vec::with_capacity(self.v.len());
        let mut best: VecDeque<usize> = VecDeque::new();
        for row in self.v.chunks_exact(self.w.max(1)) {
            best.clear();
            for x in 0..self.w + r {
                if x < self.w {
                    while best.back().is_some_and(|&b| wins(row[x][0], row[b][0])) {
                        best.pop_back();
                    }
                    best.push_back(x);
                }
                if x >= r {
                    while best.front().is_some_and(|&b| b + r < x - r) {
                        best.pop_front();
                    }
                    v.push([best.front().map_or(0.0, |&b| row[b][0])]);
                }
            }
        }
        Self { w: self.w, h: self.h, v }
    }
}

/// `values` where `known` is 1, and in the gaps what surrounds them, ever more widely averaged the wider the gap.
pub(crate) fn filled(values: &Colours, known: &Plane) -> Colours {
    let (w, h) = (values.w, values.h);
    if w <= 1 && h <= 1 {
        return if known.v.first().is_some_and(|k| k[0] > 1e-6) { values.clone() } else { values.map(|_| [1.0; 3]) };
    }
    let (hw, hh) = (w.div_ceil(2), h.div_ceil(2));
    let mut sums = vec![[0.0f32; 3]; hw * hh];
    let mut weights = vec![[0.0f32]; hw * hh];
    for y in 0..h {
        for x in 0..w {
            let (i, k) = (y * w + x, y / 2 * hw + x / 2);
            let share = known.v[i][0];
            (0..3).for_each(|c| sums[k][c] += values.v[i][c] * share);
            weights[k][0] += share;
        }
    }
    for (sum, weight) in sums.iter_mut().zip(&weights) {
        if weight[0] > 1e-6 {
            *sum = sum.map(|s| s / weight[0]);
        }
    }
    let coarse = filled(&Field::new(hw, hh, sums), &Field::new(hw, hh, weights).map(|[v]| [v.min(1.0)])).resized(w, h);
    let v = values.v.iter().zip(&known.v).zip(&coarse.v).map(|((own, k), around)| {
        let k = k[0].min(1.0);
        std::array::from_fn(|c| own[c] * k + around[c] * (1.0 - k))
    });
    Field::new(w, h, v.collect())
}

/// The areas of touching pixels `inside` picks, corners touching too: for each pixel the number of its area from 1, 0
/// outside them all, and how many there are.
pub(crate) fn areas(w: usize, h: usize, inside: impl Fn(usize) -> bool) -> (Vec<u32>, usize) {
    let mut marks = vec![0u32; w * h];
    let mut count = 0;
    let mut open = Vec::new();
    for start in 0..w * h {
        if marks[start] != 0 || !inside(start) {
            continue;
        }
        count += 1;
        marks[start] = count;
        open.push(start);
        while let Some(at) = open.pop() {
            let (x, y) = (at % w, at / w);
            for ny in y.saturating_sub(1)..(y + 2).min(h) {
                for nx in x.saturating_sub(1)..(x + 2).min(w) {
                    let next = ny * w + nx;
                    if marks[next] == 0 && inside(next) {
                        marks[next] = count;
                        open.push(next);
                    }
                }
            }
        }
    }
    (marks, count as usize)
}

/// The value that `share` of `values` lie below; 0 of none. Looks at some of them when there are very many.
pub(crate) fn quantile(values: impl Iterator<Item = f32>, share: f32) -> f32 {
    let mut all: Vec<f32> = values.filter(|v| v.is_finite()).collect();
    if all.is_empty() {
        return 0.0;
    }
    let at = (((all.len() - 1) as f32) * share.clamp(0.0, 1.0)).round() as usize;
    let at = at.min(all.len() - 1);
    *all.select_nth_unstable_by(at, f32::total_cmp).1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane(w: usize, v: &[f32]) -> Plane {
        Field::new(w, v.len() / w, v.iter().map(|v| [*v]).collect())
    }

    fn slow(p: &Plane, r: usize, pick: impl Fn(f32, f32) -> f32) -> Vec<f32> {
        let at = |x: usize, y: usize| {
            let ys = y.saturating_sub(r)..(y + r + 1).min(p.h);
            ys.flat_map(|y| (x.saturating_sub(r)..(x + r + 1).min(p.w)).map(move |x| (x, y))).map(|(x, y)| p.v[y * p.w + x][0]).reduce(&pick)
        };
        (0..p.h).flat_map(|y| (0..p.w).map(move |x| (x, y))).filter_map(|(x, y)| at(x, y)).collect()
    }

    #[test]
    fn widening_and_thinning_take_the_extremes_of_the_square() {
        let noise: Vec<f32> = (0..63u32).map(|i| ((i * 7919) % 101) as f32).collect();
        let p = plane(9, &noise);
        for r in [0, 1, 3, 12] {
            assert_eq!(p.widened(r).v.concat(), slow(&p, r, f32::max), "greatest within {r}");
            assert_eq!(p.thinned(r).v.concat(), slow(&p, r, f32::min), "least within {r}");
        }
    }

    #[test]
    fn blurring_keeps_an_even_field_and_spreads_a_dot() {
        let even = plane(5, &[0.25; 20]).blurred(3);
        assert!(even.v.iter().all(|v| (v[0] - 0.25).abs() < 1e-6));
        let mut dot = vec![0.0; 49];
        dot[24] = 9.0;
        let spread = plane(7, &dot).blurred(1);
        assert!((spread.v[24][0] - 1.0).abs() < 1e-5 && (spread.v[16][0] - 1.0).abs() < 1e-5 && spread.v[8][0] == 0.0);
    }

    #[test]
    fn gaps_take_what_surrounds_them() {
        let known = plane(9, &(0..81).map(|i| f32::from(u8::from((i % 9 < 3) || (i % 9 > 5)))).collect::<Vec<_>>());
        let values = Field::new(9, 9, (0..81).map(|i| if i % 9 < 3 { [0.2; 3] } else { [0.8; 3] }).collect());
        let out = filled(&values, &known);
        assert!((out.v[0][0] - 0.2).abs() < 1e-6 && (out.v[8][0] - 0.8).abs() < 1e-6, "what is known stays");
        assert!((3..6).all(|x| (0.2..=0.8).contains(&out.v[x][0])), "the gap lies between: {:?}", &out.v[..9]);
        let none = filled(&values, &known.map(|_| [0.0]));
        assert!(none.v.iter().all(|c| *c == [1.0; 3]), "nothing known is white");
    }

    #[test]
    fn shrinking_keeps_the_mean() {
        let p = plane(10, &(0..100).map(|i| i as f32).collect::<Vec<_>>());
        let small = p.shrunk(3, 7);
        let mean = |p: &Plane| p.v.iter().map(|v| v[0]).sum::<f32>() / p.v.len() as f32;
        assert!((mean(&p) - mean(&small)).abs() < 1e-3);
    }

    #[test]
    fn touching_corners_are_one_area() {
        let inside = [true, false, false, false, true, false, false, false, false, false, false, true];
        let (marks, count) = areas(4, 3, |i| inside[i]);
        assert_eq!((count, marks[0], marks[4], marks[11]), (2, 1, 1, 2));
    }
}
