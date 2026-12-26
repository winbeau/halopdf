//! A box that lies the way its text runs: a word, a line or a paragraph, on a page scanned askew, set along a slant or turned a
//! quarter. The one way a direction is told from the recognizer to the editor's caret, so that nobody guesses it again.

/// A rectangle in some space (a picture's pixels, a page's user or view space), with a side along the text in it.
///
/// Its own coordinates run from its corner at the start of the text's top: x along the text, y from its top to its bottom. They
/// have the space's scale. `down` is told apart from `along`, as in user space, whose y runs up, it is on the other side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tilted {
    /// The corner where the text's top starts.
    pub origin: [f64; 2],
    /// The way the text runs, one long.
    pub along: [f64; 2],
    /// The way from its top to its bottom, one long and square to `along`.
    pub down: [f64; 2],
    /// How long it is along the text, and how high.
    pub size: [f64; 2],
}

impl Default for Tilted {
    /// Nothing, at the start of a space whose y runs down: its own coordinates are that space's.
    fn default() -> Self {
        Tilted { origin: [0.0; 2], along: [1.0, 0.0], down: [0.0, 1.0], size: [0.0; 2] }
    }
}

impl Tilted {
    /// The level box from `left`, `top` to `right`, `bottom` in a space whose y runs down, as a picture's or a view's.
    pub fn level([left, top, right, bottom]: [f64; 4]) -> Tilted {
        Tilted { origin: [left, top], size: [right - left, bottom - top], ..Tilted::default() }
    }

    /// The level box from `left`, `bottom` to `right`, `top` in a space whose y runs up, as a page's user space.
    pub fn level_up([left, bottom, right, top]: [f64; 4]) -> Tilted {
        Tilted { origin: [left, top], along: [1.0, 0.0], down: [0.0, -1.0], size: [right - left, top - bottom] }
    }

    /// The box whose own coordinates run from `start` to `end` in those of `self`: a word in its line.
    pub fn part(&self, [x0, y0, x1, y1]: [f64; 4]) -> Tilted {
        Tilted { origin: self.point([x0, y0]), size: [x1 - x0, y1 - y0], ..*self }
    }

    /// Where a point given in the box's own coordinates is.
    pub fn point(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        [0, 1].map(|i| self.origin[i] + x * self.along[i] + y * self.down[i])
    }

    /// The box's own coordinates of `point`.
    pub fn own(&self, point: [f64; 2]) -> [f64; 2] {
        let [x, y] = [0, 1].map(|i| point[i] - self.origin[i]);
        [x * self.along[0] + y * self.along[1], x * self.down[0] + y * self.down[1]]
    }

    /// Its corners from the start of the top, on round the end of the top.
    pub fn corners(&self) -> [[f64; 2]; 4] {
        let [w, h] = self.size;
        [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]].map(|p| self.point(p))
    }

    pub fn centre(&self) -> [f64; 2] {
        self.point([0.5 * self.size[0], 0.5 * self.size[1]])
    }

    /// The upright box around it: least x, least y, most x, most y.
    pub fn bounds(&self) -> [f64; 4] {
        around(self.corners())
    }

    /// Whether `point` is in it or on its edge.
    pub fn contains(&self, point: [f64; 2]) -> bool {
        let [x, y] = self.own(point);
        (0.0..=self.size[0]).contains(&x) && (0.0..=self.size[1]).contains(&y)
    }

    /// It with `along` more at its start and its end, and `across` more at its top and its bottom.
    pub fn grown(&self, along: f64, across: f64) -> Tilted {
        self.part([-along, -across, self.size[0] + along, self.size[1] + across])
    }

    /// The least box that lies as this one does around it and `others`.
    pub fn with(&self, others: impl IntoIterator<Item = Tilted>) -> Tilted {
        let points = others.into_iter().flat_map(|other| other.corners()).map(|p| self.own(p));
        self.part(around([[0.0, 0.0], self.size].into_iter().chain(points)))
    }

    /// Where it is in another space, to which `to` takes points: one that turns, mirrors and scales, but does not skew.
    pub fn mapped(&self, to: impl Fn([f64; 2]) -> [f64; 2]) -> Tilted {
        let origin = to(self.origin);
        // A box of no size has a direction all the same.
        let side = |way: [f64; 2], long: f64| {
            let end = to([self.origin[0] + way[0], self.origin[1] + way[1]]);
            let [x, y] = [end[0] - origin[0], end[1] - origin[1]];
            let scale = x.hypot(y);
            if scale > 0.0 { ([x / scale, y / scale], long * scale) } else { (way, 0.0) }
        };
        let ((along, w), (down, h)) = (side(self.along, self.size[0]), side(self.down, self.size[1]));
        Tilted { origin, along, down, size: [w, h] }
    }

    /// Whether it lies as its space does, its text from left to right.
    pub fn is_level(&self) -> bool {
        self.along[0] > 0.0 && self.along[1].abs() < 1e-6
    }

    /// The angle in degrees, up to 180 either way, from the text of `self` to that of `other`, towards the bottom.
    pub fn degrees_to(&self, other: &Tilted) -> f64 {
        let dot = |a: [f64; 2], b: [f64; 2]| a[0] * b[0] + a[1] * b[1];
        dot(self.down, other.along).atan2(dot(self.along, other.along)).to_degrees()
    }

    /// Whether the two share more than an edge.
    pub fn overlaps(&self, other: &Tilted) -> bool {
        // Two boxes are apart when they are along a side of one of them.
        let apart = |a: &Tilted, b: &Tilted| {
            let [x0, y0, x1, y1] = around(b.corners().map(|p| a.own(p)));
            x0 >= a.size[0] || x1 <= 0.0 || y0 >= a.size[1] || y1 <= 0.0
        };
        !apart(self, other) && !apart(other, self)
    }
}

