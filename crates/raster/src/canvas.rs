//! The vello_cpu scene a page is drawn into, kept to a budget.
//!
//! vello_cpu stores the coverage of every path's edges until the scene is rendered, and refers to it
//! by an index of 31 bits: a page that paints the same content millions of times over takes gigabytes
//! and then panics (PDFBOX-5415's map page drew one form 2^22 times). [`Canvas`] works out, before a
//! path reaches vello_cpu, the most coverage it can store, and leaves out what does not fit.
//!
//! It also expands strokes itself, because kurbo gives some strokes an outline with NaN in it, which
//! vello_cpu drops whole (see [`expand_stroke`]), and paints images in columns, because vello_cpu
//! loses its place in a wide one (see [`COLUMN`]).

use kurbo::{Affine, BezPath, PathEl, Point, Rect, Shape, Stroke, StrokeCtx, StrokeOpts};
use vello_cpu::peniko::{BlendMode, Fill};
use vello_cpu::{Mask, PaintType, Pixmap, PixmapMut, RenderContext, RenderSettings, Resources};

/// The most coverage values a scene keeps: vello_cpu's index reaches 2^31, and the rest is left for
/// what [`Canvas`] cannot foresee (a flattened curve may stray over a tile's border).
const MAX_COVERAGE: usize = 3 << 29;

/// The side of the square tiles vello_cpu stores coverage in, in pixels, and how many values each has.
const TILE: f64 = 4.0;
const TILE_VALUES: usize = 16;

/// What each path costs besides its coverage. vello_cpu keeps about 500 bytes for one, however small,
/// so the budget ends at 12 million paths: they take less memory than the coverage it allows does.
const PATH_COST: usize = 128;

/// The width of the columns images are painted in, in tiles: 256 pixels.
///
/// vello_cpu finds the first sample of a row and then adds the step from pixel to pixel in `f32`, so
/// the rounding errors add up: 2800 pixels into a row of a scan at 600 dpi they reach a third of a
/// sample, which is a pixel when the scan is enlarged, and the next tile of the page starts without
/// them. In a column the row starts anew. (vello_cpu 0.0.8 painted everything in such columns.)
const COLUMN: usize = 64;

/// How far, in pixels, a point may be from where vello_cpu puts it (it rounds to `f32`).
const NUDGE: f64 = 0.01;

/// vello_cpu's flattening tolerance, in pixels.
const TOLERANCE: f64 = 0.25;

/// A vello_cpu scene that keeps to a budget of coverage values. Its methods are those of
/// [`RenderContext`] with the same names.
#[doc(hidden)]
#[derive(Debug)]
pub struct Canvas {
    ctx: RenderContext,
    strokes: StrokeCtx,
    /// The clip paths in force, each cut to the ones before it.
    clips: Vec<Extent>,
    /// The most coverage the scene's paths can have stored, and [`PATH_COST`] for each.
    coverage: usize,
    max_coverage: usize,
    coverage_full: bool,
}

impl Canvas {
    /// An empty scene of `width` × `height` pixels.
    pub fn new(width: u16, height: u16) -> Self {
        Self {
            ctx: RenderContext::new_with(width, height, RenderSettings { num_threads: 0, ..RenderSettings::default() }),
            strokes: StrokeCtx::default(),
            clips: Vec::new(),
            coverage: 0,
            max_coverage: MAX_COVERAGE,
            coverage_full: false,
        }
    }

    /// Keeps the scene to `max` coverage values, or to [`MAX_COVERAGE`] if that is less.
    /// Kept across [`reset`](Self::reset).
    pub fn set_max_coverage(&mut self, max: usize) {
        self.max_coverage = max.min(MAX_COVERAGE);
    }

    /// Whether paths were left out of the scene because its coverage was full.
    pub fn coverage_full(&self) -> bool {
        self.coverage_full
    }

    /// Whether there is room for one more path, which covers at most the whole canvas (twice, to be
    /// safe). Once there isn't, every later path is left out too.
    fn has_room(&mut self) -> bool {
        let surface = usize::from(self.ctx.width()) * usize::from(self.ctx.height());
        let room = self.coverage.saturating_add(surface.saturating_mul(2)) < self.max_coverage;
        self.coverage_full |= !room;
        room
    }

    /// The part of the canvas `path` can store coverage in, or `None` when it paints no pixel.
    fn painted(&self, path: &BezPath) -> Option<Extent> {
        let extent = Extent::of(path, *self.ctx.transform(), self.ctx.width(), self.ctx.height())?;
        match self.clips.last() {
            Some(clip) => extent.within(clip),
            None => Some(extent),
        }
    }

    /// Fills `path` with the current paint and fill rule.
    pub fn fill_path(&mut self, path: &BezPath) {
        if self.has_room()
            && let Some(extent) = self.painted(path)
        {
            self.draw(extent, |ctx| ctx.fill_path(path));
        }
    }

    /// Fills `rect` with the current paint.
    pub fn fill_rect(&mut self, rect: &Rect) {
        if self.has_room()
            && let Some(extent) = self.painted(&rect.to_path(TOLERANCE))
        {
            self.draw(extent, |ctx| ctx.fill_rect(rect));
        }
    }

