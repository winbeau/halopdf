//! Where the rows of a phrase lie, whichever way they run, and the strip of the page that is read for them: a picture in
//! which they run level, as large as the page around them needs.

use halopdf_geom::Tilted;

use super::slant::Turn;
use super::{BoxedRow, MAX_SLOPE};

/// A phrase's words by row, with where they lie as the page is seen (points), and whether one follows the last without a space.
pub(super) type PlacedRow = Vec<(String, Tilted, bool)>;

/// The words of one phrase run one way when none is further from it than this (the sine of the angle).
const ONE_WAY: f64 = 0.1;

/// The way the words run on the whole, the longest counting the most. `None` when they run round a curve, or are mirrored.
pub(super) fn way(rows: &[PlacedRow]) -> Option<[f64; 2]> {
    let words = || rows.iter().flatten().map(|(_, at, _)| at);
    let sum = words().fold([0.0; 2], |s, at| [0, 1].map(|k: usize| s[k] + at.along[k] * at.size[0].max(1e-3)));
    let long = sum[0].hypot(sum[1]);
    let along = sum.map(|v| v / long);
    // A box a letter or two long says little of its direction.
    let off = |at: &Tilted| at.size[0] > at.size[1] && at.along[0] * along[0] + at.along[1] * along[1] < (1.0 - ONE_WAY * ONE_WAY).sqrt();
    let mirrored = |at: &Tilted| at.along[0] * at.down[1] - at.along[1] * at.down[0] <= 0.0;
    // Nor do single letters say that they stand on a curve, but where they stand does.
    let bent = |row: &PlacedRow| {
        let down = |at: &Tilted| at.centre()[1] * along[0] - at.centre()[0] * along[1];
        let (from, to, high) =
            row.iter().fold((f64::MAX, f64::MIN, 0.0f64), |(a, z, h), (_, at, _)| (a.min(down(at)), z.max(down(at)), h.max(at.size[1])));
        to - from > 0.8 * high
    };
    (along.iter().all(|v| v.is_finite()) && !words().any(|at| off(at) || mirrored(at)) && !rows.iter().any(bent)).then_some(along)
}

/// The words of a phrase whose letters stand upright one under the other, as boxes along the row they make, which runs down:
/// the text layer has each such column as a level word in a high box. `None` for any other phrase.
pub(super) fn column(rows: &[PlacedRow]) -> Option<Vec<PlacedRow>> {
    let mut words: Vec<&(String, Tilted, bool)> = rows.iter().flatten().collect();
    let high = |at: &Tilted| at.along == [1.0, 0.0] && at.down == [0.0, 1.0] && at.size[1] > 1.5 * at.size[0];
    let stacked = |(text, at, _): &&(String, Tilted, bool)| {
        let count = text.chars().count();
        // A letter by itself is no higher than wide.
        text.chars().all(super::is_cjk) && if count > 1 { high(at) } else { at.along == [1.0, 0.0] }
    };
    if !words.iter().any(|(text, at, _)| text.chars().count() > 1 && high(at)) || !words.iter().all(stacked) {
        return None;
    }
    // One column: several would have to be read from right to left.
    let wide = words.iter().map(|(_, at, _)| at.size[0]).fold(0.0, f64::max);
    let middle = |at: &Tilted| at.centre()[0];
    let (from, to) = words.iter().fold((f64::MAX, f64::MIN), |(a, z), (_, at, _)| (a.min(middle(at)), z.max(middle(at))));
    if to - from > 0.6 * wide {
        return None;
    }
    words.sort_by(|a, b| a.1.origin[1].total_cmp(&b.1.origin[1]));
    let turned = |at: &Tilted| Tilted { origin: at.point([at.size[0], 0.0]), along: [0.0, 1.0], down: [-1.0, 0.0], size: [at.size[1], at.size[0]] };
    Some(vec![words.into_iter().enumerate().map(|(i, (text, at, _))| (text.clone(), turned(at), i > 0)).collect()])
}

/// `along` as it is taken: all but upright or level, it is exactly so, and the page's own pixels are read, not ones between them.
pub(super) fn settled(along: [f64; 2]) -> [f64; 2] {
    let [x, y] = along;
    if y.abs() <= MAX_SLOPE * x.abs() {
        [x.signum(), 0.0]
    } else if x.abs() <= MAX_SLOPE * y.abs() {
        [0.0, y.signum()]
    } else {
        along
    }
}

