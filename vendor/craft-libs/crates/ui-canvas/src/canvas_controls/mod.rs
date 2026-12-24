//! The canvas controls: leaves a `Canvas` body shows (`#[component(canvas_control)]`), and the contextual task bar
//! (`TaskBar`), a pattern a canvas body shows over its document.

mod words;

// Guides and smart guides.
pub(crate) mod guides;
pub(crate) mod smart_guides;
pub(crate) use smart_guides::paint_lines;

pub use guides::{Guides, reading};
pub use smart_guides::{SmartGuides, SmartLine};
pub use words::CanvasControlWords;

// Selection outlines, grids and previews (canvas-controls-b).
mod bands;
pub(crate) mod grid;
pub(crate) mod line_preview;
pub(crate) mod marquee;
pub(crate) mod outline;
pub(crate) mod pixel_grid;
pub(crate) mod task_bar;

pub use bands::range_bands;
pub use grid::{CanvasGrid, GridCrowding};
pub use outline::{HoverOutline, HoverShape, SelectionOutline, path_runs};
pub use pixel_grid::{GridSegment, PixelGrid};
pub use task_bar::{TaskBar, TaskBarDismiss, TaskBarPlace};
// End of canvas-controls-b.

// Brush overlays.
pub mod brush;
