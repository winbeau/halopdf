//! The title bar's window side: which window the app's bar lets the OS move, and on macOS the `NSWindow.movable`
//! flag that follows it.

use crate::runtime::egui::viewports;
use egui::Context;

/// Records that the OS may move the running viewport's window in this pass (`true`) or not. `AppShell` writes `false`
/// for a pass that draws no title bar, or AppKit drags the window from the transparent strip; an app that draws its
/// window without `AppShell` does the same. A move band shown later in the pass still allows the move where a press
/// would go to it.
pub fn set_window_movable(ctx: &Context, movable: bool) {
    viewports::write_movable(ctx, movable);
}

// The bar, its title and its two ends.
pub(crate) mod bar;
mod measure;
pub(crate) mod page_band;
mod style;
mod title;

pub use bar::TitleBar;
pub(super) use page_band::{PageBand, room as page_band_room};
pub use title::Title;
