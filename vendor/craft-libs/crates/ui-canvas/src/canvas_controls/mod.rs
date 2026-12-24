//! The canvas controls: leaves a `Canvas` body shows (`#[component(canvas_control)]`), and the contextual task bar
//! (`TaskBar`), a pattern a canvas body shows over its document.

mod words;

// Guides and smart guides.
pub(crate) mod guides;
pub(crate) mod smart_guides;
pub(crate) use smart_guides::paint_lines;

pub(in crate) use guides::Guides; /*G28*/
pub(in crate) use guides::reading; /*G28*/
pub use smart_guides::SmartGuides; /*G29*/
pub use smart_guides::SmartLine; /*G29*/
pub use words::CanvasControlWords;

// Selection outlines, grids and previews (canvas-controls-b).
mod bands;
pub(crate) mod grid;
pub(crate) mod marquee;
pub(crate) mod outline;
pub(crate) mod pixel_grid;
pub(crate) mod task_bar;

pub(in crate) use bands::range_bands;
pub(in crate) use grid::CanvasGrid; /*G30*/
pub(in crate) use grid::GridCrowding; /*G30*/
pub use outline::HoverOutline; /*G31*/
pub use outline::HoverShape; /*G31*/
pub use outline::SelectionOutline; /*G31*/
pub(in crate) use outline::path_runs; /*G31*/
pub(in crate) use pixel_grid::GridSegment; /*G32*/
pub(in crate) use pixel_grid::PixelGrid; /*G32*/
pub use task_bar::TaskBar; /*G33*/
pub(in crate) use task_bar::TaskBarDismiss; /*G33*/
pub(in crate) use task_bar::TaskBarPlace; /*G33*/
// End of canvas-controls-b.

// Brush overlays.
pub mod brush;
