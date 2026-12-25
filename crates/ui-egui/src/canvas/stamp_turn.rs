//! The handle that turns the selected stamp about its centre, as a picture's does: a knob over its top edge. Near an upright
//! angle it stops there, and with Shift it goes in steps.

use egui::{Pos2, Rect, Response, Vec2, vec2};
use halopdf_behavior::{CursorIcon, HitLevel, HitPriority, HitShape, Metrics, PartKey, PressPhase, PressState, Sense};
use halopdf_engine::{Document, Edit, StampShape};
use halopdf_ui::contract::{Access, Common, Component, Cx, MeasureCx, Name, PaintUi, PartsCx, Pointer as _, Props as _, Role, Show as _};
use halopdf_ui::primitives::{PaintShape, StrokeWidth};
use halopdf_ui::style::{ComponentStyle, StyleColor, StyleCx};

use super::signature_drag::{Turning, turned};
use super::{PageBody, PageGeometry, PageSession, PageXform};

/// How far the knob is from the stamp's edge, and its radius, in points on screen.
const OFF: f32 = 22.0;
const RADIUS: f32 = 5.0;
/// Within this many degrees of a quarter turn the stamp stops at it.
const CATCH: f32 = 3.0;
/// The steps with Shift.
const STEP: f32 = 15.0;

/// The stamp's own corners on screen, from its top left clockwise, and its centre.
fn frame(xf: &PageXform, doc: &Document, page: usize, rect: [f32; 4], shape: &StampShape) -> Option<([Pos2; 4], Pos2)> {
    let info = doc.info.pages.get(page)?;
    let (cx, cy) = (f64::from(rect[0] + rect[2]) / 2.0, f64::from(rect[1] + rect[3]) / 2.0);
    let (sin, cos) = shape.turn.to_radians().sin_cos();
    let on_screen = |dx: f64, dy: f64| {
        let [x, y] = info.user_to_view_f64(cx + dx * cos - dy * sin, cy + dx * sin + dy * cos);
        xf.norm_to_screen(x as f32 / xf.pw, y as f32 / xf.ph)
    };
    let (w, h) = (shape.width / 2.0, shape.height / 2.0);
    let corners = [(-w, h), (w, h), (w, -h), (-w, -h)].map(|(dx, dy)| on_screen(dx, dy));
    corners.iter().all(|at| at.is_finite()).then_some((corners, on_screen(0.0, 0.0)))
}

/// How far the upright box around `corners` reaches from its middle in the direction `up`.
fn to_frame(corners: &[Pos2; 4], up: Vec2) -> f32 {
    let half = Rect::from_points(corners).size() / 2.0;
    let along = |half: f32, up: f32| if up.abs() > 1e-4 { half / up.abs() } else { f32::INFINITY };
    along(half.x, up.x).min(along(half.y, up.y))
}

/// `by` as the stamp takes it, which leans `leans` degrees clockwise on screen before it is turned.
fn caught(by: f32, leans: f32, steps: bool) -> f32 {
    let to = leans + by;
    let step = if steps { STEP } else { 90.0 };
    let near = (to / step).round() * step;
    if steps || (to - near).abs() < CATCH { near - leans } else { by }
}