    /// Draws with `fill`, which covers `extent`: an image in columns, anything else at once.
    fn draw(&mut self, extent: Extent, fill: impl Fn(&mut RenderContext)) {
        let columns = extent.x0 / COLUMN..=(extent.x1 - 1) / COLUMN;
        if columns.start() == columns.end() || !matches!(self.ctx.paint(), PaintType::Image(_)) {
            self.coverage += PATH_COST + extent.values();
            fill(&mut self.ctx);
            return;
        }
        let transform = *self.ctx.transform();
        for column in columns {
            let (x0, x1) = (column * COLUMN, (column + 1) * COLUMN);
            // vello_cpu stores the right edge of a rectangle that ends between tiles in the next one.
            let clip = Extent { x0, y0: 0, x1: x1 + 1, y1: usize::MAX, edges: 0, rectangle: true };
            self.coverage += PATH_COST + extent.within(&clip).map_or(0, |part| part.values());
            self.ctx.set_transform(Affine::IDENTITY);
            self.ctx.push_clip_rect(&Rect::new(x0 as f64 * TILE, 0.0, x1 as f64 * TILE, f64::from(self.ctx.height())));
            self.ctx.set_transform(transform);
            fill(&mut self.ctx);
            self.ctx.pop_clip();
        }
    }

    /// Strokes `path` with the current paint and stroke.
    pub fn stroke_path(&mut self, path: &BezPath) {
        if !self.has_room() {
            return;
        }
        let [a, _, _, d, _, _] = self.ctx.transform().as_coeffs();
        // As vello_cpu works it out.
        let tolerance = TOLERANCE / a.abs().max(d.abs()).max(1.0);
        let mut strokes = std::mem::take(&mut self.strokes);
        expand_stroke(path, self.ctx.stroke(), tolerance, &mut strokes);
        let rule = *self.ctx.fill_rule();
        self.ctx.set_fill_rule(Fill::NonZero);
        self.fill_path(strokes.output());
        self.ctx.set_fill_rule(rule);
        self.strokes = strokes;
    }

    /// Cuts what is painted from here to [`pop_clip_path`](Self::pop_clip_path) to `path`.
    pub fn push_clip_path(&mut self, path: &BezPath) {
        self.clips.push(self.painted(path).unwrap_or(Extent::NOTHING));
        self.ctx.push_clip_path(path);
    }

    /// Ends the last clip path.
    pub fn pop_clip_path(&mut self) {
        if self.clips.pop().is_some() {
            self.ctx.pop_clip();
        }
    }

    /// Starts a layer cut to `clip`. Without room for the clip the layer goes unclipped: nothing can
    /// be drawn into it any more either.
    pub fn push_clip_layer(&mut self, clip: &BezPath) {
        if self.has_room() {
            self.coverage += PATH_COST + self.painted(clip).map_or(0, |extent| extent.values());
            self.ctx.push_clip_layer(clip);
        } else {
            self.push_layer(None, None, None);
        }
    }

    /// Starts a layer.
    pub fn push_layer(&mut self, blend_mode: Option<BlendMode>, opacity: Option<f32>, mask: Option<Mask>) {
        self.ctx.push_layer(None, blend_mode, opacity, mask, None);
    }

    /// Ends the last layer.
    pub fn pop_layer(&mut self) {
        self.ctx.pop_layer();
    }

    /// Empties the scene and puts back the initial state.
    pub fn reset(&mut self) {
        self.ctx.reset();
        self.clips.clear();
        self.coverage = 0;
        self.coverage_full = false;
    }

    /// Draws the scene into `pixmap`, replacing what it held.
    pub fn render_to_pixmap(&self, pixmap: &mut Pixmap) {
        self.ctx.render(pixmap, &mut Resources::new());
    }

    /// Draws the scene into rows of premultiplied RGBA8 pixels of the canvas's size, replacing what they held.
    /// A buffer of another length is left alone.
    pub fn render_to_buffer(&self, buffer: &mut [u8]) {
        if let Some(target) = PixmapMut::new(self.ctx.width(), self.ctx.height(), buffer) {
            self.ctx.render(target, &mut Resources::new());
        }
    }

    pub(crate) fn width(&self) -> u16 {
        self.ctx.width()
    }

    pub(crate) fn height(&self) -> u16 {
        self.ctx.height()
    }

    /// Sets what paths are painted with.
    pub fn set_paint(&mut self, paint: impl Into<PaintType>) {
        self.ctx.set_paint(paint);
    }

    pub(crate) fn set_paint_transform(&mut self, transform: Affine) {
        self.ctx.set_paint_transform(transform);
    }

    pub(crate) fn transform(&self) -> &Affine {
        self.ctx.transform()
    }

    pub(crate) fn set_transform(&mut self, transform: Affine) {
        self.ctx.set_transform(transform);
    }

    pub(crate) fn stroke(&self) -> &Stroke {
        self.ctx.stroke()
    }

    pub(crate) fn set_stroke(&mut self, stroke: Stroke) {
        self.ctx.set_stroke(stroke);
    }

