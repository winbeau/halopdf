//! `FullWindowTitle`: the text of a full-window dialog's title strip.

use crate::runtime::env::Label;

/// The title strip's text: the workspace's name, then in brackets what it works on and the zoom on screen,
/// "Liquify (Layer 1, 66.67%)". Without a subject "Liquify (66.67%)"; without a zoom "Adaptive Wide Angle (Layer 1)"; with
/// neither just the name.
///
/// - A trailing ellipsis of the name is dropped, so a menu item's name ("Liquify…") can be passed as it is.
/// - The zoom shows up to two decimals (`Units::zoom_percent`), in the user's language and digits.
/// - [`label`](Self::label) is the text for a dialog's title row; [`show`](Self::show) draws it as one line that
///   elides at the end and shows whole in a tooltip.
#[derive(crate::contract::Pattern)]
#[must_use = "show the title with `show` or take its text with `label`"]
pub struct FullWindowTitle {
    name: Label,
    subject: Option<Label>,
    zoom: Option<f64>,
}
