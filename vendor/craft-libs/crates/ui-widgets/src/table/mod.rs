//! `Table` and `MetadataTable`, as `List` with columns.

pub(crate) mod metadata;
mod sort;
#[cfg(feature = "suite")]
pub(crate) mod stories;
pub(crate) mod view;
mod words;

pub use metadata::MetadataGroup; /*G44*/
pub use metadata::MetadataRow; /*G44*/
pub use metadata::MetadataTable; /*G44*/
pub use sort::sort_rows;
pub use view::Table;
