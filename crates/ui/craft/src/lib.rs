//! The craft libraries in one dependency. Turn on one feature per crate and `ui` for their
//! egui side; import through `craft::<crate>`.
#![warn(missing_docs)]

pub mod egui_fork;

#[cfg(feature = "ui")]
pub use egui;
#[cfg(feature = "atomic")]
pub use halopdf_atomic as atomic;
pub use halopdf_behavior as behavior;
#[cfg(feature = "browse")]
pub use halopdf_browse as browse;
#[cfg(feature = "color-ui")]
pub use halopdf_color_ui as color_ui;
#[cfg(feature = "platform")]
pub use halopdf_desktop as platform;
#[cfg(feature = "dialogs")]
pub use halopdf_dialogs as dialogs;
#[cfg(feature = "docpath")]
pub use halopdf_docpath as docpath;
#[cfg(feature = "draw")]
pub use halopdf_draw as draw;
#[cfg(feature = "font-catalog")]
pub use halopdf_font_catalog as font_catalog;
#[cfg(feature = "font-manager")]
pub use halopdf_font_manager as font_manager;
pub use halopdf_host as host;
pub use halopdf_i18n as i18n;
#[cfg(feature = "imaging")]
pub use halopdf_imaging as imaging;
#[cfg(feature = "keymap")]
pub use halopdf_keymap as keymap;
#[cfg(feature = "menu")]
pub use halopdf_menu as menu;
#[cfg(feature = "pages")]
pub use halopdf_pages as pages;
#[cfg(feature = "quit")]
pub use halopdf_quit as quit;
#[cfg(feature = "review")]
pub use halopdf_review as review;
#[cfg(feature = "settings")]
pub use halopdf_settings as settings;
#[cfg(feature = "svg")]
pub use halopdf_svg as svg;
#[cfg(feature = "print")]
pub use halopdf_system_print as print;
#[cfg(feature = "text")]
pub use halopdf_text as text;
pub use halopdf_theme as theme;
#[cfg(feature = "tracked")]
pub use halopdf_tracked as tracked;
#[cfg(feature = "ui")]
pub use halopdf_ui as ui;
#[cfg(feature = "web-api")]
pub use halopdf_web_api as web_api;
#[cfg(feature = "web-host")]
pub use halopdf_web_host as web_host;
#[cfg(feature = "window")]
pub use halopdf_window as window;

/// The types an app imports first: the host handle, a dialog stack, the dialog outcome and the theme
/// tokens.
pub mod prelude {
    pub use halopdf_host::{AppInfo, Host, Section};
    pub use halopdf_theme::Tokens;
    #[cfg(feature = "ui")]
    pub use halopdf_ui::{contract::Outcome, dialog::DialogStack};
}

#[cfg(test)]
extern crate self as craft;

#[cfg(test)]
#[path = "../tests/main.rs"]
mod integration;
