//! `PresetManager`: a dialog body for managing the presets of several kinds: a kind select over the presets of that
//! kind, with rename and delete, and the host's own action buttons.

use super::source::PresetSource;
use crate::contract::{Bind, Entry, MemoProps, Pattern, Props};
use crate::runtime::env::Label;
use craft_behavior::Value;
use std::hash::Hash;

/// The preset manager: a select of preset `kinds` over the list of the picked kind's `rows`, with Rename and Delete
/// on each row and buttons for the host's own `actions` (Load, Save, Reset).
///
/// Each kind keeps its own view state in the dialog's memory. The host replaces `rows` when `taken.kind` changes.
#[must_use = "show the manager with `show`"]
#[derive(Pattern, Props)]
#[pattern(probe(PresetManager<'static, u32, u32>))]
pub struct PresetManager<'a, G: Value, K: Clone + Eq + Hash + Send + Sync + MemoProps + 'static> {
    title: Label,
    kinds: &'a [Entry<G>],
    kind: Bind<'a, G>,
    source: &'a PresetSource<'a, K>,
    /// The host's buttons: a label and a tooltip each.
    #[prop]
    actions: Vec<(Label, Option<Label>)>,
    /// What the list shows when `rows` is empty.
    #[prop(into)]
    empty: Option<Label>,
    /// Binds the open state to `open`.
    #[prop(name = "opened")]
    open: Option<Bind<'a, bool>>,
}
