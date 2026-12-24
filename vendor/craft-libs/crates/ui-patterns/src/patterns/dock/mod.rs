//! The docking pattern: `DockArea` and `DockPanels` on `SplitArea` and `DockGroup`, and `PaneArea` for task panes.

pub(crate) mod area;
mod hide;
pub(crate) mod switcher;
pub(crate) mod workspace_dialogs;
// Task panes: docked panes as shell panes, floating panes as floating frames.
pub(crate) mod panes;

pub use area::DockArea;
pub use panes::{PaneArea, PaneContent, PaneSpec, PaneState};
