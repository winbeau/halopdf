//! `NewWorkspaceDialog` and `DeleteWorkspaceDialog`: the questions `run_workspace` returns as `WorkspaceAsk::Name`
//! and `WorkspaceAsk::Which`.

use crate::contract::Bind;
use craft_behavior::dock::{WorkspaceKeeps, WorkspaceSet};

/// What New Workspace answers: the name to pass to `WorkspaceSet::save` and what the workspace captures.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct NewWorkspace {
    /// The name as typed; `WorkspaceSet::save` trims it.
    pub name: String,
    /// The Capture boxes that were on.
    pub keeps: WorkspaceKeeps,
}

/// Window › Workspace › New Workspace…: a name for the live layout and the Capture boxes (Keyboard Shortcuts,
/// Menus, Toolbar).
///
/// - The name is checked with `WorkspaceSet::check_name`: OK is refused while it is empty, and a built-in's name
///   says why under the field. A saved workspace's name says that OK replaces it.
/// - The value starts empty, with every box off, each time the dialog opens. Enter is OK and Escape cancels.
/// - The host saves the answer with `WorkspaceSet::save`.
#[must_use = "show the dialog with `show`"]
#[derive(crate::contract::Pattern, crate::contract::Props)]
#[pattern(probe(NewWorkspaceDialog<'static, u32>))]
pub struct NewWorkspaceDialog<'a, P> {
    set: &'a WorkspaceSet<P>,
    /// The Capture boxes the dialog shows: the default shows all three; an app without menu or toolbar
    /// customizations leaves those out.
    #[prop]
    offered: WorkspaceKeeps,
    /// Binds the open state to `open`.
    #[prop(name = "opened")]
    open: Option<Bind<'a, bool>>,
    /// Binds the name and captures to `value`.
    #[prop(name = "value")]
    bound: Option<Bind<'a, NewWorkspace>>,
}

/// Window › Workspace › Delete Workspace…: one of the saved workspaces.
///
/// - The list holds the saved workspaces; the current one shows disabled with its reason, since
///   `WorkspaceSet::delete` refuses it. The pick starts on the first saved workspace that is not current.
/// - OK is refused while nothing deletable is picked. Enter is OK and Escape cancels.
/// - The host deletes the answer with `WorkspaceSet::delete`.
#[must_use = "show the dialog with `show`"]
#[derive(crate::contract::Pattern, crate::contract::Props)]
#[pattern(probe(DeleteWorkspaceDialog<'static, u32>))]
pub struct DeleteWorkspaceDialog<'a, P> {
    set: &'a WorkspaceSet<P>,
    /// Binds the open state to `open`.
    #[prop(name = "opened")]
    open: Option<Bind<'a, bool>>,
    /// Binds the picked workspace's id to `value`.
    #[prop(name = "value")]
    bound: Option<Bind<'a, String>>,
}
