//! The vello_cpu scenes a page is drawn into, kept to a budget.
//!
//! vello_cpu stores the coverage of every path's edges until the scene is rendered, and refers to it
//! by an index of 31 bits: a page that paints the same content millions of times over takes gigabytes
//! and then panics (PDFBOX-5415's map page drew one form 2^22 times). [`Canvas`] works out, before a
//! path reaches vello_cpu, the most coverage it can store, and leaves out what does not fit.
//!
//! A canvas is cut into cells of [`CELL_WIDTH`] × [`CELL_HEIGHT`] pixels, each a scene of its own.
//! vello_cpu 0.0.8 cut a scene up by itself; 0.5 works on whole rows, which costs wide pages twice:
//! - A layer is blended across the row however small its contents are: a page with thousands of small
//!   transparency groups took three times as long.
//! - The place of an image's samples is added up from pixel to pixel in `f32`, and the rounding errors
//!   with it: 2800 pixels into a row of a scan at 600 dpi they reach a third of a sample, which is a
//!   pixel when the scan is enlarged, and the next tile of the page starts without them.
//!
//! The canvas also expands strokes itself, because kurbo gives some strokes an outline with NaN in it,
//! which vello_cpu drops whole (see [`expand_stroke`]).

use kurbo::{Affine, BezPath, PathEl, Point, Rect, Shape, Stroke, StrokeCtx, StrokeOpts};
use std::rc::Rc;
use vello_cpu::color::palette::css::BLACK;
use vello_cpu::peniko::{BlendMode, Compose, Fill};
use vello_cpu::{PaintType, Pixmap, PixmapMut, RenderContext, RenderSettings, Resources};

/// The most coverage values a canvas keeps: vello_cpu's index reaches 2^31, and the rest is left for
/// what [`Canvas`] cannot foresee (a flattened curve may stray over a tile's border).
const MAX_COVERAGE: usize = 3 << 29;

/// The side of the square tiles vello_cpu stores coverage in, in pixels, and how many values each has.
const TILE: f64 = 4.0;
const TILE_VALUES: usize = 16;

/// What each path costs besides its coverage. vello_cpu keeps about 550 bytes for one, however small,
/// so the budget ends at 12 million paths, in about 7 GB; counting coverage alone it let through 100 million.
const PATH_COST: usize = 128;

/// The size of a cell in pixels: whole tiles, wide enough for most paths to lie in one, and few enough
/// rows for a page's width of them to stay in the processor's cache until it is finished.
const CELL_WIDTH: u16 = 512;
const CELL_HEIGHT: u16 = 512;

/// A path with more elements than this is taken apart when it reaches into several cells ([`pieces`]).
const LONG_PATH: usize = 64;

/// How far, in pixels, a point may be from where vello_cpu puts it (it rounds to `f32`).
const NUDGE: f64 = 0.01;

/// How near a point is to the right side of a scene to be moved off it, in pixels, and how far.
///
/// A short line that starts exactly there gets a tile outside the scene, and vello_cpu 0.5 then fails to
/// cut the path to a clip (`next.x - x` in vello_common's `clip.rs`). The move is too small to be seen.
const BORDER: f64 = 1.0 / 2048.0;
const OFF_BORDER: f64 = 1.0 / 1024.0;

/// A path in no more tiles than this counts as if its edges passed through all of them.
const SMALL: usize = 32;

/// vello_cpu's flattening tolerance, in pixels.
const TOLERANCE: f64 = 0.25;

/// A drawing surface over vello_cpu that keeps to a budget of coverage values. Its methods are those
/// of [`RenderContext`] with the same names.
#[doc(hidden)]
#[derive(Debug)]
pub struct Canvas {
    width: u16,
    height: u16,
    /// The scenes, row by row; each is made when something is first drawn into it.
    cells: Vec<Option<Cell>>,
    state: State,
    /// Changes with everything in the state but the transform and the stroke.
    style: u64,
    strokes: StrokeCtx,
    clips: Vec<Clip>,
    /// How many clips were pushed so far, to tell them apart.
    clips_pushed: u64,
    layers: Vec<Layer>,
    /// The most coverage the canvas's paths can have stored, and [`PATH_COST`] for each.
    coverage: usize,
    /// The same for the clips the cells hold now: they give it back when they are popped.
    clip_coverage: usize,
    max_coverage: usize,
    coverage_full: bool,
}

/// One cell: a scene, and how far it has followed the canvas. It catches up when it is drawn into.
#[derive(Debug)]
struct Cell {
    ctx: RenderContext,
    /// The clips in force, and the coverage of each; one that covers the cell is not on the scene.
    clips: Vec<(u64, Option<usize>)>,
    /// How many clips are on the scene.
    cuts: usize,
    /// How many layers were pushed and not popped.
    layers: usize,
    /// The style of the canvas that is set on the scene, 0 for none.
    style: u64,
}

/// What paths are painted with.
#[derive(Clone, Debug)]
struct State {
    paint: PaintType,
    paint_transform: Affine,
    transform: Affine,
    stroke: Stroke,
    fill_rule: Fill,
    blend_mode: BlendMode,
    mask: Option<Mask>,
    aliasing_threshold: Option<u8>,
}

#[derive(Debug)]
struct Clip {
    id: u64,
    path: ClipPath,
    /// What is left of it within the clips before it.
    extent: Extent,
    /// If it is a rectangle, what it covers on the canvas.
    covers: Option<Rect>,
}

#[derive(Debug)]
struct ClipPath {
    path: BezPath,
    transform: Affine,
    fill_rule: Fill,
    aliasing_threshold: Option<u8>,
    /// Whether a point of it lies on a border ([`BORDER`]).
    border: bool,
}

#[derive(Debug)]
struct Layer {
    clip: Option<ClipPath>,
    blend_mode: BlendMode,
    opacity: f32,
    mask: Option<Mask>,
    /// The cells it reaches: what is drawn into others is cut away by its clip.
    reach: Reach,
}

/// Some neighbouring cells: the columns and rows they are in, from the first to the one after the last.
#[derive(Clone, Copy, Debug)]
struct Reach {
    columns: (usize, usize),
    rows: (usize, usize),
}

