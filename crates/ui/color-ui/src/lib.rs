//! The colour picker dialog and the swatch palette.
//!
//! The widgets are behind the `ui` feature; the colour model and conversions are in `halopdf-theme`.
//! Without `ui`, the crate has the helpers that need no egui: [`AreaMode`], [`CmykModel`] and the web-safe colours
//! ([`web_safe`], [`not_web_safe`]).
#![warn(missing_docs)]

mod cmyk;
mod mode;
#[cfg(feature = "ui")]
pub mod ui;
mod web;

pub use cmyk::CmykModel;
pub use mode::AreaMode;
pub use web::{not_web_safe, web_safe};

#[cfg(all(test, feature = "screen-testing"))]
extern crate self as halopdf_color_ui;
#[cfg(all(test, feature = "screen-testing"))]
#[path = "../tests/it/main.rs"]
pub(crate) mod integration;

#[cfg(test)]
fn main() {
    halopdf_ui::registry!();
    halopdf_ui::testing::run(module_path!(), env!("CARGO_PKG_NAME"), &halopdf_ui::testing::Registry::of(&[register]));
}
