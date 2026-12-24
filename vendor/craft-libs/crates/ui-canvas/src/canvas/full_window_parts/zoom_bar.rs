//! `FullWindowZoomBar`: the zoom strip under a full-window canvas.

use super::view::FullWindowView;
use crate::contract::Bind;
use crate::runtime::env::Label;

/// The strip under a full-window canvas: Zoom Out, Zoom In, a zoom select, then a progress bar while the preview
/// renders, or a note.
///
/// - **View.** The bar reads and writes the bound [`FullWindowView`]: a button, a pick or a view command the dialog
///   scope delivers (`Cmd+=`, `Cmd+-`, `Cmd+0`, `Cmd+1`) writes the next view through the binding.
/// - **Buttons.** Zoom Out and Zoom In are the [`ViewCommands`] zoom commands: label, chord and tooltip come from the
///   command, and each is disabled where a step would not move. The bar belongs inside a [`FullWindowDialog`],
///   which is the command scope; outside one the buttons are disabled.
/// - **Select.** "Zoom": Fit in View, 12.5 %, 25 %, 50 %, 100 %, 200 % and 400 %; a zoom off the menu (stepped to
///   300 %) is listed as itself in its place among them. A fitted view shows Fit in View.
/// - **Progress or note.** While [`progress`](Self::progress) is set, a progress bar (indeterminate for
///   `Some(None)`); otherwise the [`note`](Self::note) in the faint shade, caption type, cut with an ellipsis.
///
/// [`FullWindowDialog`]: crate::dialog::FullWindowDialog
#[derive(crate::contract::Pattern)]
#[must_use = "show the bar with `show`"]
pub struct FullWindowZoomBar<'a> {
    view: Bind<'a, FullWindowView>,
    progress: Option<Option<f32>>,
    note: Option<Label>,
}
