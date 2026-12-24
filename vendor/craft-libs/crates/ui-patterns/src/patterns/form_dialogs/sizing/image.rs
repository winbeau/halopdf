//! `ImageSize`: the Image Size dialog.

use super::{LinkedSize, Resample};
use crate::contract::{Bind, Props as _};
use crate::dialog::HeldAnswer;
use craft_behavior::PixelSize;

/// The values Image Size edits: the linked size, the Resample method and Scale Styles. The app builds them when it
/// opens the dialog and keeps them in the binding the dialog edits.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageSizeValues {
    size: LinkedSize,
    method: Resample,
    scale_styles: bool,
}

impl ImageSizeValues {
    /// The values for a document of `size` pixels, at 72 pixels per inch, in pixels, resampling automatically with
    /// Scale Styles on.
    pub fn new(size: PixelSize) -> Self {
        ImageSizeValues { size: LinkedSize::new(size), method: Resample::Automatic, scale_styles: true }
    }
}

impl Default for ImageSizeValues {
    /// The values of an empty document, which the dialog refuses to answer with.
    fn default() -> Self {
        ImageSizeValues::new(PixelSize::new(0, 0))
    }
}

/// Image Size: the width, height and resolution with a unit each, the chain that keeps the proportions, Resample with
/// its method list and Scale Styles, over a readout of the file size and the dimensions.
///
/// - Keys: Tab walks the fields, Enter is OK unless a field owns it, Escape cancels. Holding Alt turns Cancel into
///   Reset, which restores the values from when the dialog opened and keeps the dialog open. Ctrl/Cmd+Z steps the
///   dialog's own settings.
/// - With Resample off the pixel count is fixed: the width and height in pixels or percent are disabled, and a
///   physical size changes the resolution.
/// - OK is refused while a side is under 1 or over `MAX_DOCUMENT_SIDE` pixels.
/// - Values: the `values` binding holds them; the app builds them with [`ImageSizeValues::new`] when it opens the
///   dialog.
#[must_use = "show the dialog with `show`"]
#[derive(crate::contract::Pattern, crate::contract::Props)]
pub struct ImageSize<'a> {
    values: Bind<'a, ImageSizeValues>,
    /// Binds the open state to `open`.
    #[prop(name = "opened")]
    open: Option<Bind<'a, bool>>,
    /// The methods the list offers, in the order given; all of them when empty.
    #[prop]
    methods: Vec<Resample>,
    /// The bytes one pixel of the flat image takes, for the file size readout: the mode's colour channels at the
    /// document's depth, no alpha (1/8 for Bitmap, 1 for Indexed).
    #[prop(quantity = "bytes per pixel")]
    bytes_per_pixel: f64,
    /// OK files the values in `held` and the dialog stays open until the host answers.
    #[prop(vis = "pub(crate)")]
    held: Option<&'a mut HeldAnswer<ImageSizeValues>>,
}
