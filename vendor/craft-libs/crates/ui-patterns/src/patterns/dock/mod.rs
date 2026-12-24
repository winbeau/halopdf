//! The docking pattern: `DockArea` and `DockPanels` on `SplitArea` and `DockGroup`, and `PaneArea` for task panes.

mod words;

pub(crate) mod area;
mod hide;
pub(crate) mod switcher;
pub(crate) mod workspace_dialogs;
// Task panes: docked panes as shell panes, floating panes as floating frames.
pub(crate) mod panes;

pub use area::DockArea; /*G58*/
pub(in crate) use area::DockAreaOutput; /*G58*/
pub(in crate) use area::InvalidGeometry; /*G58*/
pub use panes::PaneArea; /*G59*/
pub(in crate) use panes::PaneAreaOutput; /*G59*/
pub(in crate) use panes::PaneCommands; /*G59*/
pub use panes::PaneContent; /*G59*/
pub(in crate) use panes::PaneEdges; /*G59*/
pub(in crate) use panes::PaneFrame; /*G59*/
pub(in crate) use panes::PaneFrameOutput; /*G59*/
pub(in crate) use panes::PaneFrameStyle; /*G59*/
pub(in crate) use panes::PanePlace; /*G59*/
pub(in crate) use panes::PaneRequest; /*G59*/
pub use panes::PaneSpec; /*G59*/
pub use panes::PaneState; /*G59*/
pub(in crate) use panes::SidePolicy; /*G59*/
pub(in crate) use switcher::WorkspaceSwitcher; /*G60*/
pub(in crate) use switcher::WorkspaceSwitcherOutput; /*G60*/
pub(in crate) use words::WorkspaceDialogWords;
pub(in crate) use workspace_dialogs::DeleteWorkspaceDialog; /*G61*/
pub(in crate) use workspace_dialogs::DeleteWorkspaceDialogOutput; /*G61*/
pub(in crate) use workspace_dialogs::HostedDeleteWorkspace; /*G61*/
pub(in crate) use workspace_dialogs::HostedNewWorkspace; /*G61*/
pub(in crate) use workspace_dialogs::NewWorkspace; /*G61*/
pub(in crate) use workspace_dialogs::NewWorkspaceDialog; /*G61*/
pub(in crate) use workspace_dialogs::NewWorkspaceDialogOutput; /*G61*/
