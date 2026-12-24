//! Undo adapters over `EditHistory`, panel events and `DialogValue`.
//!
//! The adapter turns the events of a value component into undo steps of an app that keeps its own history, behind one
//! sink trait. Dialogs, tool sessions and the keymap editor use `craft_behavior::EditHistory` instead.

#[doc(hidden)]
pub mod outer;


