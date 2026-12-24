//! `UndoList`: the actions that can be undone, newest first, as a listbox for a popup the app opens from its own
//! drop-down arrow. Marking a row marks it and every newer one; picking a row undoes through it.

use super::view_words::UndoWords;
use craft_behavior::{DisplayOrder, RowAt, SelectionChange, SelectionModel};
use craft_i18n::Format;

/// The marked actions of an undo list: the row at `marked` and every newer one (a smaller position).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate) struct UndoMark {
    marked: Option<usize>,
}

impl UndoMark {
    /// A mark on the row at `position`, 0 being the newest action.
    pub const fn at(position: usize) -> Self {
        UndoMark { marked: Some(position) }
    }

    /// How many actions the mark covers: the marked row and every newer one.
    pub(in crate) const fn actions(&self) -> usize {
        match self.marked {
            Some(position) => position + 1,
            None => 0,
        }
    }
}

impl SelectionModel<usize> for UndoMark {
    fn contains(&self, row: RowAt<'_, usize>) -> bool {
        self.marked.is_some_and(|marked| *row.key <= marked)
    }

    fn lead(&self) -> Option<&usize> {
        self.marked.as_ref()
    }

    fn anchor(&self) -> Option<&usize> {
        self.marked.as_ref()
    }

    fn apply(&mut self, change: SelectionChange<usize>) {
        self.marked = match change {
            SelectionChange::Set(keys) => keys.last().copied(),
            SelectionChange::Toggle(key) => Some(key),
            SelectionChange::Clear => None,
            SelectionChange::Cells(range) => Some(range.last),
            _ => self.marked,
        };
    }
}

/// The footer text of an undo list: "Undo 3 Actions" while rows are marked, `None` while none is (the footer is the
/// Cancel row then).
pub(in crate) fn footer_text(words: &UndoWords, format: &Format, mark: &UndoMark) -> Option<String> {
    let actions = mark.actions() as u64;
    (actions > 0).then(|| words.actions.text(actions, &format.integer(actions)))
}

