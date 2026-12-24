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

 /*G46*/
 /*G46*/
 /*G46*/
 /*G46*/
 /*G47*/
 /*G47*/
 /*G48*/
 /*G48*/
 /*G48*/
 /*G48*/
 /*G48*/
 /*G49*/
 /*G49*/
 /*G49*/
 /*G49*/
 /*G50*/
pub(in crate) use manager::PresetManager; /*G50*/
 /*G50*/
 /*G50*/
 /*G51*/
 /*G51*/
 /*G51*/
 /*G51*/
 /*G51*/
 /*G51*/
 /*G51*/
 /*G51*/
pub(in crate) use model::PresetKind; /*G51*/
 /*G51*/
 /*G51*/
pub(in crate) use model::PresetRow; /*G51*/
 /*G51*/
pub(in crate) use model::Preview; /*G51*/
 /*G51*/
 /*G51*/
 /*G51*/
 /*G51*/
 /*G51*/
 /*G52*/
 /*G52*/
 /*G52*/
 /*G52*/
 /*G52*/
 /*G52*/
 /*G53*/
 /*G53*/
 /*G53*/
 /*G54*/
 /*G54*/
pub(in crate) use picker::PresetPicker; /*G54*/
 /*G54*/
 /*G54*/
 /*G55*/
pub(in crate) use source::PresetFns; /*G55*/
pub(in crate) use source::PresetSource; /*G55*/
 /*G55*/
 /*G56*/
 /*G56*/
 /*G56*/
 /*G56*/