/// The upright box around `points`.
fn around(points: impl IntoIterator<Item = [f64; 2]>) -> [f64; 4] {
    points
        .into_iter()
        .fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, [x, y]| [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: &[f64], b: &[f64]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9)
    }

    /// 40 long and 10 high from (100, 50), falling by `degrees` in a space whose y runs down.
    fn slant(degrees: f64) -> Tilted {
        let (sin, cos) = degrees.to_radians().sin_cos();
        Tilted { origin: [100.0, 50.0], along: [cos, sin], down: [-sin, cos], size: [40.0, 10.0] }
    }

    #[test]
    fn a_level_box_is_the_rectangle_it_was_made_of() {
        let rect = [12.25, 7.5, 80.0, 19.75];
        let down = Tilted::level(rect);
        assert_eq!(down.bounds(), rect);
        assert_eq!(down.point([1.5, 2.0]), [13.75, 9.5]);
        assert!(down.is_level() && down.contains([12.25, 19.75]) && !down.contains([12.0, 10.0]));
        let up = Tilted::level_up(rect);
        assert_eq!(up.bounds(), rect);
        assert_eq!(up.origin, [12.25, 19.75], "the text's top is up");
        assert_eq!(Tilted::default().own([3.0, 4.0]), [3.0, 4.0]);
    }

    #[test]
    fn its_own_coordinates_run_along_the_text() {
        for degrees in [0.0, 2.0, -35.0, 90.0, 179.0] {
            let b = slant(degrees);
            for p in [[0.0, 0.0], [40.0, 10.0], [-3.0, 25.0]] {
                assert!(near(&b.own(b.point(p)), &p), "{degrees}");
            }
            assert!(b.contains(b.centre()) && !b.contains(b.point([20.0, 10.5])));
            assert!((slant(0.0).degrees_to(&b) - degrees).abs() < 1e-9);
        }
        assert!(near(&slant(90.0).bounds(), &[90.0, 50.0, 100.0, 90.0]));
    }

    #[test]
    fn boxes_are_put_together_the_way_the_first_lies() {
        let b = slant(-35.0);
        let all = b.with([b.part([50.0, 1.0, 70.0, 12.0])]);
        assert!(near(&all.size, &[70.0, 12.0]) && near(&all.origin, &b.origin));
        assert!(near(&b.grown(2.0, 3.0).size, &[44.0, 16.0]));
    }

    #[test]
    fn a_slanted_box_overlaps_only_what_it_lies_over() {
        let b = slant(45.0);
        // In the upright box around it, but beside it.
        let corner = Tilted::level([120.0, 50.0, 130.0, 60.0]);
        let [x0, y0, x1, y1] = b.bounds();
        assert!(x0 < 120.0 && y0 <= 50.0 && x1 > 125.0 && y1 > 60.0);
        assert!(!b.overlaps(&corner) && !corner.overlaps(&b));
        let on = Tilted::level([110.0, 65.0, 115.0, 70.0]);
        assert!(b.overlaps(&on) && on.overlaps(&b));
    }

    #[test]
    fn it_goes_to_another_space_with_its_text() {
        // Pixels to points of a page 300 high, twice as many pixels.
        let to_user = |[x, y]: [f64; 2]| [0.5 * x, 300.0 - 0.5 * y];
        let there = slant(30.0).mapped(to_user);
        assert!(near(&there.size, &[20.0, 5.0]) && near(&there.origin, &[50.0, 275.0]));
        assert!(there.along[1] < 0.0 && there.down[1] < 0.0, "it falls, and its bottom is below: {there:?}");
        for p in [[0.0, 0.0], [40.0, 10.0]] {
            assert!(near(&there.point([0.5 * p[0], 0.5 * p[1]]), &to_user(slant(30.0).point(p))));
        }
        let empty = Tilted { size: [0.0, 10.0], ..slant(30.0) };
        assert!(near(&empty.mapped(to_user).along, &there.along));
    }
}
