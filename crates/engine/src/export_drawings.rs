//! The shapes a page draws (boxes, arrows, lines, charts), for Export ▸ PowerPoint, where each becomes
//! a shape that can be edited.
//!
//! Gradients, patterns, spot colours and see-through edges are not followed: a shape in one of them is
//! left out, and one that is half see-through gets the colour it has on white. A shape is cut to the
//! box around the page's clip, not to its outline.

use halopdf_content::{Matrix, Op, ops};
use halopdf_cos::{DecodeBudget, Dict, Document, Object};
use halopdf_export::{Drawing, Drawn, Step};

/// Forms nested deeper than this aren't followed.
const MAX_FORM_DEPTH: usize = 12;
/// Past these a page is a map or a drawing of a machine: what is left is left out, and said.
const MAX_DRAWINGS: usize = 3_000;
const MAX_STEPS: usize = 200_000;

type Rect = [f64; 4];

/// A colour space as far as its colours are understood: how many components they have.
#[derive(Clone, Copy, PartialEq)]
enum Space {
    Known(usize),
    Unknown,
}

/// What a paint operator uses: the colour, `None` for one that isn't understood, and how much of
/// what is under it shows.
#[derive(Clone, Copy)]
struct Paint {
    space: Space,
    colour: Option<[f64; 3]>,
    alpha: f64,
}

impl Paint {
    /// Black, as a page begins.
    const START: Self = Self { space: Space::Known(1), colour: Some([0.0; 3]), alpha: 1.0 };

    fn seen(&self) -> Option<[f64; 3]> {
        self.colour.filter(|_| self.alpha > 0.02).map(|c| c.map(|v| (v * self.alpha + 1.0 - self.alpha).clamp(0.0, 1.0)))
    }
}

#[derive(Clone, Copy)]
struct State {
    matrix: Matrix,
    fill: Paint,
    stroke: Paint,
    width: f64,
    clip: Rect,
}

/// The shapes of page `index` of `doc`, in the order they are drawn, and its pictures of which only a
/// part shows, in user space; whether some shapes had to be left out for their number.
pub(crate) fn page_drawings(doc: &Document, index: usize) -> (Drawn, bool) {
    let Some(page) = halopdf_model::page_at(doc, index) else { return (Drawn::default(), false) };
    let resources = page.dict.get(b"Resources").and_then(|r| doc.dict(r)).unwrap_or_default();
    let mut budget = DecodeBudget::page();
    let pieces = page.dict.get(b"Contents").map(|c| budget.decode_contents(doc, c)).unwrap_or_default();
    let commands: Vec<Vec<u8>> = pieces.into_iter().filter_map(Result::ok).collect();
    let crop = page.crop(doc);
    let state = State { matrix: Matrix::IDENTITY, fill: Paint::START, stroke: Paint::START, width: 1.0, clip: crop };
    let mut walk = Walk { doc, resources: &resources, budget, out: Vec::new(), cropped: Vec::new(), steps: 0, full: false, page: crop };
    walk.read(&commands.join(&b'\n'), &resources, state, 0);
    (Drawn { shapes: walk.out, cropped: walk.cropped }, walk.full)
}

struct Walk<'a> {
    doc: &'a Document,
    /// The page's.
    resources: &'a Dict,
    budget: DecodeBudget,
    out: Vec<Drawing>,
    cropped: Vec<[Rect; 2]>,
    steps: usize,
    /// A limit was reached.
    full: bool,
    page: Rect,
}

/// An outline being built.
#[derive(Default)]
struct Outline {
    steps: Vec<Step>,
    at: [f64; 2],
    start: [f64; 2],
    /// The clip it becomes once it has been painted.
    clips: bool,
}