/// Shows the handle of the selected stamp and turns the stamp with it. The edit comes back once it is let go.
pub(super) fn handle(ui: &mut egui::Ui, body: &PageBody<'_>, session: &mut PageSession, doc: &Document, geo: PageGeometry<'_>) -> Option<Edit> {
    let one = session.comments.selection().len() == 1;
    let selected = session.comments.primary().filter(|_| one && session.comments.tool.in_flight().is_none());
    let shown = selected.and_then(|(page, index)| {
        let stamp = doc.info.annotations.iter().find(|a| (a.page, a.index) == (page, index) && a.subtype == "Stamp" && !a.locked)?;
        let (shape, placed) = (doc.stamp_shape(page, index)?, body.pages.iter().find(|placed| placed.page == page)?);
        let (corners, centre) = frame(&geo.xform_of(placed), doc, page, stamp.rect, &shape)?;
        Some((page, index, shape, corners, centre))
    });
    let Some((page, index, shape, corners, centre)) = shown else {
        if session.signature_drag.turning.is_some_and(|turning| !turning.settling) {
            session.signature_drag.turning = None;
        }
        return None;
    };
    let turning = session.signature_drag.turning.filter(|turning| (turning.page, turning.index) == (page, index));
    if turning.is_some_and(|turning| turning.settling) {
        return None;
    }
    let by = turning.map_or(0.0, |turning| turning.by);
    let corners = corners.map(|at| turned(at, centre, by));
    let up = (corners[0].lerp(corners[1], 0.5) - centre).normalized();
    let up = if up == Vec2::ZERO { vec2(0.0, -1.0) } else { up };
    // The stalk starts at the frame around the selected stamp, and at the stamp's own edge while it turns. It is on the other
    // side of the stamp where the page's upper edge leaves no room over it.
    let reach = turning.map_or_else(
        || {
            let reach = to_frame(&corners, up);
            if centre.y + up.y * (reach + OFF) < geo.viewport.top() + RADIUS { -reach } else { reach }
        },
        |turning| turning.reach,
    );
    let own = (corners[1] - corners[2]).length() / 2.0;
    let edge = centre + up * if turning.is_some() { own * reach.signum() } else { reach };
    let knob = centre + up * (reach + OFF * reach.signum());
    let angle = |at: Pos2| (at - centre).angle().to_degrees();
    let mut press = PressState::IDLE;
    let held = turning.is_some();
    TurnHandle::new(edge, knob, held.then_some(corners), &mut press).show_at(ui, body.rect);

    if let PressPhase::DragStart { start, .. } = press.phase {
        // From where the button went down: the pointer has moved since.
        session.signature_drag.turning = Some(Turning { page, index, from: angle(start.origin), by: 0.0, reach, settling: false });
    }
    let turning = session.signature_drag.turning.as_mut().filter(|turning| (turning.page, turning.index) == (page, index))?;
    match press.phase {
        PressPhase::DragStart { pos, .. } | PressPhase::Drag { pos, .. } | PressPhase::Release { pos, .. } => {
            let by = (angle(pos) - turning.from + 180.0).rem_euclid(360.0) - 180.0;
            // How the top edge leans on screen before it is turned.
            let base = corners.map(|at| turned(at, centre, -turning.by));
            let leans = (base[1] - base[0]).angle().to_degrees();
            turning.by = caught(by, leans, press.mods.shift);
        }
        PressPhase::Held { .. } => {}
        // Escape gives the drag up, and so does whatever else takes the pointer.
        _ => session.signature_drag.turning = None,
    }
    let by = session.signature_drag.turning.map_or(0.0, |turning| f64::from(turning.by));
    if !matches!(press.phase, PressPhase::Release { .. }) {
        return None;
    }
    if by.abs() < 0.05 {
        session.signature_drag.turning = None;
        return None;
    }
    // Counterclockwise in user space, whichever way the page is shown.
    Some(Edit::ShapeStamp { page, index, shape: StampShape { turn: shape.turn - by, ..shape } })
}

const KNOB: PartKey = PartKey::new("knob");

/// The style of the handle, that of a picture's.
#[derive(Clone, Debug, PartialEq, ComponentStyle)]
#[non_exhaustive]
pub struct TurnHandleStyle {
    #[style(metrics)]
    metrics: Metrics,
    fill: StyleColor,
    line: StyleColor,
}

/// The knob, its stalk, and the stamp's outline while it turns.
// `unregistered`: it needs a live document with a stamp, so the suite has no sample of it.
#[derive(halopdf_ui::contract::Component)]
#[component(canvas_control, unregistered)]
struct TurnHandle<'a> {
    #[common]
    common: Common,
    edge: Pos2,
    knob: Pos2,
    outline: Option<[Pos2; 4]>,
    press: &'a mut PressState,
}

