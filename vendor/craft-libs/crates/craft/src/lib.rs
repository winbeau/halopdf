//! The craft libraries in one dependency. Turn on one feature per crate and `ui` for their
//! egui side; import through `craft::<crate>`.
#![warn(missing_docs)]

pub mod egui_fork;

#[cfg(feature = "atomic")]
pub use craft_atomic as atomic;
pub use craft_behavior as behavior;
#[cfg(feature = "browse")]
pub use craft_browse as browse;
#[cfg(feature = "color-ui")]
pub use craft_color_ui as color_ui;
#[cfg(feature = "dialogs")]
pub use craft_dialogs as dialogs;
#[cfg(feature = "docpath")]
pub use craft_docpath as docpath;
#[cfg(feature = "draw")]
pub use craft_draw as draw;
#[cfg(feature = "font-catalog")]
pub use craft_font_catalog as font_catalog;
#[cfg(feature = "font-manager")]
pub use craft_font_manager as font_manager;
pub use craft_host as host;
pub use craft_i18n as i18n;
#[cfg(feature = "imaging")]
pub use craft_imaging as imaging;
#[cfg(feature = "keymap")]
pub use craft_keymap as keymap;
#[cfg(feature = "menu")]
pub use craft_menu as menu;
#[cfg(feature = "pages")]
pub use craft_pages as pages;
#[cfg(feature = "platform")]
pub use craft_platform as platform;
#[cfg(feature = "print")]
pub use craft_print as print;
#[cfg(feature = "quit")]
pub use craft_quit as quit;
#[cfg(feature = "review")]
pub use craft_review as review;
#[cfg(feature = "settings")]
pub use craft_settings as settings;
#[cfg(feature = "svg")]
pub use craft_svg as svg;
#[cfg(feature = "text")]
pub use craft_text as text;
pub use craft_theme as theme;
#[cfg(feature = "tracked")]
pub use craft_tracked as tracked;
#[cfg(feature = "ui")]
pub use craft_ui as ui;
#[cfg(feature = "web-api")]
pub use craft_web_api as web_api;
#[cfg(feature = "web-host")]
pub use craft_web_host as web_host;
#[cfg(feature = "window")]
pub use craft_window as window;
#[cfg(feature = "ui")]
pub use egui;

/// The types an app imports first: the host handle, a dialog stack, the dialog outcome and the theme
/// tokens.
pub mod prelude {
    pub use craft_host::{AppInfo, Host, Section};
    pub use craft_theme::Tokens;
    #[cfg(feature = "ui")]
    pub use craft_ui::{contract::Outcome, dialog::DialogStack};
}

#[cfg(test)]
extern crate self as craft;

#[cfg(test)]
#[path = "../tests/main.rs"]
mod integration;
