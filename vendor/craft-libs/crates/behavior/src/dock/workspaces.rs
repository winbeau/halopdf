//! Named workspaces (Window › Workspace). A workspace is a saved [`Workspace`] layout plus which bars show;
//! the set holds the app's built-in workspaces, the user's saved ones, the current one,
//! Lock Workspace and Reset.

use std::{collections::BTreeMap, hash::Hash};

use super::{layout::Layout, workspace::Workspace};

/// Chrome a workspace remembers beside the dock layout: which bars show. The default shows every bar.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub(in crate) struct WorkspaceChrome {
    /// The menu bar shows.
    pub(in crate) menu_bar: bool,
    /// The tool rail shows.
    pub(in crate) tool_rail: bool,
    /// The options bar shows.
    pub(in crate) options_bar: bool,
    /// The status bar shows.
    pub(in crate) status_bar: bool,
}

impl Default for WorkspaceChrome {
    fn default() -> Self {
        Self { menu_bar: true, tool_rail: true, options_bar: true, status_bar: true }
    }
}

/// One named workspace.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(bound(deserialize = "P: serde::Deserialize<'de>"))]
#[non_exhaustive]
pub(in crate) struct NamedWorkspace<P> {
    /// Stable id (`"essentials"`, or a slug of a saved name).
    pub(in crate) id: String,
    /// What the menus and the switcher show.
    pub(in crate) name: String,
    /// The panel layout.
    pub(in crate) layout: Workspace<P>,
    /// Which bars show.
    pub(in crate) chrome: WorkspaceChrome,
    /// What it captured beside the panel layout.
    #[serde(flatten)]
    pub(in crate) keeps: WorkspaceKeeps,
}

/// What a saved workspace captures beside the panel layout (the Capture boxes of New Workspace). The application
/// stores and restores what each flag names; the set only records the choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub(in crate) struct WorkspaceKeeps {
    /// Keyboard shortcuts.
    #[serde(rename = "keeps_shortcuts", default)]
    pub(in crate) shortcuts: bool,
    /// Menu customizations.
    #[serde(rename = "keeps_menus", default)]
    pub(in crate) menus: bool,
    /// Toolbar customizations.
    #[serde(rename = "keeps_toolbar", default)]
    pub(in crate) toolbar: bool,
}

impl WorkspaceKeeps {
    /// Captures nothing beside the layout.
    pub(in crate) const NONE: WorkspaceKeeps = WorkspaceKeeps { shortcuts: false, menus: false, toolbar: false };
}

/// The app's workspaces: built-ins first, saved ones after, one current. It is a settings
/// section (serialized as [`Workspace`] is); the layouts of built-ins are
/// code, and only their user edits ([`edited`](Self::edited)) are stored. Files of an older
/// [`Workspace::VERSION`] load too.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(from = "StoredSet<P>", bound(deserialize = "P: serde::Deserialize<'de>"))]
#[non_exhaustive]
pub(in crate) struct WorkspaceSet<P> {
    /// Workspaces the app defines in code; the app supplies them again on every start, so they
    /// are not stored.
    #[serde(skip)]
    pub(in crate) builtin: Vec<NamedWorkspace<P>>,
    /// Workspaces the user saved.
    pub(in crate) saved: Vec<NamedWorkspace<P>>,
    /// Id of the current workspace.
    pub(in crate) current: String,
    /// Lock Workspace: pass it to [`Workspace::apply`] and [`Workspace::set_visible`]. Moves,
    /// floating and closes are refused; activating, opening, minimizing, resizing and
    /// recording native windows still work.
    pub(in crate) locked: bool,
    /// The live layout each workspace was left with, by id, until Reset or Delete. Photoshop
    /// remembers the state of each workspace this way.
    pub(in crate) edited: BTreeMap<String, Workspace<P>>,
}

impl<P> Default for WorkspaceSet<P> {
    fn default() -> Self {
        Self { builtin: Vec::new(), saved: Vec::new(), current: String::new(), locked: false, edited: BTreeMap::new() }
    }
}

impl<P> NamedWorkspace<P> {
    /// A workspace named `name` with the stable id `id`, showing every bar and capturing nothing beside the layout.
    pub(in crate) fn new(id: impl Into<String>, name: impl Into<String>, layout: Workspace<P>) -> Self {
        Self { id: id.into(), name: name.into(), layout, chrome: WorkspaceChrome::default(), keeps: WorkspaceKeeps::NONE }
    }
}

