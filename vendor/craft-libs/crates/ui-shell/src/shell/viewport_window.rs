//! `ViewportWindow`: an app window in its own OS window where windows exist, else a dialog layer over the parent.

use crate::contract::{Outcome, Overlay, Pattern, Props, SaveKey, ShowContainer as _};
use crate::runtime::env::Label;
use crate::runtime::overlay::Backdrop;

/// A window of the app with a body the app fills.
///
/// The app calls [`show`](ViewportWindow::show) on every pass the window should exist and stops calling it to close
/// the window, which it does when the output asks for it.
///
/// - **Placement.** The window opens in its own OS window where there are any, else as a dialog layer over its
///   parent. [`overlay`](ViewportWindow::overlay) changes that layer, which also gives the OS window its limits and
///   place: `size_limits`, `placed` and `resizable`.
/// - **App-modal.** By default the window blocks nothing. [`app_modal`](ViewportWindow::app_modal) makes the app's
///   other windows ignore input while it is open, and a press on one raises this window.
/// - **Keys.** Escape asks to close an app-modal window, unless a popup in it is open; a tool window ignores it.
#[must_use = "show the window with `show`"]
#[derive(Pattern, Props)]
pub(in crate) struct ViewportWindow {
    title: Label,
    /// Makes the app's other windows ignore input while this one is open, with `backdrop` over them where the window is
    /// a layer (`Backdrop::Scrim` dims them, `Backdrop::None` leaves them as they are). Without it the window blocks
    /// nothing.
    #[prop(name = "app_modal")]
    modal: Option<Backdrop>,
    /// Changes the layer the window has where windows are unavailable, whose limits and place its OS window takes.
    overlay: Option<Box<dyn FnOnce(Overlay) -> Overlay>>,
    /// Keeps the window's place and size across runs under `key`.
    #[prop]
    remember: Option<SaveKey>,
}

impl ViewportWindow {
    /// A window titled `title` that blocks nothing.
    pub(in crate) fn new(title: impl Into<Label>) -> Self {
        ViewportWindow { title: title.into(), modal: None, overlay: None, remember: None }
    }
}
