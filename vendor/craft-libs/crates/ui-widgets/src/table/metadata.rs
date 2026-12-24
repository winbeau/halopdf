//! `MetadataTable`: name and value rows in groups over a [`Table`], with a search field above and an optional
//! check column for the app's column picker.

use crate::contract::{
    Outcome, Pattern, Props, Remember as _,
    Show as _, ShowCollection as _, ShowContainer as _,
};
use craft_behavior::{DisplayOrder, ItemSource};


/// A field's check changed.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub(in crate) struct Checked {
    /// The field's [`picker_key`](MetadataRow::picker_key).
    pub(in crate) key: String,
    /// Whether it is chosen now.
    pub(in crate) on: bool,
}

#[cfg(feature = "suite")]
pub(crate) mod stories;

