//! [`NavigateBar`]: the options of the Zoom, Rotate View and Hand tools, as members of the app's options bar.

use super::NavigationOptions;
use crate::canvas::ViewTarget;
use crate::contract::Bind;
use craft_behavior::CanvasView;

/// The members of one tool's bar.
#[allow(clippy::large_enum_variant, reason = "built once per frame and matched at once; boxing the Zoom variant would allocate every frame")]
enum Members<'a> {
    Zoom { view: Bind<'a, CanvasView>, target: ViewTarget, options: &'a mut NavigationOptions, out: Bind<'a, bool> },
    RotateView { view: Bind<'a, CanvasView> },
    Hand { options: &'a mut NavigationOptions },
}

/// The options of a navigation tool (Zoom, Rotate View, Hand), shown as children of the app's options bar, as in
/// Photoshop.
///
/// The members:
///
/// - **Zoom:** Zoom In and Zoom Out as icon segments over the tool's direction, the Zoom field, then Resize Windows to
///   Fit and Scrubby Zoom, then 100%, Fit Screen and Fill Screen.
/// - **Rotate View:** the Angle field, then Reset View.
/// - **Hand:** Scroll All Windows, then 100%, Fit Screen and Fill Screen.
///
/// The fields edit the bound view: Zoom is the canvas view's zoom field (percent, the document's range widened to the
/// current zoom, ladder steps, the centre kept); Angle is in degrees from -180 to 180. The buttons are the
/// [`ViewCommands`]: they act on the canvas that holds the key focus (else the one that held it last), which applies
/// them with its document and eases them under Animated Zoom; their enabled state comes from that canvas. The check
/// boxes write into the [`NavigationOptions`].
#[must_use = "show the bar's children with `show`"]
#[derive(crate::contract::Pattern)]
pub struct NavigateBar<'a> {
    members: Members<'a>,
}
