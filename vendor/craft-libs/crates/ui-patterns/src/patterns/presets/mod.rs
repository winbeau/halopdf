//! Preset patterns on collections and overlays: `PresetBrowser`, `PresetPicker`, `PresetFooter`, `NamedPresetRow` and
//! `PresetManager`.

mod words;

// The browser.
pub(crate) mod browser;

// Preset data, footer, files and panel menu.
mod event;
pub(crate) mod footer;
mod model;
mod source;
mod state;

// The picker and the named row.
pub(crate) mod picker;

pub(in crate) use browser::PresetBrowser;
pub(in crate) use event::PresetEvent;
pub(in crate) use footer::PresetFooterOptions;
pub use model::PresetKind; /*G22*/
pub use model::PresetRow; /*G22*/
pub(in crate) use model::PresetTiles; /*G22*/
pub(in crate) use picker::PickerField; /*G23*/
pub use picker::PresetPicker; /*G23*/
pub use source::PresetFns; /*G24*/
pub use source::PresetSource; /*G24*/
pub(in crate) use state::PresetState; /*G25*/
pub(in crate) use state::PresetView; /*G25*/