/// `along` turned towards the bottom by as much as lines on its strip fall by `slope`.
pub(super) fn turned([x, y]: [f64; 2], slope: f64) -> [f64; 2] {
    let (sin, cos) = slope.atan().sin_cos();
    [x * cos - y * sin, y * cos + x * sin]
}

/// The strip for a phrase whose rows run `along`.
#[derive(Debug)]
pub(super) struct Strip {
    pub along: [f64; 2],
    /// The strip's corner on the page's pixel grid.
    pub corner: [f64; 2],
    /// How wide and high it is (pixels), and its words on it.
    pub size: (usize, usize),
    pub rows: Vec<BoxedRow>,
}

impl Strip {
    /// On a page of `size` points at `scale` pixels to the point. `None` when nothing of it is on the page.
    pub(super) fn of(rows: &[PlacedRow], along: [f64; 2], size: [f64; 2], scale: f64) -> Option<Strip> {
        let own = Tilted { along, down: [-along[1], along[0]], ..Tilted::default() };
        let bounds = |points: &mut dyn Iterator<Item = [f64; 2]>| {
            points.fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, [x, y]| [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)])
        };
        // A box that lies a little otherwise than the phrase is as long and high as it was, about its middle.
        let boxed = |at: &Tilted| {
            let [x, y] = own.own(at.centre());
            [x - 0.5 * at.size[0], y - 0.5 * at.size[1], x + 0.5 * at.size[0], y + 0.5 * at.size[1]]
        };
        let boxes: Vec<Vec<(String, [f64; 4], bool)>> =
            rows.iter().map(|row| row.iter().map(|(text, at, joined)| (text.clone(), boxed(at), *joined)).collect()).collect();
        let all = bounds(&mut boxes.iter().flatten().flat_map(|(_, b, _)| [[b[0], b[1]], [b[2], b[3]]]));
        let line = boxes.iter().flatten().map(|(_, b, _)| b[3] - b[1]).fold(0.0, f64::max);
        let (top, bottom) = (all[1] - 2.2 * line, all[3] + 2.2 * line);
        let page = [[0.0, 0.0], [size[0], 0.0], size, [0.0, size[1]]].map(|p| own.own(p));
        let band = cut(&cut(&page, |p| p[1] - top), |p| bottom - p[1]);
        let on = bounds(&mut band.into_iter());
        // The rest of the page after it is there for the text to grow into.
        let b = [(all[0] - 3.5 * line).max(on[0]), on[1], on[2], on[3]];
        if !(b[2] > b[0] && b[3] > b[1] && b.iter().all(|v| v.is_finite())) {
            return None;
        }
        let level = along[0] == 0.0 || along[1] == 0.0;
        let corner = own.point([b[0], b[1]]).map(|v| if level { (v * scale).round() } else { v * scale });
        let at = own.own(corner.map(|v| v / scale));
        let pixels = |k: usize| ((b[k + 2] - at[k]) * scale).ceil().max(1.0) as usize;
        let rows = boxes.into_iter().map(|row| {
            row.into_iter().map(|(text, w, joined)| (text, [0, 1, 0, 1].iter().zip(w).map(|(k, v)| (v - at[*k]) * scale).collect::<Vec<_>>(), joined))
        });
        let rows = rows.map(|row| row.filter_map(|(text, w, joined)| Some((text, w.try_into().ok()?, joined))).collect()).collect();
        Some(Strip { along, corner, size: (pixels(0), pixels(1)), rows })
    }

    /// How it lies on a scan whose corner is at `corner` on the page's pixel grid.
    pub(super) fn turn(&self, corner: [i64; 2]) -> Turn {
        Turn::along(self.along, [self.corner[0] - corner[0] as f64, self.corner[1] - corner[1] as f64])
    }

    /// The box around it on the pixel grid of a page of `w` by `h` pixels, with room for it to be turned a little yet.
    pub(super) fn reach(&self, (w, h): (usize, usize)) -> [usize; 4] {
        let more = if self.along[0] == 0.0 || self.along[1] == 0.0 { 3.0 } else { 3.0 + 0.02 * self.size.0 as f64 };
        self.turn([0, 0]).reach([0, 0, self.size.0, self.size.1], more, (w, h))
    }
}