    pub(crate) fn fill_rule(&self) -> &Fill {
        self.ctx.fill_rule()
    }

    pub(crate) fn set_fill_rule(&mut self, rule: Fill) {
        self.ctx.set_fill_rule(rule);
    }

    pub(crate) fn blend_mode(&self) -> BlendMode {
        self.ctx.blend_mode()
    }

    pub(crate) fn set_blend_mode(&mut self, mode: BlendMode) {
        self.ctx.set_blend_mode(mode);
    }

    pub(crate) fn set_mask(&mut self, mask: Option<Mask>) {
        match mask {
            Some(mask) => self.ctx.set_mask(mask),
            None => self.ctx.reset_mask(),
        }
    }

    pub(crate) fn set_aliasing_threshold(&mut self, threshold: Option<u8>) {
        self.ctx.set_aliasing_threshold(threshold);
    }
}

/// The part of the canvas a path can store coverage in, in tiles.
#[derive(Clone, Copy, Debug)]
struct Extent {
    /// The first column and row, and the ones after the last.
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    /// How many tiles the path's edges can pass through: coverage is stored for those alone.
    edges: usize,
    /// Whether the path is a rectangle with sides along the canvas's, so its edges are those of the box.
    rectangle: bool,
}

impl Extent {
    const NOTHING: Self = Self { x0: 0, y0: 0, x1: 0, y1: 0, edges: 0, rectangle: false };

