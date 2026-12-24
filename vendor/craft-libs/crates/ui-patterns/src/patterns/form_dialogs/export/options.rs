//! `FormatOptionsDialog`: the format options asked after the file name is chosen (File, Save, Save As, Save a Copy).
//! JPEG, layered TIFF, Targa and DDS are one form over four parameter lists; OK and Cancel, Enter and Escape come from
//! `ParamDialog`, and Cancel abandons the save.

use super::SizeEstimate;
use crate::contract::Bind;
use crate::patterns::form_dialogs::DialogFields;
use serde::{Deserialize, Serialize};

/// Which format's options a [`FormatOptionsDialog`] asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ExportOptionsKind {
    /// JPEG: quality and encoding.
    Jpeg,
    /// Layered TIFF: keep or discard the layers.
    Tiff,
    /// Targa: bits per pixel.
    Targa,
    /// DDS: block compression and mipmaps.
    Dds,
}

/// JPEG's encoding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum JpegFormat {
    /// Standard sequential JPEG.
    #[default]
    Baseline,
    /// Sequential JPEG with optimized Huffman tables (smaller file).
    BaselineOptimized,
    /// Progressive JPEG that fills in over several scans.
    Progressive,
}

/// What JPEG Options answers with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct JpegOptions {
    /// The scale of 0 to 12; [`jpeg_quality_percent`] gives the encoder's 1 to 100.
    pub quality: u8,
    /// The JPEG encoding.
    pub format: JpegFormat,
}

/// What layered-TIFF Options answers with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct TiffOptions {
    /// Save a flattened copy instead of the layers.
    pub discard_layers: bool,
    /// Don't ask again: the app clears its "ask before saving layered TIFF" preference.
    pub dont_show_again: bool,
    /// How the pixel data is compressed.
    pub compression: TiffCompression,
    /// Save the reduced-resolution levels of a pyramidal TIFF.
    pub pyramid: bool,
    /// Keep the transparency as an alpha channel.
    pub transparency: bool,
}

/// How a TIFF's pixel data is compressed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TiffCompression {
    /// No compression.
    #[default]
    None,
    /// LZW.
    Lzw,
    /// ZIP (Deflate).
    Zip,
}

/// What the TIFF rows know of the document: which rows the list has. The plain and the hosted dialog build the same
/// list from this one value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TiffDocument {
    /// The document has layers: Discard Layers shows.
    layered: bool,
    /// The document has transparency: Save Transparency shows.
    transparent: bool,
    /// The app asks before saving layered TIFF files: the note and Don't show again show, while layers are kept.
    layer_note: bool,
}

impl Default for TiffDocument {
    /// A layered, transparent document of an app that asks about layers: every row.
    fn default() -> Self {
        TiffDocument { layered: true, transparent: true, layer_note: true }
    }
}

/// What Targa Options answers with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TargaOptions {
    /// Bits per pixel, 24 or 32.
    pub bits: u8,
}

/// DDS block compression.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum DdsCompression {
    /// No compression.
    #[default]
    None,
    /// BC1 / DXT1.
    Bc1,
    /// BC2 / DXT3.
    Bc2,
    /// BC3 / DXT5.
    Bc3,
}

/// What DDS Options answers with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DdsOptions {
    /// The block compression.
    pub compression: DdsCompression,
    /// Generates mipmaps.
    pub mipmaps: bool,
}

/// The options of one format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FormatOptions {
    /// JPEG options.
    Jpeg(JpegOptions),
    /// Layered TIFF options.
    Tiff(TiffOptions),
    /// Targa options.
    Targa(TargaOptions),
    /// DDS options.
    Dds(DdsOptions),
}

/// The options dialog of one export format: JPEG (the quality as a field, a slider and a preset list, then the
/// encoding), layered TIFF (keep or discard the layers, and not to ask again), Targa (24 or 32 bits per pixel) or DDS
/// (compression and mipmaps).
///
/// - Keys: Tab walks the fields, Enter is OK unless Cancel has focus, Escape cancels, which abandons the save.
///   Holding Alt turns Cancel into Reset, which restores the options the dialog opened with.
/// - Opens with `initial` when it is the options of the dialog's format (the quality a JPEG document was saved with,
///   32 bits for an image with alpha), else with [`FormatOptions::default_for`].
#[must_use = "show the dialog with `show`"]
#[derive(crate::contract::Pattern, crate::contract::Props)]
pub struct FormatOptionsDialog<'a> {
    kind: ExportOptionsKind,
    /// Binds the open state to `open`.
    #[prop(name = "opened")]
    open: Option<Bind<'a, bool>>,
    /// The options the dialog opens with.
    #[prop]
    initial: Option<FormatOptions>,
    /// The estimated size of the saved file, shown in the footer: `None` while no answer came ("…"), `Some(None)` when
    /// the app has no estimate ("—"), else the size.
    #[prop]
    estimate: Option<Option<SizeEstimate>>,
    /// The TIFF rows the document has.
    tiff: TiffDocument,
    /// The values the hosted dialog keeps; without them the parameter dialog keeps its own.
    values: Option<Bind<'a, DialogFields>>,
    /// The values the host opened, which Reset restores; with `values`, they are not opened again.
    opening: Option<DialogFields>,
}
