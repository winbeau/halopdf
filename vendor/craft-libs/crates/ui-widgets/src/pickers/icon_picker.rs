//! `IconPicker`: a search field over a grid of icon tiles in named groups.
//!
//! The pattern puts a `TextField::search` over a `TileGrid`. The field drives the grid: Up and Down move into the
//! tiles, Enter picks the active tile, and focus stays in the field. A click on a tile picks it.

use crate::contract::{Bind, Pattern, Props, Remember as _};
use crate::primitives::IconSpec;
use crate::runtime::env::Label;
use craft_behavior::DisplayOrder;
use std::hash::Hash;

/// One cell: what it picks, its name (tooltip, accessible name, search) and more words it is found by.
#[derive(Clone, Debug, PartialEq, Props)]
#[non_exhaustive]
pub(in crate) struct IconPickerItem<K> {
    /// What the cell picks.
    pub(in crate) key: K,
    /// The cell's name.
    pub(in crate) label: String,
    /// Words the search also matches ("arrow", "direction").
    #[prop]
    pub(in crate) keywords: Vec<String>,
    /// The cell's icon; a cell without one shows the placeholder.
    #[prop(into)]
    pub(in crate) icon: Option<IconSpec<'static>>,
}

impl<K> IconPickerItem<K> {
    /// A cell that picks `key`, named `label`, found by no other words.
    pub(in crate) fn new(key: K, label: impl Into<String>) -> Self {
        Self { key, label: label.into(), keywords: Vec::new(), icon: None }
    }
}

/// A titled group of cells; with a search typed the groups with no match are hidden.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub(in crate) struct IconPickerGroup<K> {
    /// The group's title.
    pub(in crate) name: String,
    /// The group's cells, in display order.
    pub(in crate) items: Vec<IconPickerItem<K>>,
}

impl<K> IconPickerGroup<K> {
    /// A group titled `name` holding `items`.
    pub(in crate) fn new(name: impl Into<String>, items: Vec<IconPickerItem<K>>) -> Self {
        Self { name: name.into(), items }
    }
}

/// A searchable grid of icons in named groups. The cell of the bound key is selected; a pick writes its key to the
/// binding and is reported in `picked`. Each cell shows the icon of its item; the cell's name is its tooltip and
/// accessible name, and the search matches it and its keywords.
///
/// ```ignore
/// let groups = [IconPickerGroup::new("Drawing", vec![IconPickerItem::new(Tool::Brush, "Brush").icon(IconId::new("brush"))])];
/// let out = IconPicker::new("Tool", Bind::bound(&mut tool), &groups).show(ui);
/// ```
#[derive(Pattern, Props)]
#[pattern(probe(IconPicker<'static, u8>))]
pub struct IconPicker<'a, K: Clone + Eq + Hash + Send + Sync + 'static> {
    label: Label,
    value: Bind<'a, Option<K>>,
    groups: &'a [IconPickerGroup<K>],
    /// How the groups show: as headings over their cells, or as a filter row.
    #[prop]
    group_display: IconPickerGroups,
    /// Shown when there are no cells.
    #[prop(into)]
    empty: Option<Label>,
}

/// How an [`IconPicker`] shows its groups.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub(in crate) enum IconPickerGroups {
    /// Each group's name is a heading over its cells.
    #[default]
    Headings,
    /// A filter row: All first, then each group.
    Filter,
}
