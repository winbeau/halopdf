//! `FullWindowView`: the view of a full-window canvas as plain data. The canvas view commands
//! ([`ViewCommands`](crate::canvas::ViewCommands)) act on it.

use crate::canvas::{ViewCommands, ViewTarget};
use craft_behavior::canvas::zoom;
use craft_behavior::kurbo::{Point, Size};
use craft_behavior::{CanvasView, PixelSize};
use egui::Rect;

/// The highest device zoom a fitted view reaches: a small image is magnified up to 400 % to fill the canvas.
const FIT_MAX: f64 = 4.0;

/// How a full-window canvas shows its image: fitted, or a zoom and a centre the user chose.
///
/// Plain data the workspace keeps beside its session, never in its undo history: Undo never moves the view. A new
/// view is fitted. The canvas settles it on its rect each pass (so a window resize refits a fitted view) and reports
/// the next view in its output; the zoom bar steps from the same value.
///
/// - Fitted: the whole image shows centred, magnified up to 400 % ([`ViewCommands::FitOnScreen`] with a fit ceiling of
///   400 %).
/// - A zoom (wheel, pinch, commands, the Zoom tool, the zoom bar) or a pan (Space, the middle button, the Hand tool)
///   by the user ends the fit; [`ViewCommands::FitOnScreen`] returns to it.
/// - Zooms stay inside `ZoomLadder`'s range for the image's size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate) struct FullWindowView {
    fit: bool,
    view: CanvasView,
    size: Size,
    pixels_per_point: f32,
}

impl Default for FullWindowView {
    fn default() -> Self {
        Self::new()
    }
}

impl FullWindowView {
    /// A fitted view of an image not yet shown.
    pub(in crate) fn new() -> Self {
        Self { fit: true, view: CanvasView::new(Rect::ZERO, Point::ZERO, 1.0), size: Size::ZERO, pixels_per_point: 1.0 }
    }

    /// The canvas view of the last settled pass.
    pub fn view(&self) -> CanvasView {
        self.view
    }

    /// The image's size as the last settled pass saw it.
    pub fn size(&self) -> Size {
        self.size
    }

    /// The device zoom on screen, 1 = 100 %.
    pub(in crate) fn device_zoom(&self) -> f64 {
        zoom::device(&self.view, self.pixels_per_point)
    }

    /// The view on `rect` for an image of `size` pixels at `pixels_per_point`: fitted while [`is_fit`](Self::is_fit),
    /// else the zoom and centre kept. Records `size` and, while fitted, the zoom it fitted to.
    #[must_use]
    pub(in crate) fn settled(mut self, rect: Rect, size: PixelSize, pixels_per_point: f32) -> Self {
        self.size = Size::new(f64::from(size.width), f64::from(size.height));
        self.pixels_per_point = pixels_per_point;
        self.view.rect = rect;
        self.refit();
        self
    }

    /// What the view commands act on: the image, fitted up to [`FIT_MAX`].
    fn target(&self) -> ViewTarget {
        ViewTarget::new(self.size).fit_ceiling(FIT_MAX)
    }

    /// Fits the view to the rect and image size the value holds, while it is fitted.
    fn refit(&mut self) {
        if self.fit && self.size.width > 0.0 && self.size.height > 0.0 {
            let target = self.target();
            ViewCommands::FitOnScreen.apply(&mut self.view, &target, None, self.pixels_per_point);
        }
    }
}
