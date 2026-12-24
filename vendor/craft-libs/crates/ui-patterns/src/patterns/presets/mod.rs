//! Preset patterns on collections and overlays: `PresetBrowser`, `PresetPicker`, `PresetFooter`, `NamedPresetRow` and
//! `PresetManager`.

mod words;

// The browser.
pub(crate) mod browser;

// Preset data, footer, files and panel menu.
mod event;
mod files;
pub(crate) mod footer;
mod model;
mod source;
mod state;

// The picker and the named row.
pub(crate) mod manager;
pub(crate) mod named;
pub(crate) mod picker;

pub use browser::PresetBrowser;
pub use event::PresetEvent;
pub use footer::PresetFooterOptions;
pub use model::{PresetKind, PresetLibrary, PresetRow, PresetTiles};
pub use picker::{PickerField, PresetPicker};
pub use source::{PresetFns, PresetSource};
pub use state::{PresetState, PresetView};
