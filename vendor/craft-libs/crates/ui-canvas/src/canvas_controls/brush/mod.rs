//! The brush tip on the canvas: its cursor, its falloff preview and the resize gesture.
//!
//! Every app with a brush describes its tip once and gets Photoshop's pointers and on-canvas resize. The engine
//! computes the numbers (the 50 % contour, a traced outline, the falloff); the library never sees an engine type.
//!
//! - [`BrushTip`], [`BrushTipOutline`], [`TipRings`]: the tip as the cursor draws it: a round tip's two radii, a
//!   traced shape's rings, or an aliased tip's whole-pixel cell.
//! - [`TipPose`]: the pen's tilt and rotation as the tip's axes in document space.
//! - [`BrushCursor`]: the cursor for the tip under the user's [`BrushCursorOptions`] (Standard, Precise, Normal or
//!   Full Size Brush Tip, Caps Lock, Show Only Crosshair While Painting), through zoom, rotation, flip and pixel
//!   aspect. The cursor service shows it as the window's cursor image where the window takes one.
//! - [`TipCell`]: an aliased tip's pixel cell, a canvas control the tool shows beside the hidden pointer.
//! - [`BrushResize`]: Photoshop's resize drag (Alt + right drag, or Control + Alt + drag): left and right set the
//!   diameter, up and down the hardness ([`BrushLevel`]), reported as [`ResizeStep`]s.
//! - [`TipFalloff`] and [`FalloffPreview`]: the tip's falloff and the canvas control that shows it with the brush
//!   circle round it.
//! - [`StrokeTrail`] and [`CoverageMask`]: the footprint of the stroke being painted, a coverage raster the tool
//!   stamps and the control uploads by its changed rows, in a [`TrailTone`].
//! - [`SourceMarker`]: the clone source's crosshair at a document point.
//!
//! A brush tool returns [`BrushCursor::cursor`] from `CanvasTool::cursor`. The app shows [`BrushResize::preview`] or
//! [`BrushCursor::tip_cell`] at the canvas rect in the canvas body, and the tool hands
//! [`BrushResize::readout_rows`] to `ToolContext::readout`.

pub(crate) mod cursor;
pub(crate) mod falloff;
mod resize;
pub(crate) mod source_marker;
mod tip;
pub(crate) mod trail;

pub(in crate) use cursor::BrushCursor; /*G16*/
pub(in crate) use cursor::BrushCursorOptions; /*G16*/
pub(in crate) use cursor::PaintingCursor; /*G16*/
pub(in crate) use cursor::TipCell; /*G16*/
pub(in crate) use cursor::TipCellStyle; /*G16*/
pub(in crate) use falloff::FalloffPreview; /*G17*/
pub(in crate) use falloff::FalloffPreviewStyle; /*G17*/
pub(in crate) use falloff::TipFalloff; /*G17*/
pub(in crate) use resize::BrushDimensions; /*G18*/
pub(in crate) use resize::BrushLevel; /*G18*/
pub(in crate) use resize::BrushResize; /*G18*/
pub(in crate) use resize::BrushResizeOptions; /*G18*/
pub(in crate) use resize::RESIZE_TRAVEL; /*G18*/
pub(in crate) use resize::ResizeStep; /*G18*/
pub(in crate) use source_marker::SourceMarker;
pub(in crate) use tip::BrushTip; /*G19*/
pub(in crate) use tip::BrushTipOutline; /*G19*/
pub(in crate) use tip::TipPose; /*G19*/
pub(in crate) use tip::TipRings; /*G19*/
pub use trail::CoverageMask; /*G20*/
pub use trail::StrokeTrail; /*G20*/
pub(in crate) use trail::TrailTone; /*G20*/
