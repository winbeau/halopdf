//! `TreePicker`: a field that shows the picked item's path and opens a tree of folders and items.
//!
//! The closed field is a `SelectFace`. The popup is the dropdown preset holding a search field over one tree option
//! list: folders open and close with Left, Right, Enter and a click, and an item is picked with Enter or a click.
//! Typing lists the items whose path holds every typed word instead of the tree.

#[cfg(feature = "suite")]
pub(crate) mod stories;


