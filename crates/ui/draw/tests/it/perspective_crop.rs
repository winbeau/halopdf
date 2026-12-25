//! The Perspective Crop quad and tool through the public API: the pure quad rules, the quad's gestures and keys as a
//! canvas control, and the tool's box drag and four clicks on the background.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Vec2};
use halopdf_behavior::CanvasView;
use halopdf_behavior::kurbo::{Point, Rect as DocRect, Size};
use halopdf_draw::ui::crop::{PerspectiveCropQuad, grid_lines, grid_steps, is_valid};
use halopdf_ui::canvas::Canvas;
use halopdf_ui::contract::{Bind, Show as _, ShowContainer as _};
use halopdf_ui::runtime::access::Role;
use halopdf_ui::testing::{Fixture, trial};

const SIZE: Size = Size::new(400.0, 300.0);
const SHIFT: Modifiers = Modifiers { shift: true, ..Modifiers::NONE };
const ALT: Modifiers = Modifiers { alt: true, ..Modifiers::NONE };
/// The bounds of the bounded quad, around the upright quad of the trials.
const BOUNDS: DocRect = DocRect::new(60.0, 50.0, 340.0, 240.0);

/// The screen point of document point `(x, y)` on the fixture's canvas: the view shows (200, 150) at its centre.
fn screen(fixture: &Fixture, x: f64, y: f64) -> Pos2 {
    let canvas = fixture.by_role(Role::CANVAS).into_iter().next().expect("a canvas");
    canvas.center() + Vec2::new(x as f32 - 200.0, y as f32 - 150.0)
}

fn button(fixture: &mut Fixture, at: Pos2, pressed: bool, modifiers: Modifiers) {
    fixture.hold(modifiers);
    fixture.frame(vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers }]);
}

/// A drag in document points over four moves; the last move and the release hold `last`, the others `first`.
fn drag_on(fixture: &mut Fixture, from: (f64, f64), to: (f64, f64), first: Modifiers, last: Modifiers) {
    let (from, to) = (screen(fixture, from.0, from.1), screen(fixture, to.0, to.1));
    fixture.hold(first);
    fixture.frame(vec![Event::PointerMoved(from)]);
    button(fixture, from, true, first);
    for step in 1..=4 {
        let mods = if step == 4 { last } else { first };
        fixture.hold(mods);
        fixture.frame(vec![Event::PointerMoved(from + (to - from) * (step as f32 / 4.0))]);
    }
    button(fixture, to, false, last);
    fixture.hold(Modifiers::NONE);
    fixture.frame(Vec::new());
}

/// The quad on a canvas, driven by pointer events.
struct Rig {
    fixture: Fixture,
    quad: Rc<RefCell<Option<[Point; 4]>>>,
    /// Whether the quad reported `apply` in any frame since the last [`Rig::enter_applies`].
    apply: Rc<Cell<bool>>,
}

impl Rig {
    fn new() -> Self {
        let quad = Rc::new(RefCell::new(None));
        let apply = Rc::new(Cell::new(false));
        let (shown, applied) = (Rc::clone(&quad), Rc::clone(&apply));
        let mut fixture = Fixture::new(move |ui| {
            let room = ui.available_rect_before_wrap();
            let view = CanvasView::new(room, Point::new(200.0, 150.0), 1.0);
            let _ = Canvas::new("Document").document(SIZE).view(view).show(ui, |ui, body| {
                let mut quad = shown.borrow_mut();
                let output = PerspectiveCropQuad::new("Perspective crop", Bind::bound(&mut *quad)).show_at(ui, body.rect);
                applied.set(applied.get() || output.apply);
            });
        });
        fixture.settle();
        Rig { fixture, quad, apply }
    }

    /// A drag over four moves; the last move and the release hold `last`, the others `first`.
    fn drag_with(&mut self, from: (f64, f64), to: (f64, f64), first: Modifiers, last: Modifiers) {
        self.fixture.frame(Vec::new());
        drag_on(&mut self.fixture, from, to, first, last);
    }

