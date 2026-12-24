//! `HistoryPanel`: the undo history as a list of states and named snapshots, with a footer of snapshot buttons.

/// The footer buttons, in the order they stand.
#[derive(Clone, Copy)]
#[allow(dead_code, unused_imports)]/*K*/ #[allow(dead_code, unused_imports)]/*K*/ enum Slot {
    Delete,
    NewSnapshot,
    NewDocument,
}
