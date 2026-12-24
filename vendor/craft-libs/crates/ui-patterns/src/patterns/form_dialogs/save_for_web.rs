//! `SaveForWebDialog`: the Save for Web dialog on `Dialog`, and `HostedSaveForWeb`, the same dialog owned by a
//! `DialogHost`. The app encodes: the dialog asks for the panes it shows with a revision, and the app answers each
//! with a [`WebVariant`].

use crate::runtime::requests::HostAnswer;

use crate::contract::{Bind, Outcome, Props as _, Show as _, ShowContainer as _};

use crate::runtime::env::Label;

use crate::runtime::memory::{Remember as _, SaveKey};

use crate::runtime::motion::Animate;
use craft_behavior::PixelSize;

use egui::load::SizedTexture;

use serde::{Deserialize, Serialize};

mod model;

pub use model::{Animation, SaveForWebOptions, WebPreset, WebSlice, WebVariant, WebView};

/// The picture the Original pane shows and the answers of the app for the encoded panes.
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct WebPictures {
    /// The Original pane's picture, drawn at the document's size in pixels.
    pub original: Option<SizedTexture>,
    /// The encoded panes by index.
    pub variants: [Option<WebVariant>; 3],
}

/// The Save for Web dialog: the view tabs over a row of preview panes that share one view, the zoom row, the
/// animation row, and the settings column. It is a [`FormDialog`] over [`SaveForWebOptions`].
///
/// - Keys: Tab walks the controls, Enter is Save… unless a field owns it, Escape cancels. Holding Alt turns Cancel
///   into Reset, which restores the settings and the size from when the dialog opened. Ctrl+Z steps the dialog's own
///   settings.
/// - Panes: a drag pans every pane, Ctrl with the wheel zooms about the pointer, a double click fits, a click selects
///   the pane. The zoom row steps through the preview's zoom levels and has Fit and 100%. A click on a slice of the
///   document selects it, and Shift adds it to or removes it from the selection.
/// - Color Table: an indexed format whose shown pane carries a palette lists it in a table; opening an entry files a
///   colour request keyed [`PALETTE_COLOR_KEY`], and the answer is kept in `palette_edits` until the format, the
///   colour count, the palette method or a preset is set. A host answer applies in the pass that takes it; a second
///   pass of the same frame sees none.
/// - Encoding is the app's: [`SaveForWebOutput::wanted_variants`] lists the panes to encode; the app answers with
///   [`WebVariant`]s in `pictures`, and the dialog drops none: the owner of the pictures drops stale ones
///   ([`HostedSaveForWeb::set_variant`]).
/// - Save… files a path request in [`SaveForWebOutput::requests`] (keyed [`SAVE_PATH_KEY`]); the dialog stays open
///   while the host's file dialog is up (`saving` disables Save…). The host's path answer, given through `answers`,
///   closes the dialog as `CloseReason::Activated` and makes `result` the answer.
#[must_use = "show the dialog with `show`"]
#[derive(crate::contract::Pattern, crate::contract::Props)]
pub struct SaveForWebDialog<'a> {
    name: String,
    size: PixelSize,
    pictures: WebPictures,
    options: Bind<'a, SaveForWebOptions>,
    /// Binds the open state to `open`.
    #[prop(name = "opened")]
    open: Option<Bind<'a, bool>>,
    /// The Preset list.
    #[prop]
    presets: Vec<WebPreset>,
    /// The document is an animation: the play row shows and the frame advances while playing.
    #[prop]
    animation: Option<Animation>,
    /// Remembers the last view and, through [`SaveForWebResult::remember`], the last settings under `key`. A
    /// remembered set replaces the bound settings when the dialog opens.
    #[prop]
    remember: Option<SaveKey>,
    /// Whether the host's file dialog is open: Save… waits.
    #[prop]
    saving: bool,
    /// The host's answers to earlier requests: the matte colour and the path of the file to write.
    #[prop]
    answers: Vec<HostAnswer>,
    /// The document's slices, for the Slices choice.
    #[prop]
    slices: &'a [WebSlice],
    /// A notice from the host about slices omitted from the preview and export.
    #[prop]
    slice_warning: Option<Label>,
    /// Binds the view tab to `view`: the dialog shows the bound view and writes the tab the user picks, so the host
    /// and the dialog share one value.
    #[prop]
    view: Option<Bind<'a, WebView>>,
    /// Binds the animation frame the panes show to `frame`: the dialog shows the bound frame and writes the frame Play
    /// moves to, so the host and the dialog share one value.
    #[prop]
    frame: Option<Bind<'a, u32>>,
}
