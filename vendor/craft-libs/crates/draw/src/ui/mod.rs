//! The widgets, for egui: the [`TransformBox`] around an object and the [`PerspectiveCropQuad`].

mod corner;
pub mod crop;
pub mod transform;

pub use crop::PerspectiveCropQuad;
pub use transform::TransformBox;
