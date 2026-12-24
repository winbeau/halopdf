//! Shared optional PDF reading and rendering for Craft applications.
//!
//! Applications retain document models, layout, shaping, font policy and scheduling.
//! Advanced backend re-exports are coupled to the pinned backend, not a universal document model.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

#[cfg(feature = "cos")]
pub mod cos;
#[cfg(feature = "crypt")]
pub mod crypt;
#[cfg(feature = "filters")]
pub mod filters;
#[cfg(feature = "interpret")]
pub use halopdf_interpret as interpret;
pub mod settings;
#[cfg(feature = "read")]
pub use halopdf_syntax as syntax;

#[cfg(feature = "read")]
mod read;
#[cfg(feature = "read")]
pub use read::{
    CancellableOpenError, OpenError, OpenOptions, check_input_size, check_input_size_with, interpret_page, open, open_slice, open_slice_with_options,
    open_slice_with_options_and_cancel, open_with_options, open_with_options_and_cancel,
};
#[cfg(feature = "raster")]
pub mod raster;

/// PDF single-byte encodings (ISO 32000-2 Annex D), WinAnsi/Unicode CMap helpers, and Standard-14 metrics.
#[cfg(feature = "fonts")]
pub mod fonts;

#[cfg(test)]
extern crate self as craft_pdf;

#[cfg(test)]
#[path = "../tests/main.rs"]
mod integration;