impl Reach {
    const NOWHERE: Self = Self { columns: (0, 0), rows: (0, 0) };

    /// The cells as column and row.
    fn cells(self) -> impl Iterator<Item = (usize, usize)> {
        (self.rows.0..self.rows.1).flat_map(move |row| (self.columns.0..self.columns.1).map(move |column| (column, row)))
    }

    fn is_single(self) -> bool {
        self.columns.1 - self.columns.0 == 1 && self.rows.1 - self.rows.0 == 1
    }
}

/// Where a cell lies on the canvas, and the size of its scene.
#[derive(Clone, Copy, Debug)]
struct Place {
    left: u16,
    top: u16,
    width: u16,
    height: u16,
}

impl Place {
    /// The cell in `column` and `row` of a canvas of `width` × `height` pixels.
    fn of((column, row): (usize, usize), width: u16, height: u16) -> Self {
        // There are cells up to the canvas's size, so these fit.
        let (left, top) = ((column * usize::from(CELL_WIDTH)) as u16, (row * usize::from(CELL_HEIGHT)) as u16);
        // Whole tiles across: vello_cpu 0.5 fails on a clipped path to the left of a scene narrower than one.
        let across = CELL_WIDTH.min(width.saturating_sub(left)).next_multiple_of(TILE as u16);
        Self { left, top, width: across, height: CELL_HEIGHT.min(height.saturating_sub(top)) }
    }

    /// From the canvas to the scene.
    fn shift(&self) -> Affine {
        Affine::translate((-f64::from(self.left), -f64::from(self.top)))
    }
}

/// A mask as large as its canvas, in cells like it.
#[derive(Clone, Debug)]
pub(crate) struct Mask(Rc<[vello_cpu::Mask]>);

impl Mask {
    /// The mask with these `values`, row by row, for a canvas of `width` × `height` pixels.
    pub(crate) fn new(values: &[u8], width: u16, height: u16) -> Self {
        let cells = cells_of(width, height).cells().map(|cell| {
            let place = Place::of(cell, width, height);
            let mut part = vec![0; usize::from(place.width) * usize::from(place.height)];
            let rows = values.chunks_exact(usize::from(width)).skip(usize::from(place.top));
            for (to, from) in part.chunks_exact_mut(usize::from(place.width)).zip(rows) {
                // A last cell may be a little wider than the canvas.
                let from = from.get(usize::from(place.left)..).unwrap_or_default();
                let len = to.len().min(from.len());
                if let (Some(to), Some(from)) = (to.get_mut(..len), from.get(..len)) {
                    to.copy_from_slice(from);
                }
            }
            vello_cpu::Mask::from_parts(part, place.width, place.height)
        });
        Self(cells.collect())
    }
}

/// The cells of a canvas of `width` × `height` pixels.
fn cells_of(width: u16, height: u16) -> Reach {
    Reach { columns: (0, usize::from(width.div_ceil(CELL_WIDTH))), rows: (0, usize::from(height.div_ceil(CELL_HEIGHT))) }
}

/// How a path is filled.
#[derive(Clone, Copy)]
enum Filled<'a> {
    Path,
    Rect(&'a Rect),
}

impl Canvas {
    /// An empty canvas of `width` × `height` pixels.
    pub fn new(width: u16, height: u16) -> Self {
        Self {
            width,
            height,
            cells: cells_of(width, height).cells().map(|_| None).collect(),
            state: State::default(),
            style: 1,
            strokes: StrokeCtx::default(),
            clips: Vec::new(),
            clips_pushed: 0,
            layers: Vec::new(),
            coverage: 0,
            clip_coverage: 0,
            max_coverage: MAX_COVERAGE,
            coverage_full: false,
        }
    }

    /// Keeps the canvas to `max` coverage values, or to [`MAX_COVERAGE`] if that is less.
    /// Kept across [`reset`](Self::reset).
    pub fn set_max_coverage(&mut self, max: usize) {
        self.max_coverage = max.min(MAX_COVERAGE);
    }

    /// Whether paths were left out because the canvas's coverage was full.
    pub fn coverage_full(&self) -> bool {
        self.coverage_full
    }

    /// Whether there is room for one more path, which covers at most the whole canvas (twice, to be
    /// safe). Once there isn't, every later path is left out too.
    fn has_room(&mut self) -> bool {
        let surface = usize::from(self.width) * usize::from(self.height);
        self.coverage_full |= self.coverage + self.clip_coverage + 2 * surface >= self.max_coverage;
        !self.coverage_full
    }

    /// The part of the canvas `path` can store coverage in, or `None` when it paints no pixel;
    /// `rect` says it is filled as a rectangle.
    fn painted(&self, path: &BezPath, rect: bool) -> Option<Extent> {
        let extent = Extent::of(path, rect, self.state.transform, self.width, self.height)?;
        match self.clips.last() {
            Some(clip) => extent.within(&clip.extent),
            None => Some(extent),
        }
    }

    /// The cells that every open layer reaches.
    fn open(&self) -> Reach {
        self.layers.last().map_or(cells_of(self.width, self.height), |layer| layer.reach)
    }

    /// The cells that `extent` and every open layer reach.
    fn reach(&self, extent: &Extent) -> Reach {
        let within = |(first, last): (usize, usize), (from, to): (usize, usize), cell: u16| {
            let tiles = usize::from(cell) / TILE as usize;
            let first = first.max(from / tiles);
            (first, last.min(to.div_ceil(tiles)).max(first))
        };
        let open = self.open();
        Reach { columns: within(open.columns, (extent.x0, extent.x1), CELL_WIDTH), rows: within(open.rows, (extent.y0, extent.y1), CELL_HEIGHT) }
    }

    /// Fills `path` with the current paint and fill rule.
    pub fn fill_path(&mut self, path: &BezPath) {
        self.fill(path, Filled::Path);
    }

    /// Fills `rect` with the current paint.
    pub fn fill_rect(&mut self, rect: &Rect) {
        self.fill(&rect.to_path(TOLERANCE), Filled::Rect(rect));
    }

