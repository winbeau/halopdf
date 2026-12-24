//! The brush cursor: the tip's outline as the user's cursor preferences ask for it, and the aliased tip's pixel cell.

use crate::canvas::canvas_space;
use crate::contract::{Access, Common, Component, Cx, PaintUi, Role};
use crate::primitives::PaintShape;
use crate::style::{ComponentStyle, StyleCx};
use craft_behavior::kurbo::Rect as DocRect;
use craft_behavior::{CanvasView, Input, Metrics};
use egui::{CornerRadius, Pos2, Rect, Response};


/// The screen rect of `cell` through `view` on the pixel grid of `pixels_per_point`; `None` for a cell that is not
/// finite. A `pixels_per_point` that is not finite and positive counts as 1.
fn snapped_cell(view: &CanvasView, cell: DocRect, pixels_per_point: f32) -> Option<Rect> {
    if ![cell.x0, cell.y0, cell.x1, cell.y1].iter().all(|v| v.is_finite()) {
        return None;
    }
    let ppp = if pixels_per_point.is_finite() && pixels_per_point > 0.0 { pixels_per_point } else { 1.0 };
    let snap = |v: f32| (v * ppp).round() / ppp;
    let corners = view.quad(cell);
    let bounds = corners.iter().skip(1).fold(Rect::from_min_max(corners[0], corners[0]), |r, p| r.union(Rect::from_min_max(*p, *p)));
    Some(Rect::from_min_max(Pos2::new(snap(bounds.min.x), snap(bounds.min.y)), Pos2::new(snap(bounds.max.x), snap(bounds.max.y))))
}

/// The style of the pixel cell.
#[derive(Clone, Debug, Default, PartialEq, ComponentStyle)]
#[non_exhaustive]
pub struct TipCellStyle {
    #[style(metrics)]
    metrics: Metrics,
}

/// An aliased tip's whole-pixel cell on the pixel grid, outlined as a square or a disc: what a pencil shows under the
/// hidden pointer. Shown at the canvas rect, in a canvas given a view.
#[derive(crate::contract::Component)]
#[component(canvas_control, content_painter)]
pub struct TipCell {
    #[common]
    common: Common,
    cell: DocRect,
    round: bool,
}

impl TipCell {
    /// The cell `cell` in document units, a disc when `round`.
    pub(in crate) fn new(cell: DocRect, round: bool) -> Self {
        TipCell { common: Common::new(), cell, round }
    }
}

impl Component for TipCell {
    const ROLE: Role = Role::GROUP;
    const ALT_ROLES: &'static [Role] = &[Role::None];
    const INPUT: Input = Input::Display;
    const PARTS: bool = false;
    const STOPS: bool = false;
    const OVERLAYS: bool = false;
    const SHOWS_LABEL: bool = false;
    type Style = TipCellStyle;
    type Output = Response;

    fn style(_: &StyleCx<'_>, _: TipCellStyleKey) -> TipCellStyle {
        TipCellStyle::default()
    }

    fn paint(&mut self, ui: &mut PaintUi<'_>, cx: &Cx<'_, Self>) {
        let Some(space) = canvas_space(&cx.env) else { return };
        let Some(rect) = snapped_cell(&space.view, self.cell, space.pixels_per_point) else { return };
        let painter = ui.content_painter(cx);
        let shape = if self.round { PaintShape::Circle(rect.center(), rect.width() / 2.0) } else { PaintShape::Rect(rect, CornerRadius::ZERO) };
        painter.outline(&shape);
    }

    fn access(&self, access: &mut Access, _: &Cx<'_, Self>) {
        access.role(Role::None);
    }

    fn finish(self, cx: Cx<'_, Self>) -> Response {
        cx.response.clone()
    }
}
