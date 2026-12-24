//! `Table` and `MetadataTable`, as `List` with columns.

pub(crate) mod metadata;
mod sort;
#[cfg(feature = "suite")]
pub(crate) mod stories;
pub(crate) mod view;
mod words;

pub(in crate) use metadata::Checked; /*G38*/
pub(in crate) use metadata::FieldKey; /*G38*/
pub use metadata::MetadataGroup; /*G38*/
pub use metadata::MetadataRow; /*G38*/
pub use metadata::MetadataTable; /*G38*/
pub(in crate) use metadata::MetadataTableOutput; /*G38*/
pub use sort::sort_rows;
pub use view::Table; /*G39*/
pub(in crate) use view::TableStyle; /*G39*/
