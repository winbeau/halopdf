//! Panel and overlay patterns: `Panel`, `Inspector`, `HistoryPanel`, `ModifierKeysPanel`, `CommandPalette` (a centred
//! box, or in place under a search box through `PaletteFace::InPlace`) and `Tour`.

mod words;

// Inspector.
pub(crate) mod inspector;

pub use inspector::Inspector;

// History and modifier keys.

// CommandPalette and Tour.
pub(crate) mod palette;

pub use palette::CommandPalette;
