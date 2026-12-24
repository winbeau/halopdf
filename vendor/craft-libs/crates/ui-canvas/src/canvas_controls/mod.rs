//! The canvas controls: leaves a `Canvas` body shows (`#[component(canvas_control)]`), and the contextual task bar
//! (`TaskBar`), a pattern a canvas body shows over its document.

mod words;

// Guides and smart guides.
pub(crate) mod guides;
pub(crate) mod smart_guides;
pub(crate) use smart_guides::paint_lines;

 /*G7*/
 /*G7*/
pub(in crate) use guides::Guides; /*G7*/
 /*G7*/
pub(in crate) use guides::reading; /*G7*/
pub(in crate) use smart_guides::Measure; /*G8*/
pub(in crate) use smart_guides::SmartGuides; /*G8*/
 /*G8*/
pub(in crate) use smart_guides::SmartLine; /*G8*/
pub use words::CanvasControlWords;

// Selection outlines, grids and previews (canvas-controls-b).
mod bands;
pub(crate) mod grid;
pub(crate) mod line_preview;
pub(crate) mod marquee;
pub(crate) mod outline;
pub(crate) mod pixel_grid;
pub(crate) mod task_bar;

 /*G9*/
 /*G9*/
pub(in crate) use grid::CanvasGrid; /*G10*/
pub(in crate) use grid::GridAxis; /*G10*/
pub(in crate) use grid::GridCrowding; /*G10*/
 /*G10*/
pub(in crate) use grid::GridLines; /*G10*/
 /*G10*/
pub(in crate) use grid::MAX_LINES; /*G10*/
 /*G11*/
pub(in crate) use line_preview::StraightLinePreview; /*G11*/
pub(in crate) use marquee::Marquee; /*G12*/
 /*G12*/
 /*G12*/
 /*G12*/
pub(in crate) use marquee::Run; /*G12*/
 /*G13*/
pub(in crate) use outline::HoverOutline; /*G13*/
pub(in crate) use outline::HoverShape; /*G13*/
 /*G13*/
pub(in crate) use outline::SelectionOutline; /*G13*/
 /*G13*/
 /*G13*/
 /*G14*/
pub(in crate) use pixel_grid::PixelGrid; /*G14*/
 /*G14*/
pub(in crate) use task_bar::TaskBar; /*G15*/
 /*G15*/
 /*G15*/
 /*G15*/
 /*G15*/
 /*G15*/
// End of canvas-controls-b.

// Brush overlays.
pub(in crate) mod brush;