    fn drag(&mut self, from: (f64, f64), to: (f64, f64), mods: Modifiers) {
        self.drag_with(from, to, mods, mods);
    }

    fn click(&mut self, at: (f64, f64)) {
        let at = screen(&self.fixture, at.0, at.1);
        self.fixture.hold(Modifiers::NONE);
        self.fixture.frame(vec![Event::PointerMoved(at)]);
        button(&mut self.fixture, at, true, Modifiers::NONE);
        button(&mut self.fixture, at, false, Modifiers::NONE);
        self.fixture.frame(Vec::new());
    }

    fn set(&self, quad: [(f64, f64); 4]) {
        *self.quad.borrow_mut() = Some(quad.map(|(x, y)| Point::new(x, y)));
    }

    fn quad(&self) -> Option<[Point; 4]> {
        *self.quad.borrow()
    }

    /// Presses Enter and whether the quad applied.
    fn enter_applies(&mut self) -> bool {
        self.fixture.frame(Vec::new());
        self.apply.set(false);
        self.fixture.key(Key::Enter, Modifiers::NONE);
        self.fixture.frame(Vec::new());
        self.apply.take()
    }
}

fn near(got: Option<[Point; 4]>, want: [(f64, f64); 4]) -> bool {
    got.is_some_and(|q| q.iter().zip(want).all(|(p, (x, y))| (p.x - x).abs() < 1e-3 && (p.y - y).abs() < 1e-3))
}

/// The quad alone on a canvas, kept inside [`BOUNDS`], starting at `start`; and its value.
fn bounded(start: [Point; 4]) -> (Fixture, Rc<RefCell<Option<[Point; 4]>>>) {
    let quad = Rc::new(RefCell::new(Some(start)));
    let shown = Rc::clone(&quad);
    let mut fixture = Fixture::new(move |ui| {
        let room = ui.available_rect_before_wrap();
        let view = CanvasView::new(room, Point::new(200.0, 150.0), 1.0);
        let _ = Canvas::new("Document").document(SIZE).view(view).show(ui, |ui, body| {
            let mut quad = shown.borrow_mut();
            let _ = PerspectiveCropQuad::new("Perspective crop", Bind::bound(&mut *quad)).bounds(BOUNDS).show_at(ui, body.rect);
        });
    });
    fixture.settle();
    (fixture, quad)
}

fn inside(q: &[Point; 4]) -> bool {
    q.iter().all(|p| p.x >= BOUNDS.x0 - 1e-6 && p.x <= BOUNDS.x1 + 1e-6 && p.y >= BOUNDS.y0 - 1e-6 && p.y <= BOUNDS.y1 + 1e-6)
}

/// Whether `b` is `a` moved without a change of shape.
fn same_shape(a: &[Point; 4], b: &[Point; 4]) -> bool {
    let by = b[0] - a[0];
    a.iter().zip(b).all(|(p, q)| ((*q - *p) - by).hypot() < 1e-6)
}

fn on_right_edge(x: f64) -> bool {
    (x - BOUNDS.x1).abs() < 1e-6
}