    /// The extent of `path` filled with `transform`; `None` when it lies off the canvas or has no area.
    ///
    /// The tiles a line passes through are the one it starts in and one more for every border it
    /// crosses. A curve crosses a border at most as often as the lines through its control points do,
    /// wherever on the border they cross it.
    fn of(path: &BezPath, transform: Affine, width: u16, height: u16) -> Option<Self> {
        let (width, height) = (f64::from(width), f64::from(height));
        let mut edges = Edges { width, height, tiles: 0, lines: 0, along_axes: true };
        let mut bounds = Rect::new(f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        let (mut start, mut last) = (Point::ORIGIN, Point::ORIGIN);
        let mut finite = true;
        for el in path.elements() {
            let mut points = [last; 4];
            let controls: &[Point] = match el {
                PathEl::MoveTo(p) => {
                    // Filling closes a subpath that was left open.
                    edges.curve(&[last, start]);
                    let p = transform * *p;
                    finite &= p.is_finite();
                    bounds = bounds.union_pt(p);
                    edges.tiles += 1;
                    (start, last) = (p, p);
                    continue;
                }
                PathEl::ClosePath => {
                    edges.curve(&[last, start]);
                    last = start;
                    continue;
                }
                PathEl::LineTo(p) => &[*p],
                PathEl::QuadTo(p1, p2) => &[*p1, *p2],
                PathEl::CurveTo(p1, p2, p3) => &[*p1, *p2, *p3],
            };
            let points = &mut points[..=controls.len()];
            for (point, p) in points[1..].iter_mut().zip(controls) {
                *point = transform * *p;
                finite &= point.is_finite();
                bounds = bounds.union_pt(*point);
                last = *point;
            }
            edges.curve(points);
        }
        edges.curve(&[last, start]);

        // vello_cpu decides what a path with an endless coordinate covers: anything up to the canvas.
        let bounds = if finite { bounds } else { Rect::new(0.0, 0.0, width, height) };
        // A path without points has the empty box it started with.
        let on_canvas = bounds.x0 < width + 1.0 && bounds.x1 > -1.0 && bounds.y0 < height + 1.0 && bounds.y1 > -1.0;
        if !(on_canvas && bounds.x1 > bounds.x0 && bounds.y1 > bounds.y0) {
            return None;
        }
        let (x0, x1) = (tile(bounds.x0 - NUDGE, width), tile(bounds.x1 + NUDGE, width) + 1);
        let (y0, y1) = (tile(bounds.y0 - NUDGE, height), tile(bounds.y1 + NUDGE, height) + 1);
        let rectangle = finite && edges.along_axes && edges.lines <= 4;
        let edges = if finite { edges.tiles } else { usize::MAX };
        Some(Self { x0, y0, x1, y1, edges, rectangle }.settled())
    }

    /// Limits the edges to the tiles there are. A rectangle's are those around it, wherever the canvas
    /// or a clip cuts it: vello_cpu cuts it first and then stores the edges of what is left.
    fn settled(self) -> Self {
        let (columns, rows) = (self.x1 - self.x0, self.y1 - self.y0);
        let edges = if self.rectangle { 2 * (columns + rows) } else { self.edges };
        Self { edges: edges.min(columns * rows), ..self }
    }

    /// This path cut to `clip`; `None` when they do not meet. Coverage is stored where either has an
    /// edge inside the other.
    fn within(self, clip: &Self) -> Option<Self> {
        let (x0, y0) = (self.x0.max(clip.x0), self.y0.max(clip.y0));
        let (x1, y1) = (self.x1.min(clip.x1), self.y1.min(clip.y1));
        if x0 >= x1 || y0 >= y1 {
            return None;
        }
        let common = Self { x0, y0, x1, y1, edges: self.edges, rectangle: self.rectangle }.settled();
        if self.rectangle && clip.rectangle {
            return Some(common);
        }
        let clip_edges = if clip.rectangle {
            // The sides of the clip that pass through what the two have in common.
            let columns = usize::from(clip.x0 == x0) + usize::from(clip.x1 == x1);
            let rows = usize::from(clip.y0 == y0) + usize::from(clip.y1 == y1);
            columns * (y1 - y0) + rows * (x1 - x0)
        } else {
            clip.edges
        };
        Some(Self { edges: common.edges.saturating_add(clip_edges), rectangle: false, ..common }.settled())
    }

    /// The most coverage values the path can store.
    fn values(&self) -> usize {
        self.edges.saturating_mul(TILE_VALUES)
    }
}

/// The tile a coordinate lies in, on a side of `size` pixels; the borders for one outside it.
fn tile(v: f64, size: f64) -> usize {
    // Within 0 and u16::MAX / 4, and 0 for NaN.
    (v.clamp(0.0, size) / TILE) as usize
}

/// Counts the tiles a path's lines and curves pass through.
struct Edges {
    width: f64,
    height: f64,
    tiles: usize,
    lines: usize,
    along_axes: bool,
}

impl Edges {
    /// A line, or a curve with its control points.
    fn curve(&mut self, points: &[Point]) {
        self.along_axes &= points.len() == 2;
        // Above, below and to the right of the canvas nothing is stored. To the left each row may be,
        // for what the path encloses.
        let off_canvas =
            points.iter().all(|p| p.x > self.width + 1.0) || points.iter().all(|p| p.y > self.height + 1.0) || points.iter().all(|p| p.y < -1.0);
        for line in points.windows(2) {
            let &[a, b] = line else { continue };
            if a == b {
                continue;
            }
            self.lines += 1;
            self.along_axes &= a.x == b.x || a.y == b.y;
            if off_canvas {
                continue;
            }
            // A line that comes from outside starts in a tile the one before it did not end in.
            let inside = a.x >= 0.0 && a.x <= self.width && a.y >= 0.0 && a.y <= self.height;
            let columns = tile(a.x.max(b.x) + NUDGE, self.width) - tile(a.x.min(b.x) - NUDGE, self.width);
            let rows = tile(a.y.max(b.y) + NUDGE, self.height) - tile(a.y.min(b.y) - NUDGE, self.height);
            self.tiles = self.tiles.saturating_add(usize::from(!inside) + columns + rows);
        }
    }
}

/// The outline of `path` stroked with `style`, left in `strokes`.
///
/// kurbo can put NaN into the outline of a curve that is nearly a line (all control points within a
/// rounding error of the chord), and into the offset of a cubic whose second control point is its end
/// point (as `y` builds); filling then drops the whole outline. Such a path is stroked again with
/// those curves replaced ([`strokable`]). A finite outline is left as kurbo made it.
fn expand_stroke(path: &BezPath, style: &Stroke, tolerance: f64, strokes: &mut StrokeCtx) {
    let options = StrokeOpts::default();
    kurbo::stroke_with(path, style, &options, tolerance, strokes);
    if !strokes.output().is_finite() {
        kurbo::stroke_with(&strokable(path, tolerance), style, &options, tolerance, strokes);
    }
}

/// `path` with each curve whose control points all lie within `tolerance` of its chord replaced by a
/// line to its end point, and each other cubic whose second control point is its end point given a
/// short end handle instead ([`open_zero_end_handle`]).
fn strokable(path: &BezPath, tolerance: f64) -> BezPath {
    let mut out = BezPath::new();
    let (mut start, mut last) = (Point::ORIGIN, Point::ORIGIN);
    for el in path.elements() {
        let el = match *el {
            PathEl::QuadTo(p1, p2) if near_segment(p1, last, p2, tolerance) => PathEl::LineTo(p2),
            PathEl::CurveTo(p1, p2, p3) if near_segment(p1, last, p3, tolerance) && near_segment(p2, last, p3, tolerance) => PathEl::LineTo(p3),
            PathEl::CurveTo(p1, p2, p3) => PathEl::CurveTo(p1, open_zero_end_handle(last, p1, p2, p3, tolerance), p3),
            el => el,
        };
        match el {
            PathEl::MoveTo(p) => (start, last) = (p, p),
            PathEl::LineTo(p) | PathEl::QuadTo(_, p) | PathEl::CurveTo(_, _, p) => last = p,
            PathEl::ClosePath => last = start,
        }
        out.push(el);
    }
    out
}

/// The second control point of the cubic `p0 p1 p2 p3`, moved `tolerance` towards `p1` (or `p0` when
/// `p1` is that close too) when it sits on the end point `p3`, as a `y` curve's does.
///
/// There the curve's derivative vanishes at its end. kurbo finds the cusps of a wide stroke's offset
/// curve with a root search on the curvature, which grows without bound towards such an end; at some
/// widths the search returns the end point itself, and the unit tangent kurbo takes there is `0 / 0`.
/// Only an exact zero does this: a handle even 1e-9 long strokes finitely, as does a first control
/// point on the start point (`v`). The curve moves by at most `4 / 9 * tolerance`.
fn open_zero_end_handle(p0: Point, p1: Point, p2: Point, p3: Point, tolerance: f64) -> Point {
    if p2 != p3 {
        return p2;
    }
    [p1, p0].into_iter().map(|q| q - p3).find(|v| v.hypot() > tolerance).map_or(p2, |v| p3 + v * (tolerance / v.hypot()))
}

/// Whether `p` is within `tolerance` of the segment from `a` to `b`. False for non-finite input.
fn near_segment(p: Point, a: Point, b: Point, tolerance: f64) -> bool {
    let ab = b - a;
    let len2 = ab.hypot2();
    let t = if len2 > 0.0 { ((p - a).dot(ab) / len2).clamp(0.0, 1.0) } else { 0.0 };
    (p - (a + ab * t)).hypot() <= tolerance
}

#[cfg(test)]
mod tests {
    use super::{Canvas, Extent, MAX_COVERAGE, PATH_COST, TOLERANCE, expand_stroke};
    use kurbo::{Affine, BezPath, Cap, Circle, Join, Point, Rect, Shape, Stroke, StrokeCtx};
    use std::fmt::Write;
    use std::sync::Arc;
    use vello_cpu::color::palette::css::RED;
    use vello_cpu::peniko::{Compose, Extend, ImageAlphaType, ImageQuality, ImageSampler, Mix};
    use vello_cpu::{Image, ImageSource, PixelMetadata, Pixmap, RenderContext};

