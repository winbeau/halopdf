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
mod panel_menu;
mod source;
mod state;

// The picker and the named row.
pub(crate) mod manager;
pub(crate) mod named;
pub(crate) mod picker;

pub(in crate) use browser::BrowserTools; /*G46*/
pub use browser::PresetBrowser; /*G46*/
pub(in crate) use browser::PresetItemCommands; /*G46*/
pub(in crate) use browser::PresetReorder; /*G46*/
pub use event::PresetEvent; /*G47*/
pub(in crate) use event::PresetOutput; /*G47*/
pub(in crate) use files::PresetExport; /*G48*/
pub(in crate) use files::PresetFileEvent; /*G48*/
pub(in crate) use files::PresetFileFailure; /*G48*/
pub(in crate) use files::PresetFileRequest; /*G48*/
pub(in crate) use files::PresetFiles; /*G48*/
pub(in crate) use footer::PresetFooter; /*G49*/
pub(in crate) use footer::PresetFooterEvent; /*G49*/
pub use footer::PresetFooterOptions; /*G49*/
pub(in crate) use footer::PresetFooterOutput; /*G49*/
pub(in crate) use manager::HostedPresetManager; /*G50*/
pub(in crate) use manager::PresetManager; /*G50*/
pub(in crate) use manager::PresetManagerOutput; /*G50*/
pub(in crate) use manager::PresetManagerTaken; /*G50*/
pub(in crate) use model::CellShape; /*G51*/
pub(in crate) use model::GroupPath; /*G51*/
pub(in crate) use model::PresetChange; /*G51*/
pub(in crate) use model::PresetError; /*G51*/
pub(in crate) use model::PresetGroup; /*G51*/
pub(in crate) use model::PresetId; /*G51*/
pub(in crate) use model::PresetItem; /*G51*/
pub(in crate) use model::PresetKey; /*G51*/
pub(in crate) use model::PresetKind; /*G51*/
pub(in crate) use model::PresetLibrary; /*G51*/
pub(in crate) use model::PresetNames; /*G51*/
pub use model::PresetRow; /*G51*/
pub(in crate) use model::PresetTiles; /*G51*/
pub(in crate) use model::Preview; /*G51*/
pub(in crate) use model::PreviewPaint; /*G51*/
pub(in crate) use model::ThumbInfo; /*G51*/
pub(in crate) use model::children_end; /*G51*/
pub(in crate) use model::has_captions; /*G51*/
pub(in crate) use model::nest_allowed; /*G51*/
pub(in crate) use named::NameCheck; /*G52*/
pub(in crate) use named::NamedPresetCommands; /*G52*/
pub(in crate) use named::NamedPresetEvent; /*G52*/
pub(in crate) use named::NamedPresetOutput; /*G52*/
pub(in crate) use named::NamedPresetRow; /*G52*/
pub(in crate) use named::NamedPresetStyle; /*G52*/
pub(in crate) use panel_menu::PresetCommands; /*G53*/
pub(in crate) use panel_menu::PresetMenuAction; /*G53*/
pub(in crate) use panel_menu::PresetPanelMenu; /*G53*/
pub use picker::PickerField; /*G54*/
pub(in crate) use picker::PickerHead; /*G54*/
pub use picker::PresetPicker; /*G54*/
pub(in crate) use picker::PresetPickerOutput; /*G54*/
pub(in crate) use picker::PresetPickerStyle; /*G54*/
pub(in crate) use source::AcceptsFn; /*G55*/
pub use source::PresetFns; /*G55*/
pub use source::PresetSource; /*G55*/
pub(in crate) use source::ThumbFn; /*G55*/
pub(in crate) use state::DefaultOpen; /*G56*/
pub use state::PresetState; /*G56*/
pub use state::PresetView; /*G56*/
pub(in crate) use state::default_is_open; /*G56*/
pub(in crate) use words::PresetWords;