#[trial]
fn grid_lines_meet_at_the_quads_vanishing_points() {
    let view = CanvasView::new(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0)), Point::new(200.0, 150.0), 1.0);
    let upright = [Point::new(100.0, 50.0), Point::new(300.0, 50.0), Point::new(300.0, 190.0), Point::new(100.0, 190.0)];
    let lines = grid_lines(&view, &upright, 48.0);
    assert_eq!(lines.len(), 2 * (grid_steps(200.0, 48.0) - 1), "one line per step boundary in each direction");
    assert!(lines.iter().all(|[a, b]| (a.x - b.x).abs() < 1e-3 || (a.y - b.y).abs() < 1e-3), "an upright box has an axis-aligned grid");

    // A trapezoid narrower at the top: its rows crowd towards the far edge, as the object's own lines do.
    let trapezoid = [Point::new(150.0, 50.0), Point::new(250.0, 50.0), Point::new(300.0, 250.0), Point::new(100.0, 250.0)];
    let mut rows: Vec<f32> = grid_lines(&view, &trapezoid, 48.0).iter().filter(|[a, b]| (a.y - b.y).abs() < 1e-3).map(|[a, _]| a.y).collect();
    rows.sort_by(f32::total_cmp);
    let gaps: Vec<f32> = rows.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert!(gaps.len() >= 2 && gaps.windows(2).any(|pair| (pair[0] - pair[1]).abs() > 0.5), "perspective rows are not evenly spaced: {gaps:?}");
}

#[trial]
fn corner_drags_with_modifiers_and_clicks() {
    let mut rig = Rig::new();

    // Corner drags on an upright quad.
    let upright = [(100.0, 80.0), (300.0, 80.0), (300.0, 220.0), (100.0, 220.0)];
    let by = (340.0, 230.0);
    rig.set(upright);
    rig.drag((300.0, 220.0), by, SHIFT);
    assert!(
        near(rig.quad(), [(100.0, 80.0), (300.0, 80.0), (340.0, 220.0), (100.0, 220.0)]),
        "Shift locks the axis moved less along: {:?}",
        rig.quad()
    );
    rig.set(upright);
    rig.drag((300.0, 220.0), by, ALT);
    assert!(near(rig.quad(), [(100.0, 80.0), (340.0, 80.0), (340.0, 230.0), (100.0, 230.0)]), "Alt keeps the rectangle: {:?}", rig.quad());
    rig.set(upright);
    rig.drag_with((300.0, 220.0), by, ALT, Modifiers::NONE);
    assert!(
        near(rig.quad(), [(100.0, 80.0), (300.0, 80.0), (340.0, 230.0), (100.0, 220.0)]),
        "releasing Alt mid-drag puts the neighbours back: {:?}",
        rig.quad()
    );
    rig.set([(120.0, 80.0), (300.0, 80.0), (300.0, 220.0), (100.0, 220.0)]);
    rig.drag((300.0, 220.0), (320.0, 230.0), ALT);
    assert!(near(rig.quad(), [(120.0, 80.0), (300.0, 80.0), (320.0, 230.0), (100.0, 220.0)]), "a skewed quad's corner moves alone: {:?}", rig.quad());
    rig.set(upright);
    rig.drag((300.0, 220.0), (50.0, 220.0), ALT);
    assert!(
        near(rig.quad(), [(100.0, 80.0), (50.0, 80.0), (50.0, 220.0), (100.0, 220.0)]),
        "Alt past the opposite corner along x keeps the corners as they lie, a mirrored box: {:?}",
        rig.quad()
    );
    assert!(rig.quad().is_some_and(|q| is_valid(&q)), "a mirrored box is valid");
    assert!(rig.enter_applies(), "Enter applies a mirrored box");
    rig.set(upright);
    rig.drag((300.0, 220.0), (50.0, 40.0), ALT);
    assert!(
        near(rig.quad(), [(100.0, 80.0), (50.0, 80.0), (50.0, 40.0), (100.0, 40.0)]),
        "Alt past the opposite corner on both axes keeps the corners as they lie, a box turned upside down: {:?}",
        rig.quad()
    );
    assert!(rig.enter_applies(), "Enter applies an upside-down box");
    // A bow-tie and a quad with three corners on a line are invalid in either winding and do not apply.
    for quad in [[(100.0, 80.0), (300.0, 220.0), (300.0, 80.0), (100.0, 220.0)], [(100.0, 80.0), (200.0, 80.0), (300.0, 80.0), (200.0, 220.0)]] {
        let points = quad.map(|(x, y)| Point::new(x, y));
        assert!(!is_valid(&points) && !is_valid(&[points[0], points[3], points[2], points[1]]), "{quad:?} is invalid");
        rig.set(quad);
        assert!(!rig.enter_applies(), "Enter does not apply {quad:?}");
    }

    // A click on a corner with no drag changes nothing.
    rig.set(upright);
    rig.click((300.0, 220.0));
    assert!(near(rig.quad(), upright), "a click moves nothing: {:?}", rig.quad());
}

