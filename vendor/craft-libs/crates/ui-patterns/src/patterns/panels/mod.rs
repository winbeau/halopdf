//! Panel and overlay patterns: `Inspector` and `CommandPalette` (a centred box, or in place under a search box through
//! `PaletteFace::InPlace`).

mod words;

// Inspector.
pub(crate) mod inspector;

pub use inspector::Inspector;

// CommandPalette.
pub(crate) mod palette;

pub use palette::{CommandPalette, PaletteFace};