    /// Counts the coverage values in the debug output of a [`RenderContext`]: it does not say how
    /// many it stores in any other way.
    #[derive(Default)]
    struct Stored {
        /// What was written last, to recognize where the values begin.
        tail: String,
        scene: bool,
        values: bool,
        count: usize,
    }

    impl Write for Stored {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            for c in s.chars() {
                if self.values {
                    match c {
                        ']' => (self.values, self.scene) = (false, false),
                        ' ' | ',' => self.tail.clear(),
                        _ if self.tail.is_empty() => {
                            self.count += 1;
                            self.tail.push(c);
                        }
                        _ => {}
                    }
                    continue;
                }
                if self.tail.len() > 200 {
                    // Leaves more than either of the texts looked for below.
                    self.tail.drain(..100);
                }
                self.tail.push(c);
                self.scene |= self.tail.ends_with(" strip_storage: StripStorage {");
                if self.scene && self.tail.ends_with(" alphas: [") {
                    self.values = true;
                    self.tail.clear();
                }
            }
            Ok(())
        }
    }

    fn stored(ctx: &RenderContext) -> usize {
        let mut stored = Stored::default();
        write!(stored, "{ctx:?}").expect("counting does not fail");
        stored.count
    }

    #[test]
    fn stored_coverage_is_counted_from_the_debug_output() {
        let mut canvas = Canvas::new(100, 100);
        assert_eq!(stored(&canvas.ctx), 0);
        // One tile, then the 4 + 4 + 2 + 2 tiles around a square of 4 × 4.
        canvas.fill_rect(&Rect::new(1.0, 1.0, 2.0, 2.0));
        assert_eq!(stored(&canvas.ctx), 16);
        canvas.fill_rect(&Rect::new(1.0, 1.0, 15.0, 15.0));
        assert_eq!(stored(&canvas.ctx), 16 * 13);
        canvas.push_clip_path(&Rect::new(0.0, 0.0, 8.0, 8.0).to_path(0.1));
        assert_eq!(stored(&canvas.ctx), 16 * 13, "a clip path is not part of the scene");
    }

    /// Numbers that look random and are the same every time.
    struct Dice(u64);

    impl Dice {
        fn below(&mut self, n: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 % n
        }

        /// A coordinate in `from`..`to`; one in four on the border of a tile, where rounding tells.
        fn coordinate(&mut self, from: i32, to: i32) -> f64 {
            let v = f64::from(from) + self.below(((to - from) * 1000) as u64) as f64 / 1000.0;
            if self.below(4) == 0 { (v / 4.0).round() * 4.0 } else { v }
        }

        fn point(&mut self, near: Point, reach: i32) -> Point {
            near + (self.coordinate(-reach, reach), self.coordinate(-reach, reach))
        }

        fn path(&mut self, size: i32) -> BezPath {
            let mut path = BezPath::new();
            let reach = [3, 20, 2 * size][self.below(3) as usize];
            for _ in 0..=self.below(3) {
                let mut p = Point::new(self.coordinate(-size, 2 * size), self.coordinate(-size, 2 * size));
                path.move_to(p);
                for _ in 0..1 + self.below(12) {
                    let (p1, p2, p3) = (self.point(p, reach), self.point(p, reach), self.point(p, reach));
                    match self.below(4) {
                        0 => path.quad_to(p1, p3),
                        1 => path.curve_to(p1, p2, p3),
                        _ => path.line_to(p3),
                    }
                    p = p3;
                }
                if self.below(2) == 0 {
                    path.close_path();
                }
            }
            path
        }
    }

