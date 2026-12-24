//! The docking pattern: `DockArea` and `DockPanels` on `SplitArea` and `DockGroup`, and `PaneArea` for task panes.

mod words;

pub(crate) mod area;
mod hide;
pub(crate) mod switcher;
pub(crate) mod workspace_dialogs;
// Task panes: docked panes as shell panes, floating panes as floating frames.
pub(crate) mod panes;

pub(in crate) use area::DockArea; /*G58*/
 /*G58*/
pub(in crate) use area::InvalidGeometry; /*G58*/
pub(in crate) use panes::PaneArea; /*G59*/
 /*G59*/
 /*G59*/
 /*G59*/
 /*G59*/
pub(in crate) use panes::PaneFrame; /*G59*/
 /*G59*/
 /*G59*/
 /*G59*/
 /*G59*/
 /*G59*/
 /*G59*/
 /*G59*/
 /*G60*/
 /*G60*/
 /*G61*/
 /*G61*/
 /*G61*/
 /*G61*/
 /*G61*/
 /*G61*/
 /*G61*/
