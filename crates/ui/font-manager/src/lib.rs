#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

//! The font picker (`ui` feature): [`picker::FontPicker`], a family field with its list of the installed families, each in
//! its own face, over the fonts [`halopdf_font_catalog`] sees.
#![warn(missing_docs)]

#[cfg(feature = "ui")]
pub mod missing;
#[cfg(feature = "ui")]
pub(crate) mod panel;
#[cfg(feature = "ui")]
pub mod picker;

pub use halopdf_font_catalog;
pub use halopdf_font_catalog::{Catalog, FaceInfo, FontEnv, Source};

/// The registered stories and trials of this crate.
#[cfg(feature = "screen-testing")]
pub mod testing {

    #[cfg(feature = "suite")]
    halopdf_ui::registry!();
}
