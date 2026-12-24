//! The canvas controls: leaves a `Canvas` body shows (`#[component(canvas_control)]`), and the contextual task bar
//! (`TaskBar`), a pattern a canvas body shows over its document.

mod words;

// Guides and smart guides.
pub(crate) mod smart_guides;
pub(crate) use smart_guides::paint_lines;

pub use smart_guides::{SmartGuides, SmartLine};
pub use words::CanvasControlWords;

// Selection outlines, grids and previews (canvas-controls-b).
pub(crate) mod outline;
pub(crate) mod task_bar;

pub use outline::{HoverOutline, HoverShape, SelectionOutline};
pub use task_bar::TaskBar;
// End of canvas-controls-b.

// Brush overlays.
pub mod brush;
