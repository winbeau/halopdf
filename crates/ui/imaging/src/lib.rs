//! The moving pixels of a picture that is dragged or resized: `ui::transform_preview`, behind the `ui` feature.
#![warn(missing_docs)]

#[cfg(feature = "ui")]
pub mod ui;

/// The registered stories and suite cases of the widgets, for `tests/it`.
#[cfg(feature = "screen-testing")]
pub mod testing {

    #[cfg(feature = "suite")]
    halopdf_ui::registry!();
}

#[cfg(all(test, feature = "screen-testing"))]
extern crate self as halopdf_imaging;
#[cfg(all(test, feature = "screen-testing"))]
#[path = "../tests/it/main.rs"]
pub(crate) mod integration;

#[cfg(test)]
fn main() {
    halopdf_ui::registry!();
    halopdf_ui::testing::run(module_path!(), env!("CARGO_PKG_NAME"), &halopdf_ui::testing::Registry::of(&[register]));
}
