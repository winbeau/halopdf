//! The drawing of the round widget.

use egui::Pos2;
use halopdf_ui::primitives::{Draw, PaintShape, StrokeWidth};

use super::style::CornerStyle;

/// Paints one round widget centred at `at`: the filled ring and its dot. The one painter of the look, which the
/// transform box's live-line midpoint shares.
pub(crate) fn paint_widget(draw: &Draw<'_>, at: Pos2, style: &CornerStyle) {
    let ring = PaintShape::Circle(at, style.widget / 2.0);
    draw.fill(&ring, style.fill);
    draw.stroke(&ring, StrokeWidth::Medium, style.color);
    draw.fill(&PaintShape::Circle(at, style.dot / 2.0), style.color);
}