    /// The budget holds only if no path ever stores more than the canvas worked out for it.
    #[test]
    fn no_path_stores_more_coverage_than_is_worked_out_for_it() {
        let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
        let mut kept = 0;
        for round in 0..20_000 {
            let size = 1 + dice.below(200) as i32;
            let mut canvas = Canvas::new(size as u16, 1 + dice.below(200) as u16);
            canvas.set_paint(RED);
            for _ in 0..dice.below(3) {
                let clip = if dice.below(2) == 0 {
                    dice.path(size)
                } else {
                    Rect::from_points(dice.point(Point::ORIGIN, size), dice.point(Point::ORIGIN, size)).to_path(0.1)
                };
                canvas.push_clip_path(&clip);
            }
            let path = dice.path(size);
            canvas.set_transform(match dice.below(3) {
                0 => Affine::rotate(dice.coordinate(0, 6)),
                1 => Affine::scale(dice.coordinate(0, 3)),
                _ => Affine::IDENTITY,
            });
            match dice.below(3) {
                0 => {
                    let join = [Join::Miter, Join::Round, Join::Bevel][dice.below(3) as usize];
                    canvas.set_stroke(
                        Stroke::new(dice.coordinate(0, 9)).with_join(join).with_caps([Cap::Butt, Cap::Round, Cap::Square][dice.below(3) as usize]),
                    );
                    canvas.stroke_path(&path);
                }
                1 => canvas.fill_rect(&path.bounding_box()),
                _ => canvas.fill_path(&path),
            }
            let stored = stored(&canvas.ctx);
            let worked_out = canvas.coverage.saturating_sub(PATH_COST);
            assert!(stored <= worked_out, "round {round}: {stored} values stored, {worked_out} worked out for {path:?}");
            kept += stored;
        }
        assert!(kept > 1_000_000, "the paths do reach the canvas: {kept} values");
    }

    /// What is worked out for a page of text and lines is near what it stores, so an ordinary page does
    /// not run out of its budget early.
    #[test]
    fn a_page_of_text_is_worked_out_closely() {
        let mut canvas = Canvas::new(1000, 1400);
        canvas.push_clip_path(&Rect::new(0.0, 0.0, 1000.0, 1400.0).to_path(0.1));
        // An "o" of 11 pixels, as the letters of a page on the screen are.
        let mut letter = Circle::new((6.0, 6.0), 5.7).to_path(0.1);
        letter.extend(Circle::new((6.0, 6.0), 4.1).to_path(0.1).reverse_subpaths().iter());
        for line in 0..60 {
            for column in 0..70 {
                canvas.set_transform(Affine::translate((f64::from(column) * 13.3 + 20.2, f64::from(line) * 21.7 + 30.1)));
                canvas.fill_path(&letter);
            }
            canvas.set_transform(Affine::IDENTITY);
            canvas.fill_rect(&Rect::new(20.0, f64::from(line) * 21.7 + 46.3, 960.0, f64::from(line) * 21.7 + 47.1));
        }
        let (stored, worked_out) = (stored(&canvas.ctx), canvas.coverage - 60 * 71 * PATH_COST);
        assert!(stored <= worked_out && worked_out < 2 * stored, "{worked_out} values worked out for {stored}");
    }

    /// A path that paints nothing is not handed on: vello_cpu would keep a record of each.
    #[test]
    fn paths_off_the_canvas_or_the_clip_cost_nothing() {
        let mut canvas = Canvas::new(100, 100);
        canvas.fill_rect(&Rect::new(200.0, 0.0, 300.0, 50.0));
        canvas.fill_rect(&Rect::new(10.0, 10.0, 10.0, 50.0));
        canvas.fill_path(&BezPath::new());
        canvas.push_clip_path(&Rect::new(0.0, 0.0, 20.0, 20.0).to_path(0.1));
        canvas.fill_rect(&Rect::new(40.0, 40.0, 60.0, 60.0));
        canvas.push_clip_path(&Rect::new(50.0, 50.0, 70.0, 70.0).to_path(0.1));
        canvas.fill_rect(&Rect::new(0.0, 0.0, 100.0, 100.0));
        assert_eq!(canvas.coverage, 0);
        canvas.pop_clip_path();
        canvas.fill_rect(&Rect::new(0.0, 0.0, 100.0, 100.0));
        assert!(canvas.coverage > 0, "the outer clip is in force again");
        // The end of a clip that was never pushed is ignored.
        canvas.pop_clip_path();
        canvas.pop_clip_path();
    }