    /// Fills `path` as `filled` says.
    fn fill(&mut self, path: &BezPath, filled: Filled<'_>) {
        if !self.has_room() {
            return;
        }
        let rect = matches!(filled, Filled::Rect(_));
        let Some(extent) = self.painted(path, rect) else { return };
        let reach = self.reach(&extent);
        if reach.is_single() {
            for cell in reach.cells() {
                self.fill_cell(cell, path, filled, Some(extent));
            }
        } else if path.elements().len() > LONG_PATH {
            for (cell, piece) in pieces(path, self.state.transform, reach) {
                self.fill_cell(cell, &piece, filled, self.part(&piece, rect, cell));
            }
        } else {
            for cell in reach.cells() {
                self.fill_cell(cell, path, filled, self.part(path, rect, cell));
            }
        }
    }

    /// Fills `path` in one cell, where it can store the coverage of `part`.
    fn fill_cell(&mut self, cell: (usize, usize), path: &BezPath, filled: Filled<'_>, part: Option<Extent>) {
        let Some(part) = part else { return };
        self.coverage += PATH_COST + part.values();
        let Some(cell) = self.cell(cell, part.border) else { return };
        match filled {
            Filled::Rect(rect) => cell.ctx.fill_rect(rect),
            Filled::Path => cell.ctx.fill_path(path),
        }
    }

    /// What `path` can store coverage in within one cell.
    fn part(&self, path: &BezPath, rect: bool, cell: (usize, usize)) -> Option<Extent> {
        let place = Place::of(cell, self.width, self.height);
        let extent = Extent::of(path, rect, place.shift() * self.state.transform, place.width, place.height)?;
        match self.clips.last() {
            Some(clip) => extent.within(&clip.extent.part(&place)),
            None => Some(extent),
        }
    }

    /// The cell at a column and row, with the clips, layers and state of the canvas, for a path that has
    /// a point on a `border`; `None` when there is no room for the clips, and then nothing more is drawn.
    fn cell(&mut self, at: (usize, usize), border: bool) -> Option<&mut Cell> {
        let place = Place::of(at, self.width, self.height);
        let index = at.1 * usize::from(self.width.div_ceil(CELL_WIDTH)) + at.0;
        let cell = self.cells.get_mut(index)?.get_or_insert_with(|| Cell {
            ctx: RenderContext::new_with(place.width, place.height, RenderSettings { num_threads: 0, ..RenderSettings::default() }),
            clips: Vec::new(),
            cuts: 0,
            layers: 0,
            style: 0,
        });
        let shift = place.shift();
        let kept = cell.clips.iter().zip(&self.clips).take_while(|((id, _), clip)| *id == clip.id).count();
        for values in cell.clips.drain(kept..).filter_map(|(_, values)| values) {
            cell.ctx.pop_clip();
            cell.cuts -= 1;
            self.clip_coverage -= values;
        }
        let (left, top) = (f64::from(place.left), f64::from(place.top));
        let area = Rect::new(left, top, f64::from(self.width).min(left + f64::from(place.width)), top + f64::from(place.height));
        for clip in self.clips.iter().skip(kept) {
            // Some files set a clip of the whole page for every object and never end one.
            if clip.covers.is_some_and(|covers| covers.contains_rect(area)) {
                cell.clips.push((clip.id, None));
                continue;
            }
            let values = PATH_COST + clip.extent.part(&place).values();
            if self.coverage + self.clip_coverage + values >= self.max_coverage {
                self.coverage_full = true;
                return None;
            }
            clip.path.set(&mut cell.ctx, shift);
            cell.style = 0;
            cell.ctx.push_clip_path(&clip.path.path);
            cell.clips.push((clip.id, Some(values)));
            cell.cuts += 1;
            self.clip_coverage += values;
        }
        // After the clips: they cut the clip a layer has.
        while let Some(layer) = self.layers.get(cell.layers) {
            if let Some(clip) = &layer.clip {
                clip.set(&mut cell.ctx, shift);
                cell.style = 0;
            }
            let mask = layer.mask.as_ref().and_then(|mask| mask.0.get(index)).cloned();
            cell.ctx.push_layer(layer.clip.as_ref().map(|clip| &clip.path), Some(layer.blend_mode), Some(layer.opacity), mask, None);
            cell.layers += 1;
        }
        let State { paint, paint_transform, transform, stroke: _, fill_rule, blend_mode, mask, aliasing_threshold } = &self.state;
        let border = border && cell.cuts > 0;
        cell.ctx.set_transform(off_border(border) * shift * *transform);
        if cell.style != self.style {
            cell.style = self.style;
            cell.ctx.set_paint(paint.clone());
            cell.ctx.set_paint_transform(*paint_transform);
            cell.ctx.set_fill_rule(*fill_rule);
            cell.ctx.set_blend_mode(*blend_mode);
            cell.ctx.set_aliasing_threshold(*aliasing_threshold);
            match mask.as_ref().and_then(|mask| mask.0.get(index)) {
                Some(mask) => cell.ctx.set_mask(mask.clone()),
                None => cell.ctx.reset_mask(),
            }
        }
        Some(cell)
    }

    /// Strokes `path` with the current paint and stroke.
    pub fn stroke_path(&mut self, path: &BezPath) {
        if !self.has_room() {
            return;
        }
        let [a, _, _, d, _, _] = self.state.transform.as_coeffs();
        // As vello_cpu works it out.
        let tolerance = TOLERANCE / a.abs().max(d.abs()).max(1.0);
        let mut strokes = std::mem::take(&mut self.strokes);
        expand_stroke(path, &self.state.stroke, tolerance, &mut strokes);
        let rule = self.state.fill_rule;
        self.set_fill_rule(Fill::NonZero);
        self.fill_path(strokes.output());
        self.set_fill_rule(rule);
        self.strokes = strokes;
    }

    /// `path`, which covers `extent`, as a clip with the current transform and fill rule.
    fn clip_path(&self, path: &BezPath, extent: Option<Extent>) -> ClipPath {
        let State { transform, fill_rule, aliasing_threshold, .. } = self.state;
        ClipPath { path: path.clone(), transform, fill_rule, aliasing_threshold, border: extent.is_some_and(|extent| extent.border) }
    }