impl Walk<'_> {
    fn read(&mut self, commands: &[u8], resources: &Dict, mut state: State, depth: usize) {
        let mut stack = Vec::new();
        let mut path = Outline::default();
        for op in ops(commands) {
            if self.full {
                return;
            }
            let name = std::str::from_utf8(&op.op).unwrap_or_default();
            match name {
                "q" => stack.push(state),
                "Q" => state = stack.pop().unwrap_or(state),
                "cm" => {
                    if let Some(m) = Matrix::from_operands(&op.operands) {
                        state.matrix = m.then(&state.matrix);
                    }
                }
                "w" => state.width = op.num(0).filter(|w| w.is_finite()).unwrap_or(state.width).max(0.0),
                "gs" => self.graphics_state(&op, resources, &mut state),
                "m" | "l" | "c" | "v" | "y" | "h" | "re" => self.build(&op, &mut path, &state.matrix),
                "W" | "W*" => path.clips = true,
                "f" | "F" | "f*" => self.paint(&mut path, &mut state, true, false),
                "S" => self.paint(&mut path, &mut state, false, true),
                "B" | "B*" => self.paint(&mut path, &mut state, true, true),
                "s" | "b" | "b*" => {
                    path.steps.push(Step::Close);
                    self.paint(&mut path, &mut state, name != "s", true);
                }
                "n" => self.paint(&mut path, &mut state, false, false),
                "Do" => self.form(&op, resources, &state, depth),
                other => self.colour(other, &op, resources, &mut state),
            }
        }
    }

    fn build(&mut self, op: &Op, path: &mut Outline, matrix: &Matrix) {
        self.steps += 1;
        if self.steps > MAX_STEPS {
            self.full = true;
            return;
        }
        let to = |x: f64, y: f64| {
            let (x, y) = matrix.apply(x, y);
            [x, y]
        };
        match std::str::from_utf8(&op.op).unwrap_or_default() {
            "m" => {
                if let Some([x, y]) = op.nums() {
                    path.steps.push(Step::Move(to(x, y)));
                    (path.at, path.start) = ([x, y], [x, y]);
                }
            }
            "l" => {
                if let Some([x, y]) = op.nums() {
                    path.steps.push(Step::Line(to(x, y)));
                    path.at = [x, y];
                }
            }
            "h" => {
                path.steps.push(Step::Close);
                path.at = path.start;
            }
            "re" => {
                if let Some([x, y, w, h]) = op.nums() {
                    let corners = [to(x + w, y), to(x + w, y + h), to(x, y + h)];
                    path.steps.push(Step::Move(to(x, y)));
                    path.steps.extend(corners.map(Step::Line));
                    path.steps.push(Step::Close);
                    (path.at, path.start) = ([x, y], [x, y]);
                }
            }
            curve => {
                let points = match (curve, op.nums::<6>(), op.nums::<4>()) {
                    ("c", Some([a, b, c, d, x, y]), _) => [[a, b], [c, d], [x, y]],
                    ("v", _, Some([c, d, x, y])) => [path.at, [c, d], [x, y]],
                    ("y", _, Some([a, b, x, y])) => [[a, b], [x, y], [x, y]],
                    _ => return,
                };
                let [a, b, c] = points.map(|[x, y]| to(x, y));
                path.steps.push(Step::Curve(a, b, c));
                path.at = points[2];
            }
        }
    }

    /// Ends the path: paints it, and has it clip what follows if it was told to.
    fn paint(&mut self, path: &mut Outline, state: &mut State, fills: bool, strokes: bool) {
        let done = std::mem::take(path);
        // The scale of the line's width, whatever the axes are turned to.
        let [a, b, c, d, ..] = state.matrix.0;
        let width = state.width * (a * d - b * c).abs().sqrt();
        let drawing = Drawing {
            outline: done.steps,
            fill: state.fill.seen().filter(|_| fills),
            stroke: state.stroke.seen().filter(|_| strokes).map(|colour| (colour, width.max(0.25))),
        };
        let Some(bounds) = drawing.bounds() else { return };
        if (drawing.fill.is_some() || drawing.stroke.is_some())
            && let Some(drawing) = self.clipped(drawing, bounds, state.clip)
        {
            if self.out.len() >= MAX_DRAWINGS {
                self.full = true;
                return;
            }
            self.out.push(drawing);
        }
        if done.clips {
            state.clip = common(state.clip, bounds).unwrap_or([0.0; 4]);
        }
    }

    /// `drawing` as far as `clip` lets it show; `None` when it doesn't, or is the page's paper.
    fn clipped(&self, drawing: Drawing, bounds: Rect, clip: Rect) -> Option<Drawing> {
        let grown = |r: Rect, by: f64| [r[0] - by, r[1] - by, r[2] + by, r[3] + by];
        let shown = common(grown(bounds, 0.01), clip)?;
        let area = |r: Rect| (r[2] - r[0]).max(0.0) * (r[3] - r[1]).max(0.0);
        if drawing.stroke.is_none() && self.out.is_empty() && area(shown) >= 0.98 * area(self.page) {
            return None;
        }
        let inside = |r: Rect, of: Rect| r[0] >= of[0] && r[1] >= of[1] && r[2] <= of[2] && r[3] <= of[3];
        if inside(bounds, grown(clip, 1.0)) {
            return Some(drawing);
        }
        // A box is cut; of another shape that is mostly hidden, nothing sensible is left.
        let straight = drawing.outline.iter().all(|s| !matches!(s, Step::Curve(..)));
        let lines = drawing.outline.iter().filter(|s| matches!(s, Step::Line(_))).count();
        if straight && (3..=4).contains(&lines) && drawing.stroke.is_none() {
            let [x0, y0, x1, y1] = shown;
            let outline = vec![Step::Move([x0, y0]), Step::Line([x1, y0]), Step::Line([x1, y1]), Step::Line([x0, y1]), Step::Close];
            return Some(Drawing { outline, ..drawing });
        }
        (area(bounds) <= 1.5 * area(shown)).then_some(drawing)
    }

    fn form(&mut self, op: &Op, resources: &Dict, state: &State, depth: usize) {
        let object = op.name(0).and_then(|name| self.doc.dict(resources.get(b"XObject")?)?.get(name).map(|o| self.doc.resolve(o)));
        let Some(Object::Stream(form)) = object.as_deref() else { return };
        if form.dict.name(b"Subtype") == Some(b"Image") {
            // A picture fills the unit square.
            let whole = state.matrix.bbox([0.0, 0.0, 1.0, 1.0]);
            let hidden = |part: Rect| part.iter().zip(whole).any(|(a, b)| (a - b).abs() > 1.0);
            if let Some(part) = common(whole, state.clip).filter(|p| hidden(*p) && p[2] - p[0] > 0.5 && p[3] - p[1] > 0.5)
                && self.cropped.len() < MAX_DRAWINGS
            {
                self.cropped.push([whole, part]);
            }
            return;
        }
        if form.dict.name(b"Subtype") != Some(b"Form") || depth >= MAX_FORM_DEPTH || !self.budget.enter_form() {
            return;
        }
        let Ok(commands) = self.budget.decode(form) else { return };
        let numbers = |key: &[u8]| {
            let list = self.doc.resolve(form.dict.get(key)?);
            list.as_array()?.iter().map(|v| self.doc.resolve(v).as_f64()).collect::<Option<Vec<f64>>>()
        };
        let mut inner = *state;
        if let Some(m) = numbers(b"Matrix").and_then(|m| <[f64; 6]>::try_from(m).ok()) {
            inner.matrix = Matrix(m).then(&state.matrix);
        }
        if let Some(b) = numbers(b"BBox").and_then(|b| <[f64; 4]>::try_from(b).ok()) {
            inner.clip = common(state.clip, inner.matrix.bbox(b)).unwrap_or([0.0; 4]);
        }
        let own = form.dict.get(b"Resources").and_then(|r| self.doc.dict(r));
        let own = own.or_else(|| halopdf_model::resources::lent(self.doc, resources, self.resources));
        self.read(&commands, own.as_ref().unwrap_or(resources), inner, depth + 1);
    }

    fn graphics_state(&self, op: &Op, resources: &Dict, state: &mut State) {
        let named = op.name(0).and_then(|name| self.doc.dict(self.doc.dict(resources.get(b"ExtGState")?)?.get(name)?));
        let Some(named) = named else { return };
        let number = |key: &[u8]| named.get(key).and_then(|v| self.doc.resolve(v).as_f64()).filter(|v| v.is_finite());
        if let Some(alpha) = number(b"ca") {
            state.fill.alpha = alpha.clamp(0.0, 1.0);
        }
        if let Some(alpha) = number(b"CA") {
            state.stroke.alpha = alpha.clamp(0.0, 1.0);
        }
        if let Some(width) = number(b"LW") {
            state.width = width.max(0.0);
        }
    }

    fn colour(&self, name: &str, op: &Op, resources: &Dict, state: &mut State) {
        let numbers: Vec<f64> = op.operands.iter().filter_map(Object::as_f64).collect();
        // Capital letters are for lines.
        let paint = if name.starts_with(|c: char| c.is_ascii_uppercase()) { &mut state.stroke } else { &mut state.fill };
        let device = |n: usize| (Space::Known(n), rgb(&numbers).filter(|_| numbers.len() == n));
        match name {
            "g" | "G" => (paint.space, paint.colour) = device(1),
            "rg" | "RG" => (paint.space, paint.colour) = device(3),
            "k" | "K" => (paint.space, paint.colour) = device(4),
            "cs" | "CS" => {
                paint.space = op.name(0).map_or(Space::Unknown, |n| self.space(n, resources));
                paint.colour = (paint.space != Space::Unknown).then_some([0.0; 3]);
            }
            "sc" | "scn" | "SC" | "SCN" => {
                paint.colour = if paint.space == Space::Known(numbers.len()) { rgb(&numbers) } else { None };
            }
            _ => {}
        }
    }

    fn space(&self, name: &[u8], resources: &Dict) -> Space {
        let of_name = |n: &[u8]| match n {
            b"DeviceGray" | b"CalGray" => Some(Space::Known(1)),
            b"DeviceRGB" | b"CalRGB" => Some(Space::Known(3)),
            b"DeviceCMYK" => Some(Space::Known(4)),
            _ => None,
        };
        if let Some(known) = of_name(name) {
            return known;
        }
        let object = resources.get(b"ColorSpace").and_then(|c| self.doc.dict(c)).and_then(|c| c.get(name).map(|o| self.doc.resolve(o)));
        match object.as_deref() {
            Some(Object::Name(n)) => of_name(n),
            Some(Object::Array(a)) => match a.first().and_then(Object::as_name) {
                Some(b"ICCBased") => a.get(1).map(|p| self.doc.resolve(p)).and_then(|p| match &*p {
                    Object::Stream(profile) => profile.dict.int(b"N").and_then(|n| usize::try_from(n).ok()).map(Space::Known),
                    _ => None,
                }),
                Some(n) => of_name(n),
                None => None,
            },
            _ => None,
        }
        .unwrap_or(Space::Unknown)
    }
}

