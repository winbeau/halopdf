//! `Table` and `MetadataTable`, as `List` with columns.

mod sort;
#[cfg(feature = "suite")]
pub(crate) mod stories;
pub(crate) mod view;
mod words;

pub use sort::sort_rows;
pub use view::Table;
