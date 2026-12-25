//! The annotation tool on the canvas and the overlay that draws annotations.

pub(crate) mod overlay;
#[cfg(feature = "suite")]
pub(crate) mod stories;
mod tool;
mod words;

pub use crate::annotate::ShiftLock;
pub use overlay::{AnnotationOverlay, BodyPaint};
pub use tool::{
    AnnotateTool, DEFAULT_COLOR, DrawOptions, EmptyPress, EraseMode, FarNudge, HandlesWhileDrawing, InkStrokes, MarkupPress, OpenOn, SelectOptions,
    ToggleMods,
};
pub use words::{AnnotateCommand, AnnotateIcons, AnnotateWords, PALETTE};
