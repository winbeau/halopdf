//! `Table` and `MetadataTable`, as `List` with columns.

pub(crate) mod metadata;
mod sort;
#[cfg(feature = "suite")]
pub(crate) mod stories;
pub(crate) mod view;
mod words;

pub(in crate) use metadata::Checked; /*G38*/
 /*G38*/
 /*G38*/
 /*G38*/
 /*G38*/
 /*G38*/
pub use sort::sort_rows;
pub use view::Table; /*G39*/
 /*G39*/