/// The part two boxes share.
fn common(a: Rect, b: Rect) -> Option<Rect> {
    let r = [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])];
    (r[0] <= r[2] && r[1] <= r[3]).then_some(r)
}

/// Grey, RGB or CMYK components as sRGB.
fn rgb(numbers: &[f64]) -> Option<[f64; 3]> {
    let part = |v: f64| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    match *numbers {
        [g] => Some([part(g); 3]),
        [r, g, b] => Some([part(r), part(g), part(b)]),
        [c, m, y, k] => Some([c, m, y].map(|v| (1.0 - part(v)) * (1.0 - part(k)))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    /// A form without `/Resources` that a form draws has the page's names too.
    #[test]
    fn a_shape_drawn_by_a_borrowed_name_is_taken_along() {
        let form = "/Type /XObject /Subtype /Form /BBox [0 0 200 200]";
        let stream = |dict: &str, data: &str| format!("<< {dict} /Length {} >>\nstream\n{data}\nendstream", data.len());
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /XObject << /Outer 5 0 R /Box 7 0 R >> >> >>"
                .to_string(),
            stream("", "/Outer Do"),
            stream(&format!("{form} /Resources << /XObject << /Inner 6 0 R >> >>"), "/Inner Do"),
            stream(form, "/Box Do"),
            stream(&format!("{form} /Resources << >>"), "1 0 0 rg 10 20 30 40 re f"),
        ];
        let body: String = objects.iter().enumerate().map(|(i, object)| format!("{} 0 obj\n{object}\nendobj\n", i + 1)).collect();
        let file = format!("%PDF-1.7\n{body}trailer << /Root 1 0 R /Size 8 >>\n%%EOF\n");
        let (drawn, cut_short) = page_drawings(&Document::open(Arc::new(file.into_bytes())).unwrap(), 0);
        assert!(!cut_short);
        let shapes: Vec<_> = drawn.shapes.iter().map(|shape| (shape.bounds(), shape.fill)).collect();
        assert_eq!(shapes, [(Some([10.0, 20.0, 40.0, 60.0]), Some([1.0, 0.0, 0.0]))]);
    }
}
