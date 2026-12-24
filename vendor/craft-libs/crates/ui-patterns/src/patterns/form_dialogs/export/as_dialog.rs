//! `ExportAsDialog`: File, Export, Export As. The settings are on the left (the format, its options, metadata, colour
//! profile and image size); the preview with the size estimate is on the right. The dialog never encodes: it
//! reports the revision of the settings it wants a preview for and shows the answer the app gives back.

use super::{ExportFormat, ExportFormatDefaults, ExportOptions, ExportPreview};
use crate::dialog::StackDialog;
use crate::patterns::presets::PresetLibrary;
use crate::runtime::requests::HostAnswer;

use crate::contract::{Bind, Outcome, Props as _, Remember as _, SaveKey, Show as _, ShowContainer as _};

use crate::patterns::form_dialogs::Resample;
use crate::runtime::env::Label;

use craft_behavior::PixelSize;

/// File, Export, Export As: format, size, quality, metadata, colour profile, a preview and a size estimate the app
/// computes.
///
/// - The settings: the format, then that format's rows (Lossless, Quality, Bits/Pixel, Transparency), Metadata,
///   Color Space (Convert to sRGB, on by default, and Embed Color Profile), Image Size (Scale, Width, Height,
///   Constrain Proportions, Resample) and Scale All: rows of a size and a file-name suffix, + adding the next size
///   ([`ScaleRow::next`]) and each row's trash button removing it while more than one is left.
/// - Keys: Tab walks the fields and Escape cancels; Enter does not export, only the Export button does. Holding Alt
///   turns Cancel into Reset, which restores the settings the dialog opened with. Export asks the app for a file
///   to write (`ExportAsOutput::requests`), or a folder with more than one Scale All row, and the dialog stays open
///   until the app answers with the path. Without [`folder_export`](ExportAsDialog::folder_export), more than one row
///   refuses Export with a note. An export of several files ([`files`](ExportAsDialog::files)) asks for a folder
///   too where the app can write one.
/// - Settings: the dialog opens on the value in the bind, fitted to the document, and writes its edits back.
/// - Previews: whenever the settings change, `wanted_preview` carries a new revision. The app encodes a proxy and
///   gives it back with `preview`; a size estimate shows at once ("≈ 1.2 MB"), and the app may follow with an exact
///   one for the same revision.
#[must_use = "show the dialog with `show`"]
#[derive(crate::contract::Pattern, crate::contract::Props)]
pub struct ExportAsDialog<'a> {
    file_name: String,
    source: PixelSize,
    bound: Bind<'a, ExportOptions>,
    /// The formats the list offers.
    #[prop(into)]
    formats: Vec<ExportFormat>,
    /// The resample methods the list offers, in the order given; all of them when empty. A method the list lacks,
    /// remembered or from a preset, opens as Automatic when listed, else as the first listed one.
    #[prop]
    methods: Vec<Resample>,
    /// The dialog's title in place of "Export As" ("Export As: Layer 1").
    #[prop(into)]
    title: Option<Label>,
    /// Binds the open state to `open`.
    #[prop(name = "opened")]
    open: Option<Bind<'a, bool>>,
    /// The quality and WebP mode a format takes when the user switches to it.
    #[prop]
    defaults: ExportFormatDefaults,
    /// The app's preview and estimate.
    #[prop]
    preview: Option<ExportPreview>,
    /// The host's answers to the requests of earlier passes: the path its save dialog picked.
    #[prop]
    answers: Vec<HostAnswer>,
    /// The app's save dialog is open: Export waits.
    #[prop]
    saving: bool,
    /// Binds the saved presets of the settings to `presets`.
    #[prop]
    presets: Option<Bind<'a, PresetLibrary<ExportOptions>>>,
    /// Saves the settings under `key` when the app calls [`ExportAsResult::remember`], and opens with them.
    #[prop]
    remember: Option<SaveKey>,
    /// The settings the host opened the dialog with: what Reset restores, in place of the bound settings of the first
    /// pass (a field edited before the dialog was first shown is not the Reset target).
    #[prop]
    opening: Option<ExportOptions>,
    /// Whether the app can write a folder of files, for more than one Scale All row; the default is true. A build
    /// whose file dialog answers no folder (the browser) sets it off.
    #[prop]
    folder_export: bool,
    /// How many files the export writes before Scale All, one per exportable layer of a layer export; the default is
    /// 1. With more than one and [`folder_export`](ExportAsDialog::folder_export), Export asks for a folder.
    #[prop]
    files: usize,
}
