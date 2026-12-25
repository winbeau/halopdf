//! The perspective crop's quad ([`PerspectiveCropQuad`]).

pub(crate) mod perspective_crop;
mod words;

pub use perspective_crop::{PerspectiveCropQuad, grid_lines, grid_steps, is_valid};
