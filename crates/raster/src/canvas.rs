//! The vello_cpu scene a page is drawn into, kept to a budget.
//!
//! vello_cpu stores the coverage of every path's edges until the scene is rendered, and refers to it
//! by an index of 31 bits: a page that paints the same content millions of times over takes gigabytes
//! and then panics (PDFBOX-5415's map page drew one form 2^22 times). [`Canvas`] works out, before a
//! path reaches vello_cpu, the most coverage it can store, and leaves out what does not fit.
//!
//! It also expands strokes itself, because kurbo gives some strokes an outline with NaN in it, which
//! vello_cpu drops whole (see [`expand_stroke`]).

use kurbo::{Affine, BezPath, PathEl, Point, Rect, Shape, Stroke, StrokeCtx, StrokeOpts};
use vello_cpu::peniko::{BlendMode, Fill};
use vello_cpu::{Mask, PaintType, Pixmap, PixmapMut, RenderContext, RenderSettings, Resources};

/// The most coverage values a scene keeps: vello_cpu's index reaches 2^31, and the rest is left for
/// what [`Canvas`] cannot foresee (a flattened curve may stray over a tile's border).
const MAX_COVERAGE: usize = 3 << 29;

/// The side of the square tiles vello_cpu stores coverage in, in pixels, and how many values each has.
const TILE: f64 = 4.0;
const TILE_VALUES: usize = 16;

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
    /// The most coverage the scene's paths can have stored.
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
            self.coverage += extent.values();
            self.ctx.fill_path(path);
        }
    }

    /// Fills `rect` with the current paint.
    pub fn fill_rect(&mut self, rect: &Rect) {
        if self.has_room()
            && let Some(extent) = self.painted(&rect.to_path(TOLERANCE))
        {
            self.coverage += extent.values();
            self.ctx.fill_rect(rect);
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
            self.coverage += self.painted(clip).map_or(0, |extent| extent.values());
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
    /// Whether the path is a rectangle with sides along the canvas's, so its edges are those of its box.
    rectangle: bool,
}

impl Extent {
    const NOTHING: Self = Self { x0: 0, y0: 0, x1: 0, y1: 0, edges: 0, rectangle: false };

    /// The extent of `path` filled with `transform`; `None` when it lies off the canvas or has no area.
    ///
    /// The tiles a line passes through are the one it starts in and one more for every border it
    /// crosses. A curve crosses a border at most as often as the lines through its control points do.
    fn of(path: &BezPath, transform: Affine, width: u16, height: u16) -> Option<Self> {
        let (width, height) = (f64::from(width), f64::from(height));
        let mut edges = Edges { width, height, tiles: 0, lines: 0, along_axes: true };
        let mut bounds = Rect::new(f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        let (mut start, mut last) = (Point::ORIGIN, Point::ORIGIN);
        let mut finite = true;
        for el in path.elements() {
            let points: &[Point] = match el {
                PathEl::MoveTo(p) => {
                    // Filling closes a subpath that was left open.
                    edges.line(last, start);
                    let p = transform * *p;
                    finite &= p.is_finite();
                    bounds = bounds.union_pt(p);
                    edges.tiles += 1;
                    (start, last) = (p, p);
                    continue;
                }
                PathEl::ClosePath => {
                    edges.line(last, start);
                    last = start;
                    continue;
                }
                PathEl::LineTo(p) => &[*p],
                PathEl::QuadTo(p1, p2) => &[*p1, *p2],
                PathEl::CurveTo(p1, p2, p3) => &[*p1, *p2, *p3],
            };
            edges.along_axes &= points.len() == 1;
            for p in points {
                let p = transform * *p;
                finite &= p.is_finite();
                bounds = bounds.union_pt(p);
                edges.line(last, p);
                last = p;
            }
        }
        edges.line(last, start);

        // vello_cpu decides what a path with an endless coordinate covers: anything up to the canvas.
        let bounds = if finite { bounds } else { Rect::new(0.0, 0.0, width, height) };
        // A path without points has the empty box it started with.
        let on_canvas = bounds.x0 < width + 1.0 && bounds.x1 > -1.0 && bounds.y0 < height + 1.0 && bounds.y1 > -1.0;
        if !(on_canvas && bounds.x1 > bounds.x0 && bounds.y1 > bounds.y0) {
            return None;
        }
        let (x0, x1) = (tile(bounds.x0 - NUDGE, width), tile(bounds.x1 + NUDGE, width) + 1);
        let (y0, y1) = (tile(bounds.y0 - NUDGE, height), tile(bounds.y1 + NUDGE, height) + 1);
        let area = (x1 - x0) * (y1 - y0);
        Some(Self { x0, y0, x1, y1, edges: if finite { edges.tiles.min(area) } else { area }, rectangle: finite && edges.along_axes && edges.lines <= 4 })
    }

    /// This path cut to `clip`; `None` when they do not meet. Coverage is stored where either has an
    /// edge inside the other.
    fn within(self, clip: &Self) -> Option<Self> {
        let (x0, y0) = (self.x0.max(clip.x0), self.y0.max(clip.y0));
        let (x1, y1) = (self.x1.min(clip.x1), self.y1.min(clip.y1));
        if x0 >= x1 || y0 >= y1 {
            return None;
        }
        let clip_edges = if clip.rectangle {
            // The sides of the clip that pass through what the two have in common.
            let columns = usize::from(clip.x0 == x0) + usize::from(clip.x1 == x1);
            let rows = usize::from(clip.y0 == y0) + usize::from(clip.y1 == y1);
            columns * (y1 - y0) + rows * (x1 - x0)
        } else {
            clip.edges
        };
        let edges = self.edges.saturating_add(clip_edges).min((x1 - x0) * (y1 - y0));
        Some(Self { x0, y0, x1, y1, edges, rectangle: self.rectangle && clip.rectangle })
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

/// Counts the tiles a path's lines pass through.
struct Edges {
    width: f64,
    height: f64,
    tiles: usize,
    lines: usize,
    along_axes: bool,
}

impl Edges {
    fn line(&mut self, a: Point, b: Point) {
        if a == b {
            return;
        }
        self.lines += 1;
        self.along_axes &= a.x == b.x || a.y == b.y;
        let (left, right) = (a.x.min(b.x), a.x.max(b.x));
        let (top, bottom) = (a.y.min(b.y), a.y.max(b.y));
        // Above, below and to the right of the canvas nothing is stored. To the left each row may
        // be, for what the line encloses.
        if left > self.width + 1.0 || top > self.height + 1.0 || bottom < -1.0 {
            return;
        }
        // A line that comes from outside starts in a tile the one before it did not end in.
        let inside = a.x >= 0.0 && a.x <= self.width && a.y >= 0.0 && a.y <= self.height;
        let columns = tile(right + NUDGE, self.width) - tile(left - NUDGE, self.width);
        let rows = tile(bottom + NUDGE, self.height) - tile(top - NUDGE, self.height);
        self.tiles = self.tiles.saturating_add(usize::from(!inside) + columns + rows);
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
