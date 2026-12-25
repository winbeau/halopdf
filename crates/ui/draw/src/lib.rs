//! The box that moves, resizes and turns an object on the canvas, and the quad that marks a page seen at an angle: `ui`.
#![warn(missing_docs)]

#[cfg(feature = "ui")]
pub mod ui;

#[cfg(feature = "screen-testing")]
pub mod testing {
    //! The registrations of this crate's stories, for the `tests/it` harness.

    #[cfg(feature = "suite")]
    craft_ui::registry!();
}

#[cfg(all(test, feature = "screen-testing"))]
extern crate self as craft_draw;
#[cfg(all(test, feature = "screen-testing"))]
#[path = "../tests/it/main.rs"]
pub(crate) mod integration;

#[cfg(test)]
fn main() {
    craft_ui::registry!();
    craft_ui::testing::run(module_path!(), env!("CARGO_PKG_NAME"), &craft_ui::testing::Registry::of(&[register]));
}
