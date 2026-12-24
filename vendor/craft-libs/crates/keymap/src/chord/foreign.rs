//! Key text as other applications write it in their shortcut files and menus.
//!
//! Windows sets name the command modifier `Ctrl`; Mac sets name it `Cmd` and use `Ctrl` for the
//! Control key. [`read_foreign`] reads either into a [`Trigger`], tolerating separators
//! (`+`, `-`, space), spelled-out key names (`Page Down`, `Up Arrow`) and numeric keypad keys.

use serde::{Deserialize, Serialize};

use super::MAX_CHORD_TEXT;

/// Something [`read_foreign`] changed while reading that an import report may mention.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum ReadNote {
    /// A numeric keypad key was read as the main key of the same name.
    Numpad,
}

/// Why foreign key text could not be read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum ForeignError {
    /// The text is empty.
    Empty,
    /// Longer than [`MAX_CHORD_TEXT`].
    TooLong,
    /// A key name with no counterpart here, as written.
    UnknownKey(String),
    /// A modifier with no counterpart here, such as the Windows key.
    UnsupportedModifier(String),
}

impl std::fmt::Display for ForeignError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ForeignError::Empty => f.write_str("empty shortcut"),
            ForeignError::TooLong => write!(f, "shortcut longer than {MAX_CHORD_TEXT} bytes"),
            ForeignError::UnknownKey(k) => write!(f, "unknown key `{k}`"),
            ForeignError::UnsupportedModifier(m) => write!(f, "unsupported modifier `{m}`"),
        }
    }
}

impl std::error::Error for ForeignError {}
