//! Preset patterns on collections and overlays: `PresetBrowser`, `PresetPicker`, `PresetFooter`, `NamedPresetRow` and
//! `PresetManager`.

mod words;

// The browser.
pub(crate) mod browser;

// Preset data, footer, files and panel menu.
mod event;
pub(crate) mod footer;
mod model;
mod panel_menu;
mod source;
mod state;

// The picker and the named row.
pub(crate) mod picker;

pub use model::{PresetKind, PresetRow};
pub use picker::PresetPicker;
pub use source::{PresetFns, PresetSource};