/// The part of a convex polygon where `side` isn't negative.
fn cut(points: &[[f64; 2]], side: impl Fn([f64; 2]) -> f64) -> Vec<[f64; 2]> {
    let mut out = Vec::with_capacity(points.len() + 1);
    for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
        let (p, q) = (side(*a), side(*b));
        if p >= 0.0 {
            out.push(*a);
        }
        if (p >= 0.0) != (q >= 0.0) {
            let t = p / (p - q);
            out.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(degrees: f64, at: [f64; 2], long: f64) -> (String, Tilted, bool) {
        let (sin, cos) = degrees.to_radians().sin_cos();
        ("word".into(), Tilted { origin: at, along: [cos, sin], down: [-sin, cos], size: [long, 10.0] }, false)
    }

    /// Whichever way a word runs, it is level on its strip, as large as it is, and where its box is on the page.
    #[test]
    fn a_strip_has_its_words_level() {
        for degrees in [15.0, -35.0, 90.0, 180.0, -90.0, 120.0] {
            let rows = vec![vec![word(degrees, [200.0, 200.0], 60.0)]];
            let strip = Strip::of(&rows, settled(way(&rows).unwrap()), [400.0, 500.0], 2.0).unwrap();
            let [l, t, r, b] = strip.rows[0][0].1;
            assert!((r - l - 120.0).abs() < 1e-6 && (b - t - 20.0).abs() < 1e-6, "{degrees}: {strip:?}");
            assert!(l > 0.0 && t > 0.0 && r < strip.size.0 as f64 && b < strip.size.1 as f64, "{degrees}: {strip:?}");
            let corner = strip.turn([0, 0]).askew([l, t]);
            assert!((corner[0] - 400.0).abs() < 1.0 && (corner[1] - 400.0).abs() < 1.0, "{degrees}: {corner:?}");
            // It goes on to the edge of the page, and no further than its band does.
            let end = strip.turn([0, 0]).askew([strip.size.0 as f64, 0.5 * (t + b)]);
            let outside = end[0] <= 60.0 || end[1] <= 60.0 || end[0] >= 740.0 || end[1] >= 940.0;
            assert!(outside, "{degrees}: ends at {end:?}");
        }
    }

    #[test]
    fn a_column_of_upright_letters_is_a_row_that_runs_down() {
        let level = |text: &str, at: [f64; 4]| (text.to_owned(), Tilted::level(at), false);
        let rows = column(&[vec![level("从上到下", [100.0, 50.0, 112.0, 98.0])], vec![level("排", [100.0, 99.0, 112.0, 111.0])]]).unwrap();
        assert_eq!(way(&rows), Some([0.0, 1.0]));
        let at = rows[0][0].1;
        assert_eq!((at.size, at.point([0.0, 12.0]), at.point([48.0, 0.0])), ([48.0, 12.0], [100.0, 50.0], [112.0, 98.0]));
        assert_eq!(column(&[vec![level("水平的", [100.0, 50.0, 136.0, 62.0])]]), None);
        assert_eq!(column(&[vec![level("tall", [100.0, 50.0, 112.0, 98.0])]]), None, "letters that aren't square lie on their side");
    }

    #[test]
    fn words_round_a_curve_run_no_one_way() {
        let round: Vec<_> = (0..6).map(|k| word(f64::from(k) * 20.0, [100.0 + 10.0 * f64::from(k), 100.0], 12.0)).collect();
        assert_eq!(way(&[round]), None);
        let letters: Vec<_> = (0..6).map(|k| word(f64::from(k) * 20.0, [100.0 + 10.0 * f64::from(k), 100.0 + f64::from(k * k)], 9.0)).collect();
        assert_eq!(way(&[letters]), None);
        let straight = vec![vec![word(30.0, [100.0, 100.0], 40.0), word(31.0, [140.0, 122.0], 40.0)]];
        let [x, y] = way(&straight).unwrap();
        assert!((y.atan2(x).to_degrees() - 30.5).abs() < 0.1);
    }

    #[test]
    fn a_direction_that_is_all_but_upright_is_upright() {
        assert_eq!(settled([0.01, -0.99995]), [0.0, -1.0]);
        assert_eq!(settled([-0.99995, 0.01]), [-1.0, 0.0]);
        let slanted = [0.8, 0.6];
        assert_eq!(settled(slanted), slanted);
        let more = turned(slanted, 0.01);
        assert!((more[1].atan2(more[0]) - 0.6f64.atan2(0.8) - 0.01).abs() < 1e-6);
    }
}
