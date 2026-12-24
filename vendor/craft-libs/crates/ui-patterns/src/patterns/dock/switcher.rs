//! `WorkspaceSwitcher`: a select over the workspace set's names with the workspace commands in its list.

use craft_behavior::dock::WorkspaceSet;

/// The switcher at the end of an options bar: a small select showing the current workspace's name. Its list has the
/// built-in and saved workspaces, then Reset, New, Delete and Lock Workspace as the `WorkspaceCommands` rows. A row
/// fires its command, which the host takes with its other app commands and runs with `run_workspace`; the host
/// switches with `WorkspaceSet::select`. The switcher edits nothing.
#[must_use = "show the switcher with `show`"]
#[derive(crate::contract::Pattern)]
#[pattern(probe(WorkspaceSwitcher<'static, u32>))]
pub struct WorkspaceSwitcher<'a, P> {
    set: &'a WorkspaceSet<P>,
}
