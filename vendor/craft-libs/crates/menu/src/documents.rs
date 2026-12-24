//! The Window menu's open documents as catalogued rows: numbered command ids
//! (`window.document.N`, N the document's tab position) and every row listed with the rest of the
//! menu, so automation and the command palette see them (gap 29).
//!
//! The layouts add the rows last in Window ([`crate::MenuBar::documents`]) as check items, the one
//! in front checked, as Photoshop and PhotoCraft mark it; an ordinary [`crate::MenuBar::items`]
//! walk doesn't see them because they exist only in the laid-out bar.

use craft_keymap::CommandRef;

use crate::model::Document;

/// The prefix of a numbered document row's command id; the id ends in the document's index.
pub(in crate) const DOCUMENT_COMMAND_PREFIX: &str = "window.document.";

impl Document {
    /// The document at tab position `index`, running `window.document.{index}`.
    pub(in crate) fn numbered(index: usize, label: impl Into<String>) -> Document {
        Document::new(CommandRef::new(format!("{DOCUMENT_COMMAND_PREFIX}{index}")), label)
    }

}

