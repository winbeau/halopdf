//! The one egui adapter: the only importer of egui's behavioural APIs.

pub(in crate) mod access;
pub mod alloc;
pub(crate) mod alt_code;
pub(in crate) mod areas;
pub(in crate) mod child;
pub(in crate) mod clipboard;
pub(crate) mod control_click;
pub(in crate) mod editor;
pub(in crate) mod files;
#[cfg(feature = "testing")]
pub(crate) mod fixture;
pub(in crate) mod focus;
pub(in crate) mod fonts;
pub(in crate) mod ime;
pub mod input;
pub mod memory;
pub(in crate) mod output;
pub(crate) mod painted;
pub(in crate) mod panels;
pub mod pass;
pub(in crate) mod plugin;
pub(in crate) mod repaint;
pub(in crate) mod response;
pub(in crate) mod scale;
pub(in crate) mod sizing;
pub(in crate) mod stack;
pub(in crate) mod style;
#[cfg(feature = "testing")]
pub(crate) mod surface;
pub(in crate) mod text_edit;
pub(in crate) mod text_layout;
pub mod textures;
pub mod viewports;
pub(in crate) mod widgets;

pub(in crate) mod injected;
pub(in crate) mod input_filter;
pub(in crate) mod line_breaks;
pub(in crate) mod screenshot;
