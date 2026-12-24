//! `FullWindowCanvas`: the canvas region of a full-window dialog, and `RasterOverlay`, a further image drawn over it.

use super::view::FullWindowView;
use crate::canvas::{CanvasTool, NavigationOptions, RasterSource};
use crate::contract::{Bind, Outcome, Props as _, Show as _, ShowContainer as _};
use crate::primitives::Checker;
use craft_behavior::geometry::quad::Homography;
use craft_behavior::kurbo::Rect as Rect64;
use egui::{Color32, Rect, Ui};

/// An image drawn over the canvas's image: the selection's ants, Content-Aware Fill's sampling tint, Liquify's freeze
/// mask. The source covers the image's pixels as the image's own source does (one texel per pixel at factor 1); an
/// app that keeps the overlay at a reduced resolution answers `read` from its reduced copy. The overlay is drawn
/// through a `RasterDisplay` of its own over the same view, so it lines up with the image at every zoom.
pub(in crate) struct RasterOverlay<'a> {
    source: &'a dyn RasterSource,
    tint: Option<Color32>,
    mapping: Option<(Homography, u32, Option<Rect64>)>,
}

type ControlsFn<'a> = Box<dyn FnMut(&mut Ui, Rect) + 'a>;

/// The canvas region of a full-window dialog: the app's image, its overlays and one tool, filling what the other
/// regions left.
///
/// - **Look.** The canvas surface; the image through `RasterDisplay` over the [checkerboard](Self::checkerboard), with
///   the divider rule outside its edge;
///   then each [`RasterOverlay`] in the order given (they paint and have no AccessKit node of their own); then the canvas controls of [`controls`](Self::controls); then
///   the tool's own painting and cursor.
/// - **View.** [`FullWindowView`], bound by the app, fits the image on the first pass and keeps fitting it until the
///   user zooms or pans. The canvas settles it on the rect its body fills and writes it back. The inner `Canvas`
///   moves the view as every document canvas does: the wheel, pinch and two-finger scroll follow the user's
///   [`NavigationOptions`], zooming about the pointer; the middle button pans; Overscroll off keeps the image in view;
///   a tool's eased zoom eases. Space-drag and the momentary Zoom (Cmd+Space, Alt+Space) run in the tool host
///   from a [`Momentary`] set the canvas keeps between passes. The zoom commands (`ViewCommands`) reach the view through the dialog's command scope and the
///   zoom bar; the canvas is no instance of them, so the chords act on the view while it has the focus.
/// - **Tool.** One `CanvasTool` in a `ToolHost` on this canvas; presses, drags, keys and the cursor are the host's.
///   Without a tool the canvas navigates with a Hand tool it keeps between passes.
/// - **Keyboard and AccessKit.** The canvas is one Tab stop named by its label; while it has the focus its keys are
///   the tool's. The image, overlays and tool geometry never mirror in a right-to-left interface.
#[derive(crate::contract::Pattern)]
#[must_use = "show the canvas with `show`"]
pub(in crate) struct FullWindowCanvas<'a> {
    view: Bind<'a, FullWindowView>,
    source: &'a dyn RasterSource,
    checkerboard: Option<Checker>,
    overlays: Vec<RasterOverlay<'a>>,
    tool: Option<&'a mut dyn CanvasTool>,
    navigation: NavigationOptions,
    controls: Option<ControlsFn<'a>>,
}

impl<'a> FullWindowCanvas<'a> {
    /// A canvas showing the image `source` through `view`.
    ///
    /// The canvas writes the view it settled on its rect, and the view the wheel, a pan or the tool made, through
    /// `view`, so a binding is the one place the view lives: one the app owns (`Bind::bound`), the canvas's own
    /// memory (`Bind::kept`), or a given value (`Bind::given`), which is read and never written.
    pub(in crate) fn new(view: Bind<'a, FullWindowView>, source: &'a dyn RasterSource) -> Self {
        FullWindowCanvas {
            view,
            source,
            checkerboard: None,
            overlays: Vec::new(),
            tool: None,
            navigation: NavigationOptions::default(),
            controls: None,
        }
    }

    /// The user's navigation options (default: Photoshop's).
    pub(in crate) fn navigation(mut self, options: NavigationOptions) -> Self {
        self.navigation = options;
        self
    }
}

#[cfg(feature = "testing")]
mod trials {}
