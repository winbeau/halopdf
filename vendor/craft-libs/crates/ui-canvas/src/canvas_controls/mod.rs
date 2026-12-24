//! The canvas controls: leaves a `Canvas` body shows (`#[component(canvas_control)]`), and the contextual task bar
//! (`TaskBar`), a pattern a canvas body shows over its document.

mod words;

// Guides and smart guides.
pub(crate) mod guides;
pub(crate) mod smart_guides;
pub(crate) use smart_guides::paint_lines;

pub use smart_guides::{SmartGuides, SmartLine};
pub use words::CanvasControlWords;

// Selection outlines, grids and previews (canvas-controls-b).
mod bands;
pub(crate) mod marquee;
pub(crate) mod outline;
pub(crate) mod task_bar;

pub use bands::range_bands;
pub use outline::{HoverOutline, HoverShape, SelectionOutline, path_runs};
pub use task_bar::{TaskBar, TaskBarDismiss, TaskBarPlace};
// End of canvas-controls-b.

// Brush overlays.