    /// Cuts what is painted from here to [`pop_clip_path`](Self::pop_clip_path) to `path`.
    pub fn push_clip_path(&mut self, path: &BezPath) {
        self.clips_pushed += 1;
        let extent = self.painted(path, false);
        let covers = rectangle(path, self.state.transform);
        self.clips.push(Clip { id: self.clips_pushed, path: self.clip_path(path, extent), extent: extent.unwrap_or(Extent::NOTHING), covers });
    }

    /// Ends the last clip path.
    pub fn pop_clip_path(&mut self) {
        self.clips.pop();
    }

    /// Starts a layer cut to `path`. Without room for the clip the layer goes unclipped: nothing can
    /// be drawn into it any more either.
    pub fn push_clip_layer(&mut self, path: &BezPath) {
        if !self.has_room() {
            self.push_layer(None, None, None);
            return;
        }
        // Nothing drawn into a layer that reaches no cell is painted.
        let extent = self.painted(path, false);
        let reach = extent.map_or(Reach::NOWHERE, |extent| self.reach(&extent));
        self.layers.push(Layer { clip: Some(self.clip_path(path, extent)), blend_mode: BlendMode::default(), opacity: 1.0, mask: None, reach });
        // The clips in force now cut the layer's own, so the cells take it before there are others.
        for cell in reach.cells() {
            self.coverage += PATH_COST + self.part(path, false, cell).map_or(0, |part| part.values());
            self.cell(cell, false);
        }
    }

    /// Starts a layer.
    pub(crate) fn push_layer(&mut self, blend_mode: Option<BlendMode>, opacity: Option<f32>, mask: Option<Mask>) {
        let reach = self.open();
        let blend_mode = blend_mode.unwrap_or_default();
        self.layers.push(Layer { clip: None, blend_mode, opacity: opacity.unwrap_or(1.0), mask, reach });
        // Other modes change what is under the layer even where nothing is drawn into it.
        if !matches!(blend_mode.compose, Compose::SrcOver | Compose::DestOut) {
            for cell in reach.cells() {
                self.cell(cell, false);
            }
        }
    }

    /// Ends the last layer.
    pub fn pop_layer(&mut self) {
        if self.layers.pop().is_some() {
            for cell in self.cells.iter_mut().flatten().filter(|cell| cell.layers > self.layers.len()) {
                cell.ctx.pop_layer();
                cell.layers -= 1;
            }
        }
    }

    /// Empties the canvas and puts back the initial state.
    pub fn reset(&mut self) {
        *self = Self { max_coverage: self.max_coverage, ..Self::new(self.width, self.height) };
    }

    /// Draws the canvas into `pixmap`, which has its size, replacing what it held.
    pub fn render_to_pixmap(&self, pixmap: &mut Pixmap) {
        self.render_to_buffer(pixmap.data_as_u8_slice_mut());
    }

    /// Draws the canvas into rows of premultiplied RGBA8 pixels of its size, replacing what they held.
    /// A buffer of another length is left alone.
    pub fn render_to_buffer(&self, buffer: &mut [u8]) {
        if buffer.len() != usize::from(self.width) * usize::from(self.height) * 4 {
            return;
        }
        if let [Some(cell)] = &self.cells[..]
            && let Some(target) = PixmapMut::new(self.width, self.height, &mut *buffer)
        {
            cell.ctx.render(target, &mut Resources::new());
            return;
        }
        // vello_cpu can draw a cell in its place, but then it first reads what is there: slower than to
        // draw it apart and copy it.
        let mut drawn = Pixmap::new(CELL_WIDTH, CELL_HEIGHT);
        let row_len = usize::from(self.width) * 4;
        for (at, cell) in cells_of(self.width, self.height).cells().zip(&self.cells) {
            let place = Place::of(at, self.width, self.height);
            let part = usize::from(place.left) * 4..usize::from(place.left.saturating_add(place.width).min(self.width)) * 4;
            let rows = buffer.chunks_exact_mut(row_len).skip(usize::from(place.top)).take(usize::from(place.height));
            let rows = rows.filter_map(|row| row.get_mut(part.clone()));
            let Some(cell) = cell else {
                rows.for_each(|row| row.fill(0));
                continue;
            };
            drawn.resize(place.width, place.height);
            cell.ctx.render(&mut drawn, &mut Resources::new());
            for (row, drawn) in rows.zip(drawn.data_as_u8_slice().chunks_exact(usize::from(place.width) * 4)) {
                // A last cell may be drawn a little wider than the canvas.
                if let Some(drawn) = drawn.get(..row.len()) {
                    row.copy_from_slice(drawn);
                }
            }
        }
    }

    pub(crate) fn width(&self) -> u16 {
        self.width
    }

    pub(crate) fn height(&self) -> u16 {
        self.height
    }

    /// Sets what paths are painted with.
    pub fn set_paint(&mut self, paint: impl Into<PaintType>) {
        self.state.paint = paint.into();
        self.style += 1;
    }

    pub(crate) fn set_paint_transform(&mut self, transform: Affine) {
        self.state.paint_transform = transform;
        self.style += 1;
    }

    pub(crate) fn transform(&self) -> &Affine {
        &self.state.transform
    }

    pub(crate) fn set_transform(&mut self, transform: Affine) {
        self.state.transform = transform;
    }

    pub(crate) fn stroke(&self) -> &Stroke {
        &self.state.stroke
    }

    pub(crate) fn set_stroke(&mut self, stroke: Stroke) {
        self.state.stroke = stroke;
    }

    pub(crate) fn fill_rule(&self) -> &Fill {
        &self.state.fill_rule
    }

    pub(crate) fn set_fill_rule(&mut self, rule: Fill) {
        self.state.fill_rule = rule;
        self.style += 1;
    }

    pub(crate) fn blend_mode(&self) -> BlendMode {
        self.state.blend_mode
    }

    pub(crate) fn set_blend_mode(&mut self, mode: BlendMode) {
        self.state.blend_mode = mode;
        self.style += 1;
    }

    pub(crate) fn set_mask(&mut self, mask: Option<Mask>) {
        self.state.mask = mask;
        self.style += 1;
    }

    pub(crate) fn set_aliasing_threshold(&mut self, threshold: Option<u8>) {
        self.state.aliasing_threshold = threshold;
        self.style += 1;
    }
}

