//! `NewDocumentDialog`: File > New. Category tabs over a grid of preset cards, a details column, saved presets and the
//! document settings the app creates the document from.

mod presets;

use crate::contract::{Bind, Outcome, Remember as _, SaveKey, ShowContainer as _};
use crate::runtime::requests::HostAnswer;

use crate::dialog::StackDialog;

use crate::contract::Show as _;

use crate::patterns::presets::PresetLibrary;

use crate::runtime::env::Label;
use craft_behavior::PixelSize;

use craft_theme::Srgba;

pub use presets::{ColorProfiles, DocumentOptions, DocumentPreset, PresetCategory};

/// File > New: category tabs over a grid of preset cards, a details column and Create and Close.
///
/// - Tabs: Recent, the categories and Saved. Recent lists the clipboard's image size first when the app gives one,
///   then the recent documents kept under [`remember_recent`](NewDocumentDialog::remember_recent) (the last 20), then the built-in defaults not yet among them. Saved lists the user's presets in a list
///   whose Delete key removes the picked ones, with "No saved presets yet." when there are none.
/// - Cards: a click or an arrow fills the details; Enter on a card or a double click creates. A built-in card turns with
///   the orientation control. Saved and recent cards restore every setting but the name. A Web or Mobile card turns
///   Artboards on; a card of another category turns it off again only when such a card turned it on.
/// - Details: Name with the Save Document Preset icon, Width and Height with their units, Orientation, Artboards,
///   Resolution, Color Mode, Depth, Color Profile, Pixel Aspect Ratio (the built-in ratios, then the app's
///   [`custom_pixel_aspects`](NewDocumentDialog::custom_pixel_aspects)) and Background Contents. Bitmap takes only 1
///   bit and offers no Transparent background ([`DocumentOptions::fitted`]).
/// - Save Document Preset: the icon opens a pane in place of the details with the first free `Saved N` selected;
///   Save Preset or Enter saves the preset and does not create the document, Cancel goes back. The name is checked by
///   the preset library (not blank, different from the saved names ignoring case), and at most 256 presets are kept.
/// - Keys: Tab walks the fields, Enter is Create unless a field owns it, Escape closes. Holding Alt turns Close into
///   Reset, which restores the settings from when the dialog opened and keeps it open. Ctrl+Z inside the dialog steps
///   the dialog's own settings.
/// - Settings: the dialog opens on the value in the bind (the app seeds it from the last created settings) and writes
///   its edits back. Create answers with `result`, the same settings under the name trimmed.
/// - Custom under Background Contents, or the colour button, asks the app for a colour: the output's `requests` carries
///   the colour request for one pass, and the app answers with `answers`.
/// - Memory: the saved presets are kept across runs. The recent documents are kept under `remember_recent`; the last created settings are the app's.
#[must_use = "show the dialog with `show`"]
#[derive(crate::contract::Pattern, crate::contract::Props)]
pub struct NewDocumentDialog<'a> {
    bound: Bind<'a, DocumentOptions>,
    /// Binds the open state to `open`.
    #[prop(name = "opened")]
    open: Option<Bind<'a, bool>>,
    /// The categories in tab order, in place of `PresetCategory::standard()`.
    #[prop]
    categories: Vec<PresetCategory>,
    /// The cards Recent shows after the recent documents, in place of `PresetCategory::default_recent()`. A card with
    /// the id `"default"` is named "Default {app} Size".
    #[prop]
    recent_defaults: Vec<DocumentPreset>,
    /// Keeps the documents created lately, newest first, under `key`, and lists them in Recent. The result's
    /// [`NewDocumentResult::remember`] stores the list with the created settings added.
    #[prop]
    remember_recent: Option<SaveKey>,
    /// The clipboard holds an image of this size: Recent shows a Clipboard card first and the dialog opens on it.
    #[prop]
    clipboard: Option<PixelSize>,
    /// The app's background colour, offered as the Background Color choice.
    #[prop]
    background_color: Option<Srgba>,
    /// The resolution print presets open at, in pixels per inch.
    #[prop(quantity = "resolution in pixels per inch")]
    print_resolution: f64,
    /// The resolution screen presets open at, in pixels per inch.
    #[prop(quantity = "resolution in pixels per inch")]
    screen_resolution: f64,
    /// The colour profiles each mode offers.
    #[prop]
    profiles: Vec<ColorProfiles>,
    /// The app's own pixel aspect ratios as `(id, name)`, listed after the built-in ones ([`PIXEL_ASPECTS`]); the
    /// names are the user's and are not translated.
    #[prop]
    custom_pixel_aspects: Vec<(String, String)>,
    /// Binds the saved presets of the Saved tab to `saved`, in place of the list the dialog keeps across runs. Each
    /// save and delete is also reported in [`NewDocumentOutput::presets`] for the app to store.
    #[prop]
    saved: Option<Bind<'a, PresetLibrary<DocumentOptions>>>,
    /// Binds the recent documents of the Recent tab to `recent`, in place of the list of `remember_recent`. The dialog
    /// only reads it: the app adds the created document itself.
    #[prop]
    recent: Option<Bind<'a, Vec<DocumentOptions>>>,
    /// Binds the shown tab's id (`recent`, `saved` or a category's id) to `tab`.
    #[prop]
    tab: Option<Bind<'a, String>>,
    /// The application's name, for the "Default {app} Size" card.
    #[prop(into)]
    app_name: Option<Label>,
    /// Keeps the dialog's place and size across runs under `key`.
    #[prop]
    remember: Option<SaveKey>,
    /// The host's answers to the requests of earlier passes.
    #[prop]
    answers: Vec<HostAnswer>,
    /// The settings the host opened the dialog with, the clipboard's size and the default name filled in (as
    /// `HostedNewDocument` does when it is made): the first pass keeps the bound settings as they are, and Reset
    /// restores these (a field edited before the dialog was first shown is not the Reset target).
    #[prop]
    opening: Option<DocumentOptions>,
}
