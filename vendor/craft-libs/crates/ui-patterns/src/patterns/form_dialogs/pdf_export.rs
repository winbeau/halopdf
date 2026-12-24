//! `PdfExportDialog`: File > Save as PDF over [`craft_pdf::settings`].

use crate::contract::Bind;
use crate::runtime::env::UnitKind;
use craft_behavior::DisplayOrder;
use craft_pdf::settings::{ColorMode, PdfPreset, PdfSettings, ProfileCatalog};

/// Which artboards to write.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum PdfArtboards {
    /// Every artboard, one page each.
    #[default]
    All,
    /// A 1-based range such as `"1-3, 5"`, which the app reads.
    Range(String),
}

/// File > Save as PDF: a preset row, Standard and Compatibility, and a list of sections (General, Compression, Marks
/// and Bleeds, Output, Advanced, Security and Summary) beside the shown section.
///
/// - **Presets.** The row lists the built-in presets and the app's `saved_presets`. Choosing one fills every row; a
///   change to any value marks the preset as modified. New, Rename and Delete come back as [`PdfPresetEvent`]s, which
///   the app stores and hands back with `saved_presets`.
/// - **Standard.** A standard sets the PDF version it allows and turns off what its files can't have (editing data,
///   passwords, PDF layers in PDF/X-1a and PDF/X-3).
/// - **Checks.** The checks of [`craft_pdf::settings`] run every pass; while one fails its message shows under the
///   sections and OK is disabled. A typed artboard range outside `1..=artboard_count` shows its message beside the
///   range field and disables OK.
/// - **Keys.** Tab walks the rows, Enter is OK, Escape cancels, and holding Alt turns Cancel into Reset, which
///   restores the settings from when the dialog opened and keeps it open.
/// - **Result.** OK answers with [`PdfExportResult`]; the app asks for the file to write.
#[must_use = "show the dialog with `show`"]
#[derive(crate::contract::Pattern, crate::contract::Props)]
pub struct PdfExportDialog<'a> {
    app: String,
    settings: Bind<'a, PdfSettings>,
    /// Binds the open state to `open`.
    #[prop(name = "opened")]
    open: Option<Bind<'a, bool>>,
    /// The preset the settings start from, by name; the app's default preset without it.
    #[prop(into)]
    preset: Option<String>,
    /// The presets the user saved, after the built-in ones in the preset list.
    #[prop]
    saved_presets: &'a [PdfPreset],
    /// The names of the saved flattener presets, after the three built-in ones.
    #[prop]
    flattener_presets: &'a [String],
    /// The colour profiles the app knows: Destination and Output intent profile list them.
    #[prop]
    profiles: &'a [String],
    /// The lookup the checks use for the profiles; without one every profile name is unknown.
    #[prop]
    catalog: Option<&'a dyn ProfileCatalog>,
    /// The colour mode of the document, which a blank destination profile follows.
    #[prop]
    color_mode: ColorMode,
    /// The unit lengths (offset, bleed) are shown in; kinds that are not lengths show points.
    #[prop]
    length_unit: UnitKind,
    /// The document's bleed in points (top, bottom, left, right), which "Use document bleed settings" shows.
    #[prop]
    document_bleed: [f64; 4],
    /// The artboards chosen when the dialog opens.
    #[prop]
    artboards: PdfArtboards,
    /// The number of artboards of the document, which a typed range is checked against.
    #[prop]
    artboard_count: Option<usize>,
}
