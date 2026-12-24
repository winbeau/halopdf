//! The docking pattern: `DockArea` and `DockPanels` on `SplitArea` and `DockGroup`, and `PaneArea` for task panes.

pub(crate) mod area;
mod hide;
// Task panes: docked panes as shell panes, floating panes as floating frames.
pub(crate) mod panes;

pub use area::DockArea;
pub(in crate) use panes::PaneArea; /*G4*/
pub(in crate) use panes::PaneContent; /*G4*/
pub(in crate) use panes::PaneSpec; /*G4*/
pub(in crate) use panes::PaneState; /*G4*/
