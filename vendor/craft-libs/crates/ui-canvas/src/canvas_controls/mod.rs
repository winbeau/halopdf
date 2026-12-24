//! The canvas controls: leaves a `Canvas` body shows (`#[component(canvas_control)]`), and the contextual task bar
//! (`TaskBar`), a pattern a canvas body shows over its document.

mod words;

// Guides and smart guides.
pub(crate) mod guides;
pub(crate) mod smart_guides;
pub(crate) use smart_guides::paint_lines;

pub(in crate) use guides::GuideCommands; /*G7*/
pub(in crate) use guides::GuideStyle; /*G7*/
pub use guides::Guides; /*G7*/
pub(in crate) use guides::GuidesOutput; /*G7*/
pub use guides::reading; /*G7*/
pub(in crate) use smart_guides::Measure; /*G8*/
pub use smart_guides::SmartGuides; /*G8*/
pub(in crate) use smart_guides::SmartGuidesStyle; /*G8*/
pub use smart_guides::SmartLine; /*G8*/
pub(in crate) use words::CanvasControlWords;

// Selection outlines, grids and previews (canvas-controls-b).
mod bands;
pub(crate) mod grid;
pub(crate) mod line_preview;
pub(crate) mod marquee;
pub(crate) mod outline;
pub(crate) mod pixel_grid;
pub(crate) mod task_bar;

pub use bands::range_bands; /*G9*/
pub(in crate) use bands::rect_around; /*G9*/
pub use grid::CanvasGrid; /*G10*/
pub(in crate) use grid::GridAxis; /*G10*/
pub use grid::GridCrowding; /*G10*/
pub(in crate) use grid::GridLine; /*G10*/
pub(in crate) use grid::GridLines; /*G10*/
pub(in crate) use grid::GridStyle; /*G10*/
pub(in crate) use grid::MAX_LINES; /*G10*/
pub(in crate) use line_preview::LineGuideStyle; /*G11*/
pub(in crate) use line_preview::StraightLinePreview; /*G11*/
pub(in crate) use marquee::Marquee; /*G12*/
pub(in crate) use marquee::MarqueeLook; /*G12*/
pub(in crate) use marquee::MarqueeShape; /*G12*/
pub(in crate) use marquee::MarqueeStyle; /*G12*/
pub(in crate) use marquee::Run; /*G12*/
pub(in crate) use outline::HoverMask; /*G13*/
pub use outline::HoverOutline; /*G13*/
pub use outline::HoverShape; /*G13*/
pub(in crate) use outline::OutlineStyle; /*G13*/
pub use outline::SelectionOutline; /*G13*/
pub(in crate) use outline::SelectionOutlineLook; /*G13*/
pub use outline::path_runs; /*G13*/
pub use pixel_grid::GridSegment; /*G14*/
pub use pixel_grid::PixelGrid; /*G14*/
pub(in crate) use pixel_grid::PixelGridStyle; /*G14*/
pub use task_bar::TaskBar; /*G15*/
pub(in crate) use task_bar::TaskBarCx; /*G15*/
pub use task_bar::TaskBarDismiss; /*G15*/
pub(in crate) use task_bar::TaskBarKind; /*G15*/
pub(in crate) use task_bar::TaskBarOutput; /*G15*/
pub use task_bar::TaskBarPlace; /*G15*/
// End of canvas-controls-b.

// Brush overlays.
pub mod brush;
