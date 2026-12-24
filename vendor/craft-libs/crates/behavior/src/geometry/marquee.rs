//! The Ui-free rules of a marquee drag: [`MarqueeGesture`], the options bar's [`Constraint`], and the
//! pixel rectangles a marquee selects.

use kurbo::{Point, Rect};

/// The options bar's marquee style. Serialises camelCase (`"free"`, `{"ratio": [1, 1]}`,
/// `{"size": [64, 64]}`) for the tools' persisted settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum Constraint {
    /// Sized by the drag; ⇧ makes it square.
    #[default]
    Free,
    /// Width and height keep the ratio `(w, h)`; the larger drag extent wins.
    Ratio(f64, f64),
    /// A fixed size `(w, h)` in document units: the drag positions it. The marquee begins at
    /// the press and follows the pointer, and a click places it there.
    Size(f64, f64),
}

impl Constraint {
    /// The corners of the marquee dragged from `start` to `end`: the style applied, ⇧ (`square`)
    /// making it square when free, ⌥ (`centre`) drawing it from the centre. For a sized marquee
    /// drawn from the centre the drag is the half extent; a fixed size is positioned at `end`,
    /// centred on it with ⌥.
    pub(in crate) fn corners(self, start: Point, end: Point, square: bool, centre: bool) -> (Point, Point) {
        if let Constraint::Size(w, h) = self {
            let (w, h) = (w.max(1.0), h.max(1.0));
            let a = if centre { Point::new(end.x - w / 2.0, end.y - h / 2.0) } else { end };
            return (a, Point::new(a.x + w, a.y + h));
        }
        let (dx, dy) = (end.x - start.x, end.y - start.y);
        let (sx, sy) = (if dx < 0.0 { -1.0 } else { 1.0 }, if dy < 0.0 { -1.0 } else { 1.0 });
        let e = match self {
            Constraint::Ratio(w, h) if w > 0.0 && h > 0.0 => {
                let k = (dx.abs() / w).max(dy.abs() / h);
                Point::new(start.x + sx * k * w, start.y + sy * k * h)
            }
            _ if square => {
                let m = dx.abs().max(dy.abs());
                Point::new(start.x + sx * m, start.y + sy * m)
            }
            _ => end,
        };
        if !centre {
            return (start, e);
        }
        let (dx, dy) = (e.x - start.x, e.y - start.y);
        (Point::new(start.x - dx, start.y - dy), Point::new(start.x + dx, start.y + dy))
    }
}

/// A square marquee's pixel rectangle `r`, as [`marquee_pixels`] returns it, with equal sides.
/// Snapping each axis on its own made one side a pixel longer than the other when the press sat
/// between pixels (a ⇧ drag read 101 × 102). The shorter side grows to the longer one, away from
/// the press point `start` towards `end`, so the square still covers every pixel the drag
/// touched.
pub(in crate) fn square_pixels(r: Rect, start: Point, end: Point) -> Rect {
    let n = r.width().max(r.height());
    let grow = |lo: f64, hi: f64, from: f64, to: f64| {
        let d = (n - (hi - lo)).max(0.0);
        if to < from { (lo - d, hi) } else { (lo, hi + d) }
    };
    let (x0, x1) = grow(r.x0, r.x1, start.x, end.x);
    let (y0, y1) = grow(r.y0, r.y1, start.y, end.y);
    Rect::new(x0, y0, x1, y1)
}

