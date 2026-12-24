//! The canvas preset's slot keys and `CanvasPanel`, which lays out the canvas panel in the body of a document editor's
//! shell. The editor's slots are the canvas setters of `AppShell` (`title_bar_if`, `options_bar`, `status`).
//!
//! ```text
//! +-----------------------------------------+
//! | title                                   |
//! | options                                 |
//! +-----------------------------------------+
//! |  body (dock with toolbar, canvas panel) |
//! +-----------------------------------------+
//! | status                                  |
//! +-----------------------------------------+
//!
//! canvas panel:  +----------------------+
//!                | document tabs        |
//!                +----------------------+
//!                | document             |
//!                +----------------------+
//! ```

use super::app_shell::RegionBody;
use crate::contract::{BodyCx, Outcome, Props as _, ShowContainer as _};
use egui::Ui;

/// The slot keys of the preset.
pub mod slots {
    use crate::runtime::env::SlotKey;

    /// The title bar: the menu bar and window controls.
    pub const TITLE: SlotKey = "title";
    /// The options bar, below the title.
    pub(in crate) const OPTIONS: SlotKey = "options";
    /// The status bar, the lowest bottom bar.
    pub const STATUS: SlotKey = "status";
}

/// The canvas panel of a dock: the document tab strip flush against the document, then the document area, over the
/// canvas surround. Fill the tab strip with `tabs::DocumentTabs`.
///
/// - **Tabs.** They show in normal mode when the host says so (`ShellCx::tabs_visible`), or while documents are
///   [`opening`](CanvasPanel::opening) (a file that is still loading has a tab). Body-only mode shows no tabs.
/// - **Surround.** The document area shows the canvas surround, and a double click on its empty room is
///   [`empty_double`](CanvasPanelOutput::empty_double).
///
/// With no documents the host shows its start screen instead, or the panel with an empty document area. Outside a
/// shell the panel shows everything.
#[must_use = "show the panel with `show`"]
#[derive(crate::contract::Pattern, crate::contract::Props)]
pub(in crate) struct CanvasPanel<'a> {
    /// The document tab strip.
    #[prop(func = "FnMut(&mut Ui, &mut BodyCx<'_>)")]
    tabs: Option<RegionBody<'a>>,
    /// Documents are opening: the tab strip shows even when the host hides the tabs, in normal mode.
    #[prop]
    opening: bool,
}

impl<'a> CanvasPanel<'a> {
    /// A panel with no tab strip.
    pub(in crate) fn new() -> Self {
        CanvasPanel { tabs: None, opening: false }
    }
}

impl Default for CanvasPanel<'_> {
    fn default() -> Self {
        Self::new()
    }
}
