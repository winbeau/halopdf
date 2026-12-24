//! `SectionStack`: sections in a column that the user reorders by dragging a header or with the stacking keys. It
//! reuses the drag session, the drop mark and the list move event; the app applies and undoes the moves as it does a
//! list's `Reorder`.


#[cfg(feature = "suite")]
pub(crate) mod stories;

