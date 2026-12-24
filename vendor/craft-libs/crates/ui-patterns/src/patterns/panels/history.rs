//! `HistoryPanel`: the undo history as a list of states and named snapshots, with a footer of snapshot buttons.

use crate::contract::{Pattern, Props as _};
use crate::primitives::textures::{ThumbSource, Thumbnails};
use crate::runtime::env::Label;
use craft_behavior::IconId;

/// What a history row stands for: a named snapshot or a state of the undo stack, by number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum HistoryKey {
    /// The snapshot with this number.
    Snapshot(u64),
    /// The state with this number.
    State(u64),
}

/// One row of the history list.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct HistoryRow {
    /// What the row stands for.
    pub key: HistoryKey,
    /// The row's name.
    pub label: Label,
    /// The icon before the name.
    pub icon: Option<IconId>,
    /// The state is one that was undone and can be redone.
    pub redo: bool,
}

/// Which buttons the history footer shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct HistoryFooter {
    /// The Delete button.
    pub delete: bool,
    /// The New Snapshot button.
    pub new_snapshot: bool,
    /// The New Document button.
    pub new_document: bool,
}

/// Whether a row may be deleted.
type DeletePredicate<'a> = Box<dyn Fn(&HistoryKey) -> bool + 'a>;

/// The footer buttons, in the order they stand.
#[derive(Clone, Copy)]
enum Slot {
    Delete,
    NewSnapshot,
    NewDocument,
}

/// The history panel: `rows` with the `current` one marked, thumbnails of the snapshots and a footer of buttons.
#[must_use = "show the panel with `show`"]
#[derive(Pattern)]
pub struct HistoryPanel<'a> {
    rows: &'a [HistoryRow],
    current: Option<HistoryKey>,
    source: Option<HistoryKey>,
    has_source: bool,
    thumbs: Option<(&'a Thumbnails<u64>, &'a dyn ThumbSource<u64>)>,
    can_delete: Option<DeletePredicate<'a>>,
    footer: HistoryFooter,
    reveal: Option<HistoryKey>,
    rename: Option<u64>,
    enabled: bool,
}
