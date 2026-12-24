//! `EventLog`, the warnings and errors of commands and background work as an item source, and `EventList`: the log's
//! rows, newest first, each a `ListRow` with a level icon, the message and its age.

use super::{ListRow, RowEvent};
use crate::contract::{
    Bind, BindMut, Collection, CollectionProps, CollectionResponse, Common, Component, ContainerProps, Cx, Props as _, Role, RowState,
};
use crate::runtime::env::WordSet as _;
use crate::style::{ComponentStyle, StyleCx};
use craft_behavior::{ItemSource, Metrics, Selection, SpanLayout};

/// The style of the event list: it has no look of its own beyond its container's surface.
#[derive(Clone, Debug, Default, PartialEq, ComponentStyle)]
#[non_exhaustive]
pub struct EventListStyle {
    #[style(metrics)]
    metrics: Metrics,
}

/// The list of events: one selected event; an empty log says so.
#[derive(crate::contract::Component, crate::contract::Props)]
#[component(collection)]
pub struct EventList<'a> {
    #[common]
    common: Common,
    #[container]
    props: ContainerProps,
    items: CollectionProps,
    /// The selection the caller owns.
    #[prop]
    selection: Option<Bind<'a, Selection<u64>>>,
}

impl Component for EventList<'_> {
    const ROLE: Role = Role::LIST;
    const PARTS: bool = false;
    type Style = EventListStyle;
    type Output = CollectionResponse<u64, RowEvent>;

    fn style(_: &StyleCx<'_>, _: EventListStyleKey) -> EventListStyle {
        EventListStyle::default()
    }

    fn finish(self, mut cx: Cx<'_, Self>) -> Self::Output {
        cx.collection_response()
    }
}

impl Collection for EventList<'_> {
    type Key = u64;
    type ItemLayout = SpanLayout;
    type Selection = Selection<u64>;
    type Item<'r> = ListRow<'r>;
    type ItemEvent = RowEvent;

    fn items(&self) -> &CollectionProps {
        &self.items
    }

    fn selection(&mut self) -> Option<BindMut<'_, Selection<u64>>> {
        self.selection.as_mut().map(Bind::reborrow)
    }

    fn item_layout(&self, source: &dyn ItemSource<u64>, width: f32, cx: &StyleCx<'_>) -> SpanLayout {
        SpanLayout::sized(source, width, self.items.row_height.of(cx))
    }

    fn dress<'r>(&self, row: Self::Item<'r>, _: &RowState) -> Self::Item<'r> {
        row.rows(self.items.row_height)
    }
}