impl<'a> TurnHandle<'a> {
    fn new(edge: Pos2, knob: Pos2, outline: Option<[Pos2; 4]>, press: &'a mut PressState) -> Self {
        TurnHandle { common: Common::new(), edge, knob, outline, press }.label(tl!("Turn the stamp"))
    }
}

impl Component for TurnHandle<'_> {
    const ROLE: Role = Role::GROUP;
    const STOPS: bool = false;
    const OVERLAYS: bool = false;
    const SHOWS_LABEL: bool = false;
    type Style = TurnHandleStyle;
    type Output = Response;

    fn style(cx: &StyleCx<'_>, _: TurnHandleStyleKey) -> TurnHandleStyle {
        let colors = &cx.tokens.color;
        TurnHandleStyle { metrics: Metrics::new(), fill: cx.color(colors.overlay.handle_fill), line: cx.color(colors.overlay.handle_stroke) }
    }

    fn measure(&mut self, _: &MeasureCx<'_, Self>) -> Vec2 {
        Vec2::ZERO
    }

    fn sense(&self) -> Sense {
        Sense::empty()
    }

    fn parts(&mut self, _: Rect, cx: &mut PartsCx<'_, Self>) {
        cx.part(KNOB, HitShape::circle(self.knob, 2.0 * RADIUS))
            .sense(Sense::DRAG)
            .priority(HitPriority::new(HitLevel::Handle, 0))
            .cursor(CursorIcon::Grab)
            .tooltip(tl!("Turn the stamp"));
    }

    fn update(&mut self, cx: &mut Cx<'_, Self>) {
        *self.press = cx.part(KNOB).press;
    }

    fn paint(&mut self, ui: &mut PaintUi<'_>, cx: &Cx<'_, Self>) {
        let draw = ui.draw();
        if let Some(outline) = self.outline {
            draw.stroke(&PaintShape::Polygon(outline.to_vec()), StrokeWidth::Thin, cx.style.line);
        }
        draw.stroke(&PaintShape::Path(vec![self.edge, self.knob]), StrokeWidth::Thin, cx.style.line);
        let part = cx.part(KNOB);
        let knob = PaintShape::Circle(self.knob, if part.hovered || part.press.phase.is_press() { RADIUS + 1.0 } else { RADIUS });
        draw.fill(&knob, cx.style.fill);
        draw.stroke(&knob, StrokeWidth::Thin, cx.style.line);
    }

    fn access(&self, access: &mut Access, _: &Cx<'_, Self>) {
        access.node(KNOB, Role::BUTTON).name = Name::Text(tl!("Turn the stamp").to_owned());
    }

    fn finish(self, cx: Cx<'_, Self>) -> Response {
        cx.response.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stops_upright_and_goes_in_steps_with_shift() {
        assert_eq!(caught(2.0, 0.0, false), 0.0);
        assert_eq!(caught(28.0, 0.0, false), 28.0);
        // Leaning 30 degrees, 58 more are nearly a quarter turn.
        assert_eq!(caught(58.0, 30.0, false), 60.0);
        assert_eq!(caught(20.0, 0.0, true), 15.0);
        assert_eq!(caught(-50.0, 5.0, true), -50.0);
        let square = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| Pos2::new(x, y));
        assert_eq!(to_frame(&square, vec2(0.0, -1.0)), 1.0);
        assert!((to_frame(&square, vec2(1.0, 1.0).normalized()) - 2.0_f32.sqrt()).abs() < 1e-5, "as far as its corner");
        assert_eq!(turned(Pos2::new(1.0, 0.0), Pos2::ZERO, 90.0).round(), Pos2::new(0.0, 1.0), "clockwise on screen");
    }
}
