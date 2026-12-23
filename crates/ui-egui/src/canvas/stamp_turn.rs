//! The handle that turns the selected stamp about its centre, as a picture's does: a knob over its top edge. Near an upright
//! angle it stops there, and with Shift it goes in steps.

use craft::ui::runtime::env::Env;
use egui::{Color32, CursorIcon, Pos2, Rect, Sense, Stroke, Vec2, vec2};
use halopdf_engine::{Document, Edit, StampShape};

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
        Some((page, index, shape, placed.rect, corners, centre))
    });
    let Some((page, index, shape, paper, corners, centre)) = shown else {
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
    let top = corners[0].lerp(corners[1], 0.5);
    let up = (top - centre).normalized();
    let up = if up == Vec2::ZERO { vec2(0.0, -1.0) } else { up };
    // Below the stamp where the page's upper edge leaves no room over it.
    let (edge, knob) = {
        let over = top + up * OFF;
        let under = centre + (centre - top) - up * OFF;
        if turning.is_none() && over.y < geo.viewport.top() + RADIUS { (centre + (centre - top), under) } else { (top, over) }
    };
    let angle = |at: Pos2| (at - centre).angle().to_degrees();

    let id = ui.id().with(("stamp-turn", page, index));
    let hit = ui.interact(Rect::from_center_size(knob, Vec2::splat(4.0 * RADIUS)), id, Sense::drag());
    hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tl!("Turn the stamp")));
    let held = hit.dragged();
    if hit.drag_started() {
        // From where the button went down: the pointer has moved since.
        let from = ui.input(|input| input.pointer.press_origin()).or(hit.interact_pointer_pos()).unwrap_or(knob);
        session.signature_drag.turning = Some(Turning { page, index, from: angle(from), by: 0.0, settling: false });
    }
    let mut edit = None;
    if let Some(turning) = &mut session.signature_drag.turning {
        if held && let Some(at) = hit.interact_pointer_pos() {
            let by = (angle(at) - turning.from + 180.0).rem_euclid(360.0) - 180.0;
            // How the top edge leans on screen before it is turned.
            let base = corners.map(|at| turned(at, centre, -turning.by));
            let leans = (base[1] - base[0]).angle().to_degrees();
            turning.by = caught(by, leans, ui.input(|input| input.modifiers.shift));
        }
        let given_up = ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if given_up || !held {
            let by = f64::from(turning.by);
            if hit.drag_stopped() && !given_up && by.abs() > 0.05 {
                // Counterclockwise in user space, whichever way the page is shown.
                edit = Some(Edit::ShapeStamp { page, index, shape: StampShape { turn: shape.turn - by, ..shape } });
            } else {
                session.signature_drag.turning = None;
            }
        }
    }

    let hit = hit.on_hover_cursor(CursorIcon::Grab);
    if held {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    }
    let line = {
        let [r, g, b, _] = Env::of(ui).tokens.color.accent.solid.0;
        Color32::from_rgb(r, g, b)
    };
    let painter = ui.painter().with_clip_rect(geo.viewport);
    if held {
        let outline: Vec<Pos2> = corners.into_iter().chain([corners[0]]).collect();
        ui.painter().with_clip_rect(paper.intersect(geo.viewport)).add(egui::Shape::line(outline, Stroke::new(1.0, line)));
    }
    painter.line_segment([edge, knob], Stroke::new(1.0, line));
    painter.circle(knob, if hit.hovered() || held { RADIUS + 1.0 } else { RADIUS }, Color32::WHITE, Stroke::new(1.5, line));
    edit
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
        assert_eq!(turned(Pos2::new(1.0, 0.0), Pos2::ZERO, 90.0).round(), Pos2::new(0.0, 1.0), "clockwise on screen");
    }
}