    #[test]
    fn a_path_with_an_endless_coordinate_counts_as_the_whole_canvas() {
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut path = BezPath::new();
            path.move_to((10.0, 10.0));
            path.line_to((v, 20.0));
            path.line_to((10.0, 30.0));
            let extent = Extent::of(&path, Affine::IDENTITY, 100, 100).expect("may paint");
            assert!(extent.values() >= 100 * 100, "{extent:?}");
            let mut canvas = Canvas::new(100, 100);
            canvas.fill_path(&path);
            canvas.stroke_path(&path);
            canvas.render_to_pixmap(&mut Pixmap::new(100, 100));
        }
    }

    #[test]
    fn a_larger_budget_than_vello_can_index_is_not_taken() {
        let mut canvas = Canvas::new(10, 10);
        canvas.set_max_coverage(usize::MAX);
        assert_eq!(canvas.max_coverage, MAX_COVERAGE);
        canvas.coverage = MAX_COVERAGE - 1;
        canvas.fill_rect(&Rect::new(1.0, 1.0, 5.0, 5.0));
        assert!(canvas.coverage_full());
        assert_eq!(stored(&canvas.ctx), 0, "the path is left out");
        // The index still reaches past what the last path may add, on the largest canvas pages are drawn on.
        assert!(MAX_COVERAGE + 8192 * 8192 < 1 << 31);
    }

    /// The outline `path` gets, or `None` when filling would drop it.
    fn outline(path: &BezPath, style: &Stroke) -> Option<BezPath> {
        let mut strokes = StrokeCtx::default();
        expand_stroke(path, style, TOLERANCE, &mut strokes);
        strokes.output().is_finite().then(|| strokes.output().clone())
    }

    /// An outline in an Illustrator file (#4907) has a cubic whose control points are all equal and
    /// 0.001 from its start. kurbo gives that curve a join with NaN, which made the whole outline
    /// disappear. The trigger depends on these exact coordinates.
    #[test]
    fn a_tiny_degenerate_cubic_does_not_drop_the_stroke() {
        let mut path = BezPath::new();
        path.move_to((0.0, 0.0));
        path.line_to((73.763, -0.536));
        let p = Point::new(73.764, -0.536);
        path.curve_to(p, p, p);
        let bounds = outline(&path, &Stroke::new(0.34)).expect("the stroke was dropped").bounding_box();
        assert!(bounds.x1 > 73.0 && bounds.x0 < 1.0, "{bounds:?}");
    }

    /// A file in the PDFBox issue tracker strokes "XX" outlines at 32 pt whose subpaths include `y`
    /// curves (the second control point on the end point, so the end tangent vanishes), and at 16, 32
    /// and 63 pt kurbo's offset of one of them came back with NaN, so the whole outline was dropped.
    /// These exact coordinates are the trigger. `v` (the first control point on the start point) is
    /// the mirrored case, which kurbo strokes finitely; it is checked as a guard.
    #[test]
    fn a_wide_stroke_of_a_curve_with_a_zero_end_tangent_is_drawn() {
        let (a, b, e) = (Point::new(21.4166, 234.5928), Point::new(18.9478, 236.3428), Point::new(20.8697, 238.4209));
        let mut y = BezPath::new();
        y.move_to(a);
        y.curve_to(Point::new(19.9009, 236.0303), b, b);
        y.curve_to(Point::new(19.2603, 238.4209), e, e);
        let mut v = BezPath::new();
        v.move_to(e);
        v.curve_to(e, Point::new(19.2603, 238.4209), b);
        v.curve_to(b, Point::new(19.9009, 236.0303), a);
        let mut failures = Vec::new();
        for (name, path) in [("y", &y), ("v", &v)] {
            for width in 1..=64 {
                for join in [Join::Miter, Join::Round, Join::Bevel] {
                    for cap in [Cap::Butt, Cap::Round, Cap::Square] {
                        let style = Stroke::new(f64::from(width)).with_join(join).with_caps(cap);
                        if outline(path, &style).is_none_or(|outline| outline.is_empty()) {
                            failures.push((name, width, join, cap));
                        }
                    }
                }
            }
        }
        assert!(failures.is_empty(), "strokes dropped: {failures:?}");
    }

    #[test]
    fn a_finite_outline_is_left_as_kurbo_made_it() {
        let mut path = BezPath::new();
        path.move_to((10.0, 10.0));
        path.curve_to((60.0, 10.0), (10.0, 60.0), (60.0, 60.0));
        let style = Stroke::new(2.0);
        let mut expected = StrokeCtx::default();
        kurbo::stroke_with(&path, &style, &kurbo::StrokeOpts::default(), TOLERANCE, &mut expected);
        assert_eq!(outline(&path, &style).as_ref(), Some(expected.output()));
    }

    /// Stroking here and filling the outline gives the pixels vello_cpu's own stroke gives.
    #[test]
    fn strokes_look_as_vello_draws_them() {
        let path = Circle::new((30.0, 25.0), 17.3).to_path(0.1);
        for transform in [Affine::IDENTITY, Affine::scale(1.7), Affine::new([0.4, 0.2, -0.3, 1.1, 5.0, 2.0])] {
            let mut canvas = Canvas::new(100, 100);
            canvas.set_paint(RED);
            canvas.set_transform(transform);
            canvas.set_stroke(Stroke::new(3.3).with_dashes(1.0, [7.0, 3.0]));
            canvas.set_fill_rule(vello_cpu::peniko::Fill::EvenOdd);
            canvas.stroke_path(&path);
            assert_eq!(*canvas.fill_rule(), vello_cpu::peniko::Fill::EvenOdd, "the fill rule is put back");
            let mut ctx = RenderContext::new(100, 100);
            ctx.set_paint(RED);
            ctx.set_transform(transform);
            ctx.set_stroke(canvas.stroke().clone());
            ctx.stroke_path(&path);
            let (mut ours, mut theirs) = (Pixmap::new(100, 100), Pixmap::new(100, 100));
            canvas.render_to_pixmap(&mut ours);
            ctx.render(&mut theirs, &mut vello_cpu::Resources::new());
            assert!(ours.data_as_u8_slice().iter().any(|v| *v != 0));
            assert!(ours.data_as_u8_slice() == theirs.data_as_u8_slice(), "{transform:?}");
        }
    }

    /// `width` × 8 pixels of an image of 9920 × 4 samples that turn from black to white and back at
    /// every other sample, enlarged `zoom` times, from device pixel `left` of it.
    fn part_of_a_wide_image(left: f64, width: u16, zoom: f64, quality: ImageQuality) -> Vec<u8> {
        let row = (0..9920).flat_map(|i| if i % 4 < 2 { [0, 0, 0, 255] } else { [255; 4] }).collect::<Vec<u8>>();
        let pixmap = Pixmap::from_parts(row.repeat(4), 9920, 4, PixelMetadata::new(ImageAlphaType::AlphaPremultiplied, false));
        let sampler = ImageSampler { x_extend: Extend::Pad, y_extend: Extend::Pad, quality, alpha: 1.0 };
        let mut canvas = Canvas::new(width, 8);
        canvas.set_transform(Affine::translate((-left, 0.0)) * Affine::scale(zoom));
        canvas.set_paint(Image { image: ImageSource::Pixmap(Arc::new(pixmap)), sampler });
        canvas.fill_rect(&Rect::new(0.0, 0.0, 9920.0, 4.0));
        let mut out = Pixmap::new(width, 8);
        canvas.render_to_pixmap(&mut out);
        out.data_as_u8_slice().iter().take(usize::from(width) * 4).copied().step_by(4).collect()
    }

    /// The right end of a wide part of an image looks as it does in a part that starts there: the
    /// tiles of an enlarged scan fit together. Drawn in one go its samples were off by up to a pixel.
    #[test]
    fn samples_keep_their_place_far_into_a_wide_image() {
        for (zoom, quality) in [(3.13, ImageQuality::Medium), (3.13, ImageQuality::Low), (2.07, ImageQuality::Medium)] {
            let wide = part_of_a_wide_image(11_000.0, 2816, zoom, quality);
            let near = part_of_a_wide_image(11_000.0 + 2688.0, 128, zoom, quality);
            let worst = wide[2688..].iter().zip(&near).map(|(a, b)| a.abs_diff(*b)).max();
            let limit = if quality == ImageQuality::Low { 0 } else { 20 };
            assert!(worst <= Some(limit), "enlarged {zoom} times, {quality:?}: {worst:?} levels off");
        }
    }

    /// The columns an image is painted in do not show, whatever the shape, the blend mode or the clip.
    #[test]
    fn columns_leave_no_seams() {
        let gray = Pixmap::from_parts([90, 90, 90, 180].repeat(16), 4, 4, PixelMetadata::new(ImageAlphaType::AlphaPremultiplied, true));
        let image = Image {
            image: ImageSource::Pixmap(Arc::new(gray)),
            sampler: ImageSampler { x_extend: Extend::Repeat, y_extend: Extend::Repeat, quality: ImageQuality::Medium, alpha: 1.0 },
        };
        for blend in [
            vello_cpu::peniko::BlendMode::default(),
            vello_cpu::peniko::BlendMode::new(Mix::Multiply, Compose::SrcOver),
            vello_cpu::peniko::BlendMode::new(Mix::Normal, Compose::Copy),
        ] {
            let draw = |image: Option<&Image>| {
                let mut canvas = Canvas::new(700, 60);
                canvas.push_clip_path(&Circle::new((350.0, 30.0), 345.0).to_path(0.1));
                canvas.push_layer(None, None, None);
                canvas.set_paint(RED);
                canvas.fill_rect(&Rect::new(0.0, 0.0, 700.0, 25.0));
                canvas.set_blend_mode(blend);
                canvas.set_transform(Affine::skew(0.0, 0.01));
                match image {
                    Some(image) => canvas.set_paint(image.clone()),
                    // The colour of the image, not premultiplied.
                    None => canvas.set_paint(vello_cpu::color::AlphaColor::<vello_cpu::color::Srgb>::new([0.5, 0.5, 0.5, 180.0 / 255.0])),
                }
                canvas.fill_rect(&Rect::new(3.3, 5.5, 690.7, 50.2));
                canvas.pop_layer();
                let mut out = Pixmap::new(700, 60);
                canvas.render_to_pixmap(&mut out);
                out.data_as_u8_slice().to_vec()
            };
            let (columns, whole) = (draw(Some(&image)), draw(None));
            let worst = columns.iter().zip(&whole).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(worst <= Some(2), "{blend:?}: {worst:?} levels off");
        }
    }
}