impl<P: Clone + Eq + Hash> WorkspaceSet<P> {
    /// A set of `builtin` workspaces with the first one current.
    pub(in crate) fn new(builtin: Vec<NamedWorkspace<P>>) -> Self {
        let current = builtin.first().map(|w| w.id.clone()).unwrap_or_default();
        Self { builtin, current, ..Self::default() }
    }

    /// The workspace with this id.
    pub fn find(&self, id: &str) -> Option<&NamedWorkspace<P>> {
        self.builtin.iter().chain(&self.saved).find(|w| w.id == id)
    }

    /// Whether `name` can be saved: the trimmed name, and the id of the saved workspace it would replace (any case),
    /// if any. An empty name and a built-in's name or id are refused.
    pub(in crate) fn check_name<'n>(&self, name: &'n str) -> Result<(&'n str, Option<&str>), WorkspaceError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(WorkspaceError::EmptyName);
        }
        let same = |other: &str| other.to_lowercase() == name.to_lowercase();
        if self.builtin.iter().any(|w| same(&w.name) || same(&w.id)) {
            return Err(WorkspaceError::NameTaken);
        }
        Ok((name, self.saved.iter().find(|w| same(&w.name)).map(|w| w.id.as_str())))
    }
}

/// Why a [`WorkspaceSet`] edit was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub(in crate) enum WorkspaceError {
    /// No workspace has the id.
    UnknownId,
    /// A built-in workspace already has the name.
    NameTaken,
    /// The name is empty after trimming.
    EmptyName,
    /// The current workspace cannot be deleted.
    CurrentCannotBeDeleted,
}

/// The file shape of a [`WorkspaceSet`], which also reads the files of format versions 1 and 2.
/// Those carried a `locked` and a `saved` layout on every [`Workspace`]; the set owns both now.
#[derive(serde::Deserialize)]
#[serde(bound(deserialize = "P: serde::Deserialize<'de>"))]
struct StoredSet<P> {
    #[serde(default = "Vec::new")]
    saved: Vec<StoredNamed<P>>,
    #[serde(default)]
    current: String,
    #[serde(default)]
    locked: bool,
    #[serde(default = "BTreeMap::new")]
    edited: BTreeMap<String, StoredWorkspace<P>>,
}

#[derive(serde::Deserialize)]
#[serde(bound(deserialize = "P: serde::Deserialize<'de>"))]
struct StoredNamed<P> {
    id: String,
    name: String,
    layout: StoredWorkspace<P>,
    chrome: WorkspaceChrome,
    #[serde(flatten)]
    keeps: WorkspaceKeeps,
}

/// A [`Workspace`] with the fields of format version 2 it no longer has.
#[derive(serde::Deserialize)]
#[serde(bound(deserialize = "P: serde::Deserialize<'de>"))]
struct StoredWorkspace<P> {
    #[serde(flatten)]
    workspace: Workspace<P>,
    #[serde(default)]
    locked: bool,
    #[serde(default = "no_layout")]
    saved: Option<Layout<P>>,
}

fn no_layout<P>() -> Option<Layout<P>> {
    None
}

impl<P> From<StoredSet<P>> for WorkspaceSet<P> {
    /// A lock on any stored workspace locks the set. A saved arrangement becomes the stored
    /// layout Reset returns to; one on a built-in is dropped, since the code supplies it.
    fn from(stored: StoredSet<P>) -> Self {
        let mut locked = stored.locked;
        let mut saved: Vec<NamedWorkspace<P>> = stored
            .saved
            .into_iter()
            .map(|named| {
                let StoredWorkspace { mut workspace, locked: lock, saved } = named.layout;
                locked |= lock;
                if let Some(layout) = saved {
                    workspace = workspace.with_layout(layout);
                }
                NamedWorkspace { id: named.id, name: named.name, layout: workspace, chrome: named.chrome, keeps: named.keeps }
            })
            .collect();
        let mut edited = BTreeMap::new();
        for (id, stored) in stored.edited {
            locked |= stored.locked;
            if let Some(layout) = stored.saved
                && let Some(named) = saved.iter_mut().find(|w| w.id == id)
            {
                named.layout = std::mem::take(&mut named.layout).with_layout(layout);
            }
            edited.insert(id, stored.workspace);
        }
        Self { builtin: Vec::new(), saved, current: stored.current, locked, edited }
    }
}
