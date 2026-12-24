//! `ImageSize`: the Image Size dialog.

use super::{Kit, LinkedSize, Resample, SizeForm, SizingOutput, show_form};
use crate::choice::Checkbox;
use crate::contract::{Bind, Props as _, Show as _, ShowContainer as _};
use crate::dialog::{HeldAnswer, StackDialog};
use crate::layout_components::Row;
use crate::pickers::Select;
use crate::runtime::env::UnitKind;
use crate::runtime::{keys, overlay};
use craft_behavior::PixelSize;
use craft_keymap::{Chord, Mods};
use egui::Ui;

/// What Image Size answers with at OK.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub(in crate) struct ImageSizeResult {
    /// The new size in pixels.
    pub(in crate) size: PixelSize,
    /// The new resolution, in pixels per inch.
    pub(in crate) pixels_per_inch: f64,
    /// The unit the width and height showed at OK.
    pub(in crate) unit: UnitKind,
    /// The unit the resolution showed at OK.
    pub(in crate) resolution_unit: UnitKind,
    /// The method the pixels are made with; `None` when Resample is off and the pixel count stays.
    pub(in crate) resample: Option<Resample>,
    /// Whether layer effects scale with the image.
    pub(in crate) scale_styles: bool,
    /// Whether the resolution differs from the opening one. The opening resolution is held to the dialog's range, so
    /// while this is `false` the app keeps the document's own resolution, which may lie outside it.
    pub(in crate) resolution_changed: bool,
}

/// What Image Size reports: its response, how it closed and the [`ImageSizeResult`] at OK.
pub(in crate) type ImageSizeOutput = SizingOutput<ImageSizeResult>;

/// The values Image Size edits: the linked size, the Resample method and Scale Styles. The app builds them when it
/// opens the dialog and keeps them in the binding the dialog edits.
#[derive(Clone, Debug, PartialEq)]
pub(in crate) struct ImageSizeValues {
    size: LinkedSize,
    method: Resample,
    scale_styles: bool,
}

impl ImageSizeValues {

    /// What OK answers with for these values.
    fn result(&self) -> ImageSizeResult {
        ImageSizeResult {
            size: self.size.pixels(),
            pixels_per_inch: self.size.pixels_per_inch(),
            unit: self.size.unit(),
            resolution_unit: self.size.resolution_unit(),
            resample: self.size.is_resampling().then_some(self.method),
            scale_styles: self.scale_styles,
            resolution_changed: self.size.resolution_changed(),
        }
    }

    /// The values for a document of `size` pixels, at 72 pixels per inch, in pixels, resampling automatically with
    /// Scale Styles on.
    pub(in crate) fn new(size: PixelSize) -> Self {
        ImageSizeValues { size: LinkedSize::new(size), method: Resample::Automatic, scale_styles: true }
    }

    /// The resolution the document opens with, in pixels per inch.
    #[must_use]
    pub(in crate) fn pixels_per_inch(mut self, pixels_per_inch: f64) -> Self {
        self.size = self.size.opening_resolution(pixels_per_inch);
        self
    }

    /// The points in an inch of the Points and Picas units: 72, or 72.27 for traditional points.
    #[must_use]
    pub(in crate) fn points_per_inch(mut self, points_per_inch: f64) -> Self {
        self.size = self.size.points_per_inch(points_per_inch);
        self
    }

    /// The unit the width and height open in.
    #[must_use]
    pub fn unit(mut self, unit: UnitKind) -> Self {
        self.size.set_unit(unit);
        self
    }

    /// The unit the resolution opens in.
    #[must_use]
    pub(in crate) fn resolution_unit(mut self, unit: UnitKind) -> Self {
        self.size.set_resolution_unit(unit);
        self
    }

    /// Whether Resample opens on; the default is on.
    #[must_use]
    pub(in crate) fn resampling(mut self, on: bool) -> Self {
        self.size.resampling(on);
        self
    }

    /// The method Resample opens with, and returns to when it is turned on again.
    #[must_use]
    pub(in crate) fn method(mut self, method: Resample) -> Self {
        self.method = method;
        self
    }

}

impl Default for ImageSizeValues {
    /// The values of an empty document, which the dialog refuses to answer with.
    fn default() -> Self {
        ImageSizeValues::new(PixelSize::new(0, 0))
    }
}

impl SizeForm for ImageSizeValues {
    fn pixels(&self) -> PixelSize {
        self.size.pixels()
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
pub(in crate) struct ImageSize<'a> {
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

impl<'a> ImageSize<'a> {
    /// The dialog over `values`.
    pub(in crate) fn new(values: Bind<'a, ImageSizeValues>) -> Self {
        ImageSize { values, open: None, methods: Vec::new(), bytes_per_pixel: 4.0, held: None }
    }

    /// Shows the dialog.
    pub fn show(self, ui: &mut Ui) -> ImageSizeOutput {
        let ImageSize { values, open, methods, bytes_per_pixel, held } = self;
        let kit = Kit::new(ui);
        let entries = Resample::entries(kit.words(), &methods);
        let first_method = entries.first().and_then(|entry| entry.value().copied());

        let words = kit.words();
        let title = words.image_size_title.clone();
        show_form(
            ui,
            title,
            open,
            values,
            held,
            |ui, state| {
                if let (false, Some(first)) = (entries.iter().any(|entry| entry.value() == Some(&state.method)), first_method) {
                    state.method = first;
                }
                let (now, original) = (state.size.pixels(), state.size.original());
                let tone = kit.tone_of(now);
                let size = kit.file_size(now, bytes_per_pixel);
                // "(was …)" only once the pixel size differs from the document's.
                let shown = if now == original {
                    size
                } else {
                    words.size_was.fill(&[("size", size.as_str()), ("old", kit.file_size(original, bytes_per_pixel).as_str())])
                };
                kit.readout(ui, &words.image_size, shown, tone);
                kit.readout(ui, &words.dimensions, kit.dimensions(now), tone);
                kit.refusal(ui, now);
                kit.sides(ui, &mut state.size);
                kit.resolution(ui, &mut state.size);

                if !ui.is_sizing_pass() && overlay::drawing_top_modal(ui.ctx()) {
                    let owner = ui.scope_id().with("resample-keys");
                    for (key, method) in Resample::KEYS {
                        let chord = Chord::new(Mods::ALT, key);
                        keys::capture(ui.ctx(), owner, chord);
                        while keys::take_claimed(ui.ctx(), owner, chord) {
                            let offered = |method: &Resample| entries.iter().any(|entry| entry.value() == Some(method));
                            if let Some(method) = method.filter(|method| state.size.is_resampling() && offered(method)) {
                                state.method = method;
                            }
                        }
                    }
                }
                // Resample and its method share a row that starts in the control column.
                Row::new().id_salt("resample-row").show(ui, |ui, _| {
                    let on = Checkbox::new(Bind::given(state.size.is_resampling())).label(words.resample.clone()).id_salt("resample").show(ui);
                    if let Some(on) = on.value().copied() {
                        state.size.resampling(on);
                    }
                    if state.size.is_resampling() {
                        let picked = Select::new(words.resample_method.clone(), Bind::given(state.method), &entries).id_salt("method").show(ui);
                        if let Some(method) = picked.value().copied() {
                            state.method = method;
                        }
                    }
                });
                let styles = Checkbox::new(Bind::given(state.scale_styles))
                    .label(words.scale_styles.clone())
                    .id_salt("scale-styles")
                    .enabled(state.size.is_linked())
                    .show(ui);
                if let Some(on) = styles.value().copied() {
                    state.scale_styles = on;
                }
            },
            ImageSizeValues::result,
        )
    }
}