impl Default for State {
    fn default() -> Self {
        Self {
            paint: BLACK.into(),
            paint_transform: Affine::IDENTITY,
            transform: Affine::IDENTITY,
            stroke: Stroke::default(),
            fill_rule: Fill::NonZero,
            blend_mode: BlendMode::default(),
            mask: None,
            aliasing_threshold: None,
        }
    }
}

impl ClipPath {
    /// Sets what `ctx` reads of a clip path besides its outline.
    fn set(&self, ctx: &mut RenderContext, shift: Affine) {
        ctx.set_transform(off_border(self.border) * shift * self.transform);
        ctx.set_fill_rule(self.fill_rule);
        ctx.set_aliasing_threshold(self.aliasing_threshold);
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
    /// Whether a point of the path lies where a scene may end ([`BORDER`]).
    border: bool,
}

impl Extent {
    const NOTHING: Self = Self { x0: 0, y0: 0, x1: 0, y1: 0, edges: 0, rectangle: false, border: false };

    /// The extent of `path` filled with `transform`; `None` when it lies off the canvas or has no area.
    fn of(path: &BezPath, rect: bool, transform: Affine, width: u16, height: u16) -> Option<Self> {
        // vello_cpu stores whole tiles, also where only a part of one is on the canvas.
        let whole_tiles = |side: u16| (f64::from(side) / TILE).ceil() * TILE;
        let (width, height) = (whole_tiles(width), whole_tiles(height));
        let bounds = bounds(path.elements(), transform);
        let finite = bounds.is_some();
        // vello_cpu decides what a path with an endless coordinate covers: anything up to the canvas.
        let bounds = bounds.unwrap_or(Rect::new(0.0, 0.0, width, height));
        // A path without points has the empty box it started with.
        let on_canvas = bounds.x0 < width && bounds.x1 > 0.0 && bounds.y0 < height && bounds.y1 > 0.0;
        if !(on_canvas && bounds.x1 > bounds.x0 && bounds.y1 > bounds.y0) {
            return None;
        }
        let (x0, x1) = (tile(bounds.x0 - NUDGE, width), tile(bounds.x1 + NUDGE, width) + 1);
        let (y0, y1) = (tile(bounds.y0 - NUDGE, height), tile(bounds.y1 + NUDGE, height) + 1);
        // A rectangle turned a little passes through no more tiles than the box around it.
        let rectangle = finite && (rect || rectangle(path, transform).is_some());
        let mut extent = Self { x0, y0, x1, y1, edges: usize::MAX, rectangle, border: false };
        // Most paths are letters: their box says enough.
        let tiles_across = usize::from(CELL_WIDTH) / TILE as usize;
        let at_border = x0 / tiles_across != x1 / tiles_across || bounds.x0 < NUDGE || bounds.x1 > width - NUDGE;
        if finite && (at_border || (x1 - x0) * (y1 - y0) > SMALL) {
            let edges = Edges::of(path, transform, width, height);
            (extent.edges, extent.border) = (edges.tiles, edges.border);
        }
        Some(extent.settled())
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
        let common = Self { x0, y0, x1, y1, ..self }.settled();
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

    /// The part in one cell, as seen from there.
    fn part(self, place: &Place) -> Self {
        let tiles = |side: u16| usize::from(side).div_ceil(TILE as usize);
        // One tile more at the end: the border of a path that ends with the cell counts there.
        let within = |v: usize, from: u16, side: u16| v.saturating_sub(tiles(from)).min(tiles(side) + 1);
        Self {
            x0: within(self.x0, place.left, place.width),
            x1: within(self.x1, place.left, place.width),
            y0: within(self.y0, place.top, place.height),
            y1: within(self.y1, place.top, place.height),
            ..self
        }
        .settled()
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

/// The parts of `path`, drawn with `transform`, that each cell of `reach` needs, so that a map drawn as
/// one path is not worked through again for every cell. A subpath does nothing for a cell beside it,
/// not even by its winding, because filling closes it.
fn pieces(path: &BezPath, transform: Affine, reach: Reach) -> Vec<((usize, usize), BezPath)> {
    let mut found: Vec<_> = reach.cells().map(|cell| (cell, BezPath::new())).collect();
    let (columns, rows) = (reach.columns.1 - reach.columns.0, reach.rows.1 - reach.rows.0);
    let elements = path.elements();
    let mut start = 0;
    while start < elements.len() {
        let next = elements.iter().skip(start + 1).position(|el| matches!(el, PathEl::MoveTo(_)));
        let end = next.map_or(elements.len(), |next| start + 1 + next);
        let subpath = elements.get(start..end).unwrap_or_default();
        start = end;
        let bounds = bounds(subpath, transform);
        // The cells between two coordinates, a pixel to spare; `as` saturates.
        let between = |side: Option<(f64, f64)>, cell: u16, (first, last): (usize, usize)| {
            let at = |v: f64| (v / f64::from(cell)).floor().max(0.0) as usize;
            // Every cell for a path with an endless coordinate.
            side.map_or(0..last - first, |(from, to)| {
                at(from - 1.0).saturating_sub(first)..at(to + 1.0).saturating_add(1).min(last).saturating_sub(first)
            })
        };
        for row in between(bounds.map(|b| (b.y0, b.y1)), CELL_HEIGHT, reach.rows).take(rows) {
            for column in between(bounds.map(|b| (b.x0, b.x1)), CELL_WIDTH, reach.columns).take(columns) {
                if let Some((_, piece)) = found.get_mut(row * columns + column) {
                    piece.extend(subpath.iter().copied());
                }
            }
        }
    }
    found.retain(|(_, piece)| !piece.elements().is_empty());
    found
}

/// The rectangle `path` fills with `transform`, if it is one with sides along the canvas's.
fn rectangle(path: &BezPath, transform: Affine) -> Option<Rect> {
    // A corner to start in, three more, perhaps the first again, and the end.
    let elements = path.elements();
    if elements.len() > 6 {
        return None;
    }
    let mut corners = [Point::ORIGIN; 5];
    let mut count = 0;
    for (i, el) in elements.iter().enumerate() {
        match el {
            PathEl::MoveTo(p) if i == 0 => corners[0] = transform * *p,
            PathEl::LineTo(p) if i < 5 => corners[i] = transform * *p,
            PathEl::ClosePath if i + 1 == elements.len() => break,
            _ => return None,
        }
        count += 1;
    }
    let [a, b, c, d, e] = corners;
    let turns = (a.y == b.y && b.x == c.x && c.y == d.y && d.x == a.x) || (a.x == b.x && b.y == c.y && c.x == d.x && d.y == a.y);
    let ends = count == 4 || count == 5 && e == a;
    let rect = Rect::from_points(a, c);
    (turns && ends && rect.is_finite()).then_some(rect)
}

/// The box around the points of `elements` moved by `transform`, control points among them; `None` when
/// one of them is not finite.
fn bounds(elements: &[PathEl], transform: Affine) -> Option<Rect> {
    let mut bounds = Rect::new(f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut finite = true;
    let mut add = |p: Point| {
        let p = transform * p;
        finite &= p.is_finite();
        bounds = bounds.union_pt(p);
    };
    for el in elements {
        match *el {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => add(p),
            PathEl::QuadTo(p1, p2) => {
                add(p1);
                add(p2);
            }
            PathEl::CurveTo(p1, p2, p3) => {
                add(p1);
                add(p2);
                add(p3);
            }
            PathEl::ClosePath => {}
        }
    }
    finite.then_some(bounds)
}

/// Moves a path off the border its point lies on, if it does ([`BORDER`]).
fn off_border(border: bool) -> Affine {
    if border { Affine::translate((OFF_BORDER, 0.0)) } else { Affine::IDENTITY }
}

/// Counts the tiles a path's lines and curves pass through, and looks for points on a border.
struct Edges {
    width: f64,
    height: f64,
    tiles: usize,
    border: bool,
}

impl Edges {
    /// The tiles a line passes through are the one it starts in and one more for every border it
    /// crosses. A curve crosses a border at most as often as the lines through its control points do,
    /// wherever on the border they cross it.
    fn of(path: &BezPath, transform: Affine, width: f64, height: f64) -> Self {
        let mut edges = Self { width, height, tiles: 0, border: false };
        let (mut start, mut last) = (Point::ORIGIN, Point::ORIGIN);
        for el in path.elements() {
            let mut points = [last; 4];
            let controls: &[Point] = match el {
                PathEl::MoveTo(p) => {
                    // Filling closes a subpath that was left open.
                    edges.curve(&[last, start]);
                    let p = transform * *p;
                    edges.point(p);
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
                last = *point;
            }
            edges.point(last);
            edges.curve(points);
        }
        edges.curve(&[last, start]);
        edges
    }

    /// A point the path goes through.
    fn point(&mut self, p: Point) {
        let cell = f64::from(CELL_WIDTH);
        let border = (p.x / cell).round() * cell;
        self.border |= (p.x - border).abs() < BORDER || (p.x - self.width).abs() < BORDER;
    }

    /// A line, or a curve with its control points.
    fn curve(&mut self, points: &[Point]) {
        // Above, below and to the right of the canvas nothing is stored. To the left each row may be,
        // for what the path encloses.
        let off_canvas =
            points.iter().all(|p| p.x > self.width + 1.0) || points.iter().all(|p| p.y > self.height + 1.0) || points.iter().all(|p| p.y < -1.0);
        for line in points.windows(2) {
            let &[a, b] = line else { continue };
            if a == b || off_canvas {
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
        kurbo::stroke_with(strokable(path, tolerance), style, &options, tolerance, strokes);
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
    use super::{BlendMode, Canvas, Compose, Extent, MAX_COVERAGE, Mask, PATH_COST, TOLERANCE, expand_stroke, rectangle};
    use kurbo::{Affine, BezPath, Cap, Circle, Join, Point, Rect, Shape, Stroke, StrokeCtx};
    use std::fmt::Write;
    use std::sync::Arc;
    use vello_cpu::color::palette::css::RED;
    use vello_cpu::color::{AlphaColor, Srgb};
    use vello_cpu::peniko::{Extend, ImageAlphaType, ImageQuality, ImageSampler, Mix};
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

    fn stored(canvas: &Canvas) -> usize {
        let mut stored = Stored::default();
        for cell in canvas.cells.iter().flatten() {
            write!(stored, "{:?}", cell.ctx).expect("counting does not fail");
        }
        stored.count
    }

    #[test]
    fn stored_coverage_is_counted_from_the_debug_output() {
        let mut canvas = Canvas::new(100, 100);
        assert_eq!(stored(&canvas), 0);
        // One tile, then the 4 + 4 + 2 + 2 tiles around a square of 4 × 4.
        canvas.fill_rect(&Rect::new(1.0, 1.0, 2.0, 2.0));
        assert_eq!(stored(&canvas), 16);
        canvas.fill_rect(&Rect::new(1.0, 1.0, 15.0, 15.0));
        assert_eq!(stored(&canvas), 16 * 13);
        canvas.push_clip_path(&Rect::new(0.0, 0.0, 8.0, 8.0).to_path(0.1));
        assert_eq!(stored(&canvas), 16 * 13, "a clip path is not part of the scene");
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
            let largest = [200, 700][dice.below(2) as usize];
            let size = 1 + dice.below(largest) as i32;
            let tallest = [200, 1200][dice.below(2) as usize];
            let mut canvas = Canvas::new(size as u16, 1 + dice.below(tallest) as u16);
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
            canvas.set_transform(match dice.below(4) {
                0 => Affine::rotate(dice.coordinate(0, 6)),
                // The sine of a quarter turn is not quite zero.
                3 => Affine::translate((f64::from(size), 0.0)) * Affine::rotate(std::f64::consts::FRAC_PI_2),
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
            let stored = stored(&canvas);
            let worked_out = canvas.coverage - PATH_COST * canvas.cells.iter().flatten().count();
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
        let (stored, worked_out) = (stored(&canvas), canvas.coverage - 60 * 71 * PATH_COST);
        assert!(stored <= worked_out && worked_out < 2 * stored, "{worked_out} values worked out for {stored}");
    }

    /// Random pictures of clips, layers and paths come out as they do in one scene of vello_cpu's, so
    /// neither the cells nor what is left out of them shows.
    #[test]
    fn pictures_look_as_they_do_in_one_scene() {
        let modes = [Mix::Normal, Mix::Multiply, Mix::Screen, Mix::Luminosity].map(|mix| BlendMode::new(mix, Compose::SrcOver));
        let cuts = [Compose::Copy, Compose::DestOut, Compose::DestIn].map(|compose| BlendMode::new(Mix::Normal, compose));
        let modes: Vec<BlendMode> = modes.into_iter().chain(cuts).collect();
        let mut dice = Dice(0x2545_f491_4f6c_dd1d);
        let (mut painted, mut off) = (0, 0);
        for round in 0..1_500 {
            let (width, height) = (200 + dice.below(500) as u16, 1 + dice.below(120) as u16);
            // Every other picture stands upright, over cells one below the other.
            let (width, height) = if round % 2 == 0 { (width, height) } else { (height, width) };
            let mut canvas = Canvas::new(width, height);
            let mut scene = RenderContext::new(width, height);
            // What is open: whether it is a layer, or else a clip.
            let mut open = Vec::new();
            for _ in 0..4 + dice.below(16) {
                let mut path = dice.path(i32::from(width.max(height)) / 2);
                if dice.below(8) == 0 {
                    // Long enough to be taken apart.
                    (0..12).for_each(|_| path.extend(dice.path(i32::from(width.max(height)) / 2).iter()));
                }
                let mode = modes[dice.below(modes.len() as u64) as usize];
                let color = AlphaColor::<Srgb>::from_rgba8(
                    dice.below(256) as u8,
                    dice.below(256) as u8,
                    dice.below(256) as u8,
                    [255, 128][dice.below(2) as usize],
                );
                match dice.below(9) {
                    0 => {
                        canvas.push_clip_path(&path);
                        scene.push_clip_path(&path);
                        open.push(false);
                    }
                    1 => {
                        let values: Vec<u8> = (0..usize::from(width) * usize::from(height)).map(|i| (i % 251) as u8).collect();
                        let masked = dice.below(3) == 0;
                        canvas.push_layer(Some(mode), Some(0.7), masked.then(|| Mask::new(&values, width, height)));
                        scene.push_layer(None, Some(mode), Some(0.7), masked.then(|| vello_cpu::Mask::from_parts(values, width, height)), None);
                        open.push(true);
                    }
                    2 => {
                        canvas.push_clip_layer(&path);
                        scene.push_clip_layer(&path);
                        open.push(true);
                    }
                    3 => match open.pop() {
                        Some(true) => {
                            canvas.pop_layer();
                            scene.pop_layer();
                        }
                        Some(false) => {
                            canvas.pop_clip_path();
                            scene.pop_clip();
                        }
                        None => {}
                    },
                    kind => {
                        let mode = if dice.below(3) == 0 { mode } else { BlendMode::default() };
                        canvas.set_paint(color);
                        scene.set_paint(color);
                        canvas.set_blend_mode(mode);
                        scene.set_blend_mode(mode);
                        if kind == 4 {
                            canvas.stroke_path(&path);
                            scene.stroke_path(&path);
                        } else if kind == 5 {
                            canvas.fill_rect(&path.bounding_box());
                            scene.fill_path(&path.bounding_box().to_path(0.1));
                        } else {
                            canvas.fill_path(&path);
                            scene.fill_path(&path);
                        }
                    }
                }
            }
            // Clips may stay, layers may not.
            for _ in open.iter().filter(|layer| **layer) {
                canvas.pop_layer();
                scene.pop_layer();
            }
            let (mut ours, mut theirs) = (Pixmap::new(width, height), Pixmap::new(width, height));
            canvas.render_to_pixmap(&mut ours);
            scene.render(&mut theirs, &mut vello_cpu::Resources::new());
            painted += theirs.data().iter().filter(|p| p.a > 0).count();
            // Where a path crosses itself within a pixel, its coverage depends on which other lines
            // are on the scene, so single pixels differ.
            let differs = |a: &[u8; 4], b: &[u8; 4]| a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 4);
            let (ours, theirs) = (ours.data_as_u8_slice().as_chunks::<4>().0, theirs.data_as_u8_slice().as_chunks::<4>().0);
            let here = ours.iter().zip(theirs).filter(|(a, b)| differs(a, b)).count();
            assert!(here <= 60, "round {round}, {width} x {height}: {here} pixels differ");
            off += here;
        }
        assert!(painted > 5_000_000 && off < painted / 10_000, "{off} of {painted} pixels differ");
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

    /// Clips hold coverage only while they are in force: a page may set any number one after the other,
    /// but inside one another they run out of room like paths do.
    #[test]
    fn clips_inside_one_another_are_kept_to_the_budget() {
        let clip = Circle::new((300.0, 50.0), 290.0).to_path(0.1);
        let mut canvas = Canvas::new(600, 100);
        canvas.set_max_coverage(1_000_000);
        for _ in 0..1_000 {
            canvas.push_clip_path(&clip);
            canvas.fill_rect(&Rect::new(1.0, 1.0, 2.0, 2.0));
            canvas.pop_clip_path();
        }
        assert!(!canvas.coverage_full(), "one clip at a time");
        canvas.set_paint(RED);
        for _ in 0..1_000 {
            canvas.push_clip_path(&clip);
        }
        canvas.fill_rect(&Rect::new(0.0, 0.0, 600.0, 100.0));
        assert!(canvas.coverage_full(), "a thousand clips at a time");
        let mut pixmap = Pixmap::new(600, 100);
        canvas.render_to_pixmap(&mut pixmap);
        assert!(pixmap.data_as_u8_slice().iter().all(|v| *v == 0), "nothing is painted without its clip");
    }

    /// A clip around the whole canvas changes nothing, so any number of them costs nothing.
    #[test]
    fn clips_of_the_whole_canvas_are_free() {
        let mut canvas = Canvas::new(600, 100);
        canvas.set_max_coverage(1_000_000);
        canvas.set_paint(RED);
        for _ in 0..10_000 {
            canvas.push_clip_path(&Rect::new(0.0, -5.0, 600.0, 100.0).to_path(0.1));
        }
        canvas.push_clip_path(&Rect::new(0.0, 0.0, 300.0, 100.0).to_path(0.1));
        canvas.fill_rect(&Rect::new(0.0, 0.0, 600.0, 100.0));
        assert!(!canvas.coverage_full());
        let mut pixmap = Pixmap::new(600, 100);
        canvas.render_to_pixmap(&mut pixmap);
        let red = |x: u16| pixmap.sample(x, 50).r;
        assert_eq!([red(0), red(299), red(300), red(599)], [255, 255, 0, 0]);
    }

    /// The last cell may be a pixel wide, and a path may lie around it: vello_cpu fails there when
    /// the path is clipped (`next.x - x` in vello_common's `clip.rs`).
    #[test]
    fn a_narrow_last_cell_is_drawn() {
        for width in [1, 2, 3, 257, 258, 259] {
            let mut canvas = Canvas::new(width, 40);
            canvas.set_paint(RED);
            canvas.push_clip_path(&Circle::new((100.0, 20.0), 400.0).to_path(0.1));
            canvas.push_layer(None, Some(1.0), Some(Mask::new(&vec![255; usize::from(width) * 40], width, 40)));
            canvas.fill_path(&Circle::new((100.0, 20.0), 300.0).to_path(0.1));
            canvas.pop_layer();
            let mut pixmap = Pixmap::new(width, 40);
            canvas.render_to_pixmap(&mut pixmap);
            assert!(pixmap.data_as_u8_slice().as_chunks::<4>().0.iter().all(|p| *p == [255, 0, 0, 255]), "{width} pixels");
        }
    }

    /// Found among a million random paths: the rectangle reaches past the canvas, and the clip has an
    /// edge there. Drawn as a rectangle it made vello_cpu subtract with overflow.
    #[test]
    fn a_clipped_rectangle_past_the_right_side_is_drawn() {
        let clip = "M4,0 C6.287,3.576 6.413,-5.988 0.211,3.164 C-3.789,-0.836 -1.096,6.317 -4.751,3.868 L-10.252,7.868 L-8.87,5.194 L-8.87,5.535 Z";
        let mut canvas = Canvas::new(3, 130);
        canvas.push_clip_path(&BezPath::from_svg(clip).expect("a path"));
        canvas.fill_rect(&Rect::new(1.2559999999999998, 3.1050000000000004, 4.063, 3.8260000000000005));
        canvas.pop_clip_path();
        canvas.render_to_pixmap(&mut Pixmap::new(3, 130));
    }

    #[test]
    fn only_rectangles_are_taken_for_one() {
        let path = |points: &[(f64, f64)], closed: bool| {
            let mut path = BezPath::new();
            path.move_to(points[0]);
            points[1..].iter().for_each(|p| path.line_to(*p));
            if closed {
                path.close_path();
            }
            path
        };
        let square = [(0.0, 0.0), (9.0, 0.0), (9.0, 7.0), (0.0, 7.0)];
        let expected = Some(Rect::new(0.0, 0.0, 9.0, 7.0));
        assert_eq!(rectangle(&path(&square, true), Affine::IDENTITY), expected);
        assert_eq!(rectangle(&path(&square, false), Affine::IDENTITY), expected, "filling closes it");
        assert_eq!(rectangle(&path(&[&square[..], &square[..1]].concat(), true), Affine::IDENTITY), expected, "back at the start");
        assert_eq!(rectangle(&Rect::new(9.0, 7.0, 0.0, 0.0).to_path(0.1), Affine::scale(2.0)), Some(Rect::new(0.0, 0.0, 18.0, 14.0)));
        let turned = Affine::new([0.0, 1.0, -1.0, 0.0, 7.0, 0.0]);
        assert_eq!(rectangle(&path(&square, true), turned), Some(Rect::new(0.0, 0.0, 7.0, 9.0)), "a quarter turn");
        for (points, what) in [
            (&[(0.0, 0.0), (9.0, 0.0), (9.0, 7.0), (9.0, 0.0)][..], "there and back"),
            (&[(0.0, 0.0), (9.0, 0.0), (9.0, 7.0)][..], "a triangle"),
            (&[(0.0, 0.0), (9.0, 7.0), (9.0, 0.0), (0.0, 7.0)][..], "crossed"),
            (&[(0.0, 0.0), (9.0, 0.0), (9.0, 7.0), (4.0, 7.0), (4.0, 0.0)][..], "ends elsewhere"),
        ] {
            assert_eq!(rectangle(&path(points, true), Affine::IDENTITY), None, "{what}");
        }
        assert_eq!(rectangle(&path(&square, true), Affine::rotate(0.1)), None);
        assert_eq!(rectangle(&BezPath::new(), Affine::IDENTITY), None);
    }

    #[test]
    fn a_path_with_an_endless_coordinate_counts_as_the_whole_canvas() {
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut path = BezPath::new();
            path.move_to((10.0, 10.0));
            path.line_to((v, 20.0));
            path.line_to((10.0, 30.0));
            let extent = Extent::of(&path, false, Affine::IDENTITY, 100, 100).expect("may paint");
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
        assert_eq!(stored(&canvas), 0, "the path is left out");
        // The index still reaches past what the last path may add, on the largest canvas pages are drawn on.
        const { assert!(MAX_COVERAGE + 8192 * 8192 < 1 << 31) };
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

    /// The cells an image is painted in do not show, whatever the shape, the blend mode or the clip.
    #[test]
    fn cells_leave_no_seams() {
        let gray = Pixmap::from_parts([90, 90, 90, 180].repeat(16), 4, 4, PixelMetadata::new(ImageAlphaType::AlphaPremultiplied, true));
        let image = Image {
            image: ImageSource::Pixmap(Arc::new(gray)),
            sampler: ImageSampler { x_extend: Extend::Repeat, y_extend: Extend::Repeat, quality: ImageQuality::Medium, alpha: 1.0 },
        };
        for blend in [BlendMode::default(), BlendMode::new(Mix::Multiply, Compose::SrcOver), BlendMode::new(Mix::Normal, Compose::Copy)] {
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
                    None => canvas.set_paint(AlphaColor::<Srgb>::new([0.5, 0.5, 0.5, 180.0 / 255.0])),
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
