//! Runs a page's content streams against a [`Device`], which draws or records what they paint: fonts, colour spaces, images,
//! patterns, shadings, transparency groups, optional content and annotations. Substitutes for the standard 14 fonts and the
//! CMYK display profile are built in.
//!
//! Began as hayro-interpret 0.7.0; `crates/raster/CHANGES.md` has its history.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

#[macro_use]
mod log;

mod cache;
mod cmyk_group;
mod cmyk_inverse;
mod context;
mod convert;
mod device;
mod function;
mod interpret;
mod ocg;
mod soft_mask;
mod types;
mod x_object;
/// PdfCraft patch: exported for its regression test.
pub use x_object::image_size_ok;

pub mod color;
pub mod encode;
pub mod font;
pub mod gradient;
pub mod pattern;
pub mod shading;
pub mod util;

pub use cache::CacheKey;
pub use cmyk_group::CmykGroup;
pub use context::*;
pub use device::*;
pub use function::Function;
pub use halopdf_cmap;
pub use halopdf_syntax;
pub use interpret::*;
pub use soft_mask::*;
pub use types::*;
pub use util::{RectExt, TransformExt};
