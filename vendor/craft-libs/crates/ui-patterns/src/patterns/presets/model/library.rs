//! The preset library: groups, nested folders and presets with unique names, and the browser rows made from them (`PresetKey`, `GroupPath`, `PresetLibrary`, `PresetChange`, `PresetError`).

use serde::{Deserialize, Serialize};

/// One preset of a [`PresetLibrary`], unique by id; ids are never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, crate::contract::MemoProps)]
#[serde(transparent)]
pub struct PresetId(u64);

/// A preset: its id, its name (unique across the library, ignoring case) and the app's value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PresetItem<T> {
    /// The library-wide id; stays the same when the preset is renamed or moved.
    pub id: PresetId,
    /// The preset's name, unique across the library ignoring case.
    pub name: String,
    /// The app's value.
    pub value: T,
}

/// A group or folder: its name (unique among its siblings, ignoring case), its presets and its
/// folders, each in display order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(bound(serialize = "T: Serialize", deserialize = "T: Deserialize<'de>"))]
#[non_exhaustive]
pub struct PresetGroup<T> {
    /// The group's name, unique among its siblings ignoring case.
    pub name: String,
    /// The presets directly in the group, in display order.
    pub items: Vec<PresetItem<T>>,
    /// The folders directly in the group, in display order.
    pub groups: Vec<PresetGroup<T>>,
}

/// Why a library change was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PresetError {
    /// The name is empty or all blank.
    EmptyName,
    /// Another preset (or a sibling group) has the name, ignoring case.
    NameTaken,
    /// The group path names no group.
    NoGroup,
    /// No preset has the id.
    NoPreset,
    /// The group would sit deeper than the library's nesting.
    TooDeep,
    /// A rename to the name the preset or group already has (the same letters): nothing changes,
    /// so the app saves nothing. [`PresetLibrary::apply`] returns no change for it.
    Unchanged,
}

impl std::fmt::Display for PresetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            PresetError::EmptyName => "the name is empty",
            PresetError::NameTaken => "the name is taken",
            PresetError::NoGroup => "no group has that path",
            PresetError::NoPreset => "no preset has that id",
            PresetError::TooDeep => "the group would be nested too deep",
            PresetError::Unchanged => "the name is the current name",
        })
    }
}

impl std::error::Error for PresetError {}

/// A library of presets the app owns and keeps in a settings section (it is serde): ungrouped
/// presets and groups at the root, folders inside groups up to [`nesting`](Self::nesting) levels
/// deep, presets with names unique across the library ignoring case (as `Profiles` and New
/// Document). An optional helper: the browser's contract is [`PresetRow`] and [`PresetEvent`](crate::patterns::presets::PresetEvent),
/// and an app with its own engine library uses only [`PresetKey`]. `rows` makes the browser's rows and `apply`
/// carries out the browser's events.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(bound(serialize = "T: Serialize", deserialize = "T: Deserialize<'de>"))]
pub struct PresetLibrary<T> {
    /// The root: its `name` is empty, its items are the ungrouped presets.
    pub(super) root: PresetGroup<T>,
    /// How deep folders go below a top group: 0 for flat groups (PhotoCraft's Gradients,
    /// Patterns, Styles, Shapes, Swatches), 32 for PhotoCraft's Brushes.
    pub(super) nesting: usize,
    /// The number of the next id; never goes down.
    pub(super) next_id: u64,
}

impl<T> Default for PresetLibrary<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> PresetLibrary<T> {
    /// An empty library with flat groups (nesting 0).
    pub fn new() -> Self {
        Self { root: PresetGroup { name: String::new(), items: Vec::new(), groups: Vec::new() }, nesting: 0, next_id: 1 }
    }
}
