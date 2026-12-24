//! Shortcuts and checked states from the app's craft-keymap [`Keymap`], and the per-frame
//! enabled and checked update.

use craft_keymap::CommandRef;
use craft_ui::contract::Tracked;

use crate::model::{Builtin, Item, ItemKind, MenuBar};

/// An item's state for the frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub(in crate) struct ItemState {
    /// Whether the item can be chosen.
    pub(in crate) enabled: bool,
    /// Checked or selected; `None` leaves the item's [`ItemKind`] as it is.
    pub(in crate) checked: Option<bool>,
}

impl ItemState {
    /// Set whether the item can be chosen.
    pub fn enabled(mut self, enabled: bool) -> ItemState {
        self.enabled = enabled;
        self
    }

    /// Set the checked state.
    pub(in crate) fn checked(mut self, checked: Option<bool>) -> ItemState {
        self.checked = checked;
        self
    }
}

impl Default for ItemState {
    /// Enabled, the kind left as it is.
    fn default() -> ItemState {
        ItemState { enabled: true, checked: None }
    }
}

/// Set every item's enabled and checked state from `state`, called once per item of the app's
/// commands. `checked: Some(..)` makes a plain item a check item and sets a radio item's
/// selection. The built-in items and the open documents are left alone. The bar is written, and
/// its revision moves, only when an item changes.
pub(in crate) fn apply_state(bar: &mut Tracked<MenuBar>, mut state: impl FnMut(&CommandRef) -> ItemState) {
    let skipped = |it: &Item| Builtin::of(&it.command).is_some() || bar.is_document(&it.command);
    // One entry per item, depth first, as `for_each_item_mut` walks them.
    let wanted: Vec<Option<(bool, ItemKind)>> = bar
        .items()
        .into_iter()
        .map(|it| {
            if skipped(it) {
                return None;
            }
            let s = state(&it.command);
            let kind = match (s.checked, it.kind) {
                (None, kind) => kind,
                (Some(on), ItemKind::Radio(_)) => ItemKind::Radio(on),
                (Some(on), ItemKind::Plain | ItemKind::Check(_)) => ItemKind::Check(on),
            };
            Some((s.enabled, kind))
        })
        .collect();
    let differs = bar.items().into_iter().zip(&wanted).any(|(it, want)| want.is_some_and(|(enabled, kind)| enabled != it.enabled || kind != it.kind));
    if !differs {
        return;
    }
    bar.edit(|bar| {
        let mut wanted = wanted.into_iter();
        bar.for_each_item_mut(|it| {
            if let Some((enabled, kind)) = wanted.next().flatten() {
                it.enabled = enabled;
                it.kind = kind;
            }
        });
    });
}
