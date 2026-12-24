//! `UndoList`: the actions that can be undone, newest first, as a listbox for a popup the app opens from its own
//! drop-down arrow. Marking a row marks it and every newer one; picking a row undoes through it.

use super::{ListRow, RowEvent};
use crate::contract::{
    Bind, BindMut, Collection, CollectionProps, CollectionResponse, Common, Component, ContainerProps, Cx, Props as _, Role, RowState,
};
use crate::style::{ComponentStyle, StyleCx};
use craft_behavior::{DisplayOrder, ItemSource, Metrics, RowAt, SelectionChange, SelectionModel, SpanLayout};

/// The marked actions of an undo list: the row at `marked` and every newer one (a smaller position).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UndoMark {
    marked: Option<usize>,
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

/// The style of the undo list: it has no look of its own.
#[derive(Clone, Debug, Default, PartialEq, ComponentStyle)]
#[non_exhaustive]
pub struct UndoListStyle {
    #[style(metrics)]
    metrics: Metrics,
}

/// The undo list: one Tab stop, arrows mark rows through the row, Enter or a click picks it.
#[derive(crate::contract::Component, crate::contract::Props)]
#[component(collection)]
pub struct UndoList<'a> {
    #[common]
    common: Common,
    #[container]
    props: ContainerProps,
    #[collection]
    items: CollectionProps,
    /// The mark the caller owns.
    #[prop]
    selection: Option<Bind<'a, UndoMark>>,
}

impl Component for UndoList<'_> {
    const ROLE: Role = Role::LIST_BOX;
    const PARTS: bool = false;
    type Style = UndoListStyle;
    type Output = CollectionResponse<usize, RowEvent>;

    fn style(_: &StyleCx<'_>, _: UndoListStyleKey) -> UndoListStyle {
        UndoListStyle::default()
    }

    fn finish(self, mut cx: Cx<'_, Self>) -> Self::Output {
        cx.collection_response()
    }
}

impl Collection for UndoList<'_> {
    type Key = usize;
    type ItemLayout = SpanLayout;
    type Selection = UndoMark;
    type Item<'r> = ListRow<'r>;
    type ItemEvent = RowEvent;

    fn items(&self) -> &CollectionProps {
        &self.items
    }

    fn selection(&mut self) -> Option<BindMut<'_, UndoMark>> {
        self.selection.as_mut().map(Bind::reborrow)
    }

    fn item_layout(&self, source: &dyn ItemSource<usize>, width: f32, cx: &StyleCx<'_>) -> SpanLayout {
        SpanLayout::new(source, width, self.items.row_height.of(cx))
    }

    fn dress<'r>(&self, row: Self::Item<'r>, _: &RowState) -> Self::Item<'r> {
        row.rows(self.items.row_height)
    }
}
