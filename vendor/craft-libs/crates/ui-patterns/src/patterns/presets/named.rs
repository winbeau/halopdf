//! `NamedPresetRow`: a preset picker with a name prompt and the commands New, Rename, Delete and the file entries, as
//! buttons or one menu.
//!
//! The host keeps the library and performs every event the row reports. New and Rename open the prompt: Enter or OK
//! commits the name, Escape or Cancel closes it, and a name the host refuses shows its message under the field and
//! keeps the prompt open.

#[cfg(feature = "suite")]
pub(crate) mod stories;

use crate::contract::Props as _;
use crate::runtime::commands::CommandSet as _;
use std::hash::Hash;

/// The commands of a row, run on the row that holds the focus: its menu rows, its buttons and the chords the keymap
/// binds (F2 renames). The row reports each as the event of the same name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, craft_ui_macros::CommandSet)]
#[command(prefix = "namedPreset", scope = "namedPreset")]
#[non_exhaustive]
pub(in crate) enum NamedPresetCommands {
    /// Ask for a name and make a preset of the current settings.
    #[command(label = "New…")]
    New,
    /// Ask for a new name of the current preset.
    #[command(label = "Rename…", default = "F2")]
    Rename,
    /// Delete the current preset.
    #[command(label = "Delete")]
    Delete,
}