#[trial]
fn a_bounded_quad_stays_inside_its_bounds_whatever_moves_it() {
    let upright = [(100.0, 80.0), (300.0, 80.0), (300.0, 220.0), (100.0, 220.0)].map(|(x, y)| Point::new(x, y));
    let (mut fixture, quad) = bounded(upright);
    let value = |quad: &Rc<RefCell<Option<[Point; 4]>>>| quad.borrow().expect("a quad");

    // An Alt corner drag past the bounds' corner: the corner and its moved neighbours stop at the edges.
    drag_on(&mut fixture, (300.0, 220.0), (370.0, 270.0), ALT, ALT);
    let q = value(&quad);
    assert!(inside(&q), "an Alt corner drag stays inside: {q:?}");
    assert!(on_right_edge(q[2].x) && (q[2].y - BOUNDS.y1).abs() < 1e-6, "the dragged corner stops at the edges: {q:?}");
    assert!((q[1].x - q[2].x).abs() < 1e-6 && (q[3].y - q[2].y).abs() < 1e-6 && q[0] == upright[0], "Alt still keeps the rectangle: {q:?}");

    // A whole-quad drag past the bounds keeps its shape: the farthest corner stops at the edge, the rest follow.
    *quad.borrow_mut() = Some(upright);
    fixture.frame(Vec::new());
    drag_on(&mut fixture, (200.0, 150.0), (290.0, 180.0), Modifiers::NONE, Modifiers::NONE);
    let moved = value(&quad);
    assert!(inside(&moved) && same_shape(&upright, &moved), "a moved quad stays inside with its shape: {moved:?}");
    assert!(on_right_edge(moved[1].x) && moved != upright, "the move stops at the edge: {moved:?}");

    // The arrows on the whole quad: one step in, then a far step out stops at the edge.
    fixture.key(Key::ArrowLeft, Modifiers::NONE);
    fixture.frame(Vec::new());
    let left = value(&quad);
    assert!(left[1].x < moved[1].x && same_shape(&moved, &left), "an arrow moves the whole quad: {left:?}");
    fixture.key(Key::ArrowRight, SHIFT);
    fixture.frame(Vec::new());
    let back = value(&quad);
    assert!(inside(&back) && same_shape(&moved, &back) && on_right_edge(back[1].x), "a nudge out stops at the edge: {back:?}");

    // The arrows on a picked corner: a press on it picks it, and a far nudge out stops it at the edge.
    let corner = screen(&fixture, back[2].x, back[2].y);
    fixture.frame(vec![Event::PointerMoved(corner)]);
    button(&mut fixture, corner, true, Modifiers::NONE);
    button(&mut fixture, corner, false, Modifiers::NONE);
    fixture.frame(Vec::new());
    assert_eq!(value(&quad), back, "a click on a corner moves nothing");
    fixture.key(Key::ArrowLeft, SHIFT);
    fixture.frame(Vec::new());
    let pulled = value(&quad);
    assert!(pulled[2].x < back[2].x && pulled[1] == back[1], "an arrow moves the picked corner alone: {pulled:?}");
    for _ in 0..2 {
        fixture.key(Key::ArrowRight, SHIFT);
        fixture.frame(Vec::new());
    }
    let pushed = value(&quad);
    assert!(inside(&pushed) && on_right_edge(pushed[2].x), "a corner nudged out stops at the edge: {pushed:?}");
}
