#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

//! The canvas text editor, the find bar and the values of the font controls.
//!
//! - [`find`] (feature `find`): the matches of a search across the pages of a document, and its options.
//! - [`quotes`]: smart quotes, the straight quotes typed into text turned into the language's own.
//! - [`ui`] (feature `ui`): the editor of text on a canvas, the find bar, and what a font or paragraph control reports.
#![warn(missing_docs)]

#[cfg(feature = "find")]
pub mod find;
pub mod quotes;
#[cfg(feature = "ui")]
pub mod ui;

/// The stories and trials of the crate's UI, registered in halopdf-ui's registry.
#[cfg(feature = "screen-testing")]
pub mod testing {

    #[cfg(feature = "suite")]
    halopdf_ui::registry!();
}

#[cfg(all(test, feature = "screen-testing"))]
extern crate self as halopdf_text;
#[cfg(all(test, feature = "screen-testing"))]
#[path = "../tests/it/main.rs"]
pub(crate) mod integration;

#[cfg(test)]
fn main() {
    halopdf_ui::registry!();
    halopdf_ui::testing::run(module_path!(), env!("CARGO_PKG_NAME"), &halopdf_ui::testing::Registry::of(&[register]));
}
