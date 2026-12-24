//! The Window › Workspace commands and how they change the workspace set.

use std::hash::Hash;

/// The Window › Workspace commands over the workspace set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, craft_ui_macros::CommandSet)]
#[command(prefix = "workspace")]
#[non_exhaustive]
pub enum WorkspaceCommands {
    /// Return the current workspace to its stored layout.
    #[command(label = "Reset Workspace")]
    Reset,
    /// Ask for a name and save the live layout under it.
    #[command(label = "New Workspace…")]
    New,
    /// Ask which saved workspace to delete.
    #[command(label = "Delete Workspace…")]
    Delete,
    /// Refuse moves and closes until it is unlocked; resizing still works.
    #[command(label = "Lock Workspace", kind = "toggle")]
    Lock,
}

