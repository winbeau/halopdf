//! [`CornerStyle`]: the round widget's look, from tokens. Every size is the same at every Size: the widget sits on the
//! document.

use halopdf_behavior::Metrics;
use halopdf_ui::style::{ComponentStyle, StyleColor, StyleCx};

/// What [`paint_widget`](super::paint_widget) draws.
#[derive(Clone, Debug, PartialEq, ComponentStyle)]
#[non_exhaustive]
pub struct CornerStyle {
    #[style(metrics)]
    pub(super) metrics: Metrics,
    /// The widget's diameter.
    pub(super) widget: f32,
    /// The inner dot's diameter.
    pub(super) dot: f32,
    /// The fill: `overlay.handle_fill`.
    pub(super) fill: StyleColor,
    /// The outline and the dot: `overlay.line`.
    pub(super) color: StyleColor,
}

impl CornerStyle {
    /// The widget's look in `cx`.
    pub(crate) fn from_cx(cx: &StyleCx<'_>) -> CornerStyle {
        let tokens = cx.tokens;
        CornerStyle {
            metrics: Metrics::new(),
            widget: tokens.size.handle.md,
            dot: tokens.size.handle.sm,
            fill: cx.color(tokens.color.overlay.handle_fill),
            color: cx.color(tokens.color.overlay.line),
        }
    }
}
