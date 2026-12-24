//! The export dialogs of the form-dialogs family: Export As, the format options asked after the file name is chosen,
//! and the output path row. The dialogs take plain format descriptions and settings from the app and give settings and
//! a path back; encoding stays in the app.
//!
//! [`export_file_name`] is the pure file-name rule the export dialogs share.

pub(crate) mod as_dialog;
pub(crate) mod options;
pub(crate) mod path_row;

use serde::{Deserialize, Serialize};

use super::Resample;

/// A format Export As offers, described by the app (the dialogs never encode).
#[derive(Clone, Debug, PartialEq, crate::contract::Props)]
#[non_exhaustive]
pub struct ExportFormat {
    /// Stable id, also the settings value: `"png"`.
    pub id: &'static str,
    /// The list's label: "PNG".
    pub name: &'static str,
    /// The extension a picked file gets, without the dot.
    pub extension: &'static str,
    /// Shows Quality (JPG, lossy WebP).
    #[prop]
    pub quality: bool,
    /// Shows Lossless (WebP); Quality hides while it is checked.
    #[prop]
    pub lossless: bool,
    /// Shows Transparency.
    #[prop]
    pub transparency: bool,
    /// Shows Bits/Pixel with these choices besides Auto (TGA: 24, 32); empty for no such row.
    #[prop]
    pub bits: &'static [u8],
    /// The largest side the format can hold (ICO: 256); the dialog warns under the size when the output is larger.
    #[prop(quantity = "document pixels")]
    pub max_side: Option<u32>,
}

/// How the output size is given.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum ExportSize {
    /// Percent of the document, 1 to 1000.
    Scale(f64),
    /// Pixel width and height (any size the aspect lock allows).
    #[non_exhaustive]
    Pixels {
        /// The width in pixels.
        width: u32,
        /// The height in pixels.
        height: u32,
    },
}

/// What metadata goes into the file. `None` also drops the resolution.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum ExportMetadata {
    /// Writes no metadata.
    #[default]
    None,
    /// Writes the EXIF block only.
    Exif,
    /// Writes all metadata.
    All,
}

/// The colour profile of the file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum ExportProfile {
    /// Uses the document's own profile.
    Document,
    /// Converts to sRGB.
    #[default]
    Srgb,
}

/// A Scale All size: a multiple of the export size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum ScaleSize {
    #[allow(missing_docs)]
    #[serde(rename = "0.1x")]
    X0_1,
    #[allow(missing_docs)]
    #[serde(rename = "0.25x")]
    X0_25,
    #[allow(missing_docs)]
    #[serde(rename = "0.3x")]
    X0_3,
    #[allow(missing_docs)]
    #[serde(rename = "0.33x")]
    X0_33,
    #[allow(missing_docs)]
    #[serde(rename = "0.5x")]
    X0_5,
    #[allow(missing_docs)]
    #[serde(rename = "0.75x")]
    X0_75,
    /// The export size itself.
    #[default]
    #[serde(rename = "1x")]
    X1,
    #[allow(missing_docs)]
    #[serde(rename = "1.25x")]
    X1_25,
    #[allow(missing_docs)]
    #[serde(rename = "1.5x")]
    X1_5,
    #[allow(missing_docs)]
    #[serde(rename = "2x")]
    X2,
    #[allow(missing_docs)]
    #[serde(rename = "3x")]
    X3,
}

/// One Scale All row: a size and the suffix its file name takes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ScaleRow {
    /// The multiple of the export size.
    pub size: ScaleSize,
    /// What the file name of this size ends with, before the extension; empty for none.
    pub suffix: String,
}

/// Export As's values: the dialog's result and what the app keeps between opens.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ExportOptions {
    /// An [`ExportFormat::id`].
    pub format: String,
    /// 1 to 100.
    pub quality: u8,
    /// Lossless encoding; applies to WebP.
    pub lossless: bool,
    /// Keeps the alpha channel for formats that support it.
    pub transparency: bool,
    /// The size to export at.
    pub size: ExportSize,
    /// Keeps the document's aspect ratio when one of the pixel dimensions is edited.
    pub lock_aspect: bool,
    /// What metadata goes into the file.
    pub metadata: ExportMetadata,
    /// The colour profile of the file.
    pub profile: ExportProfile,
    /// Embeds the colour profile in the file.
    pub embed_profile: bool,
    /// Bits per pixel; 0 is Auto.
    pub bits: u8,
    /// How the pixels are made when the output size differs from the document's.
    #[serde(default = "default_resample")]
    pub resample: Resample,
    /// Scale All: one file per row, each at its multiple of the export size. Empty reads as one 1x row with no
    /// suffix.
    #[serde(default)]
    pub scale_all: Vec<ScaleRow>,
}

impl Default for ExportOptions {
    /// PNG at 100 percent, aspect locked, quality 85, converted to sRGB with the profile embedded, no metadata.
    fn default() -> Self {
        Self {
            format: "png".to_owned(),
            quality: ExportFormatDefaults::default().jpeg_quality,
            lossless: false,
            transparency: true,
            size: ExportSize::Scale(FULL_SCALE),
            lock_aspect: true,
            metadata: ExportMetadata::None,
            profile: ExportProfile::Srgb,
            embed_profile: true,
            bits: 0,
            resample: default_resample(),
            scale_all: Vec::new(),
        }
    }
}

/// The method a settings value saved without one reads as.
fn default_resample() -> Resample {
    Resample::Automatic
}

/// The scale of the document's own size, in percent.
const FULL_SCALE: f64 = 100.0;

/// The file size line under the preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SizeEstimate {
    /// Scaled from an encode of the downscaled proxy: shown with "≈".
    Proxy(u64),
    /// From an encode of the full image.
    Exact(u64),
}

/// The quality and WebP mode a format takes when the user switches to it, from the app's Export preferences. Qualities
/// are 1 to 100.
#[derive(Clone, Copy, Debug, PartialEq, Eq, crate::contract::Props)]
#[non_exhaustive]
pub struct ExportFormatDefaults {
    /// Quality when JPG is chosen.
    #[prop]
    pub jpeg_quality: u8,
    /// Quality when WebP is chosen.
    #[prop]
    pub webp_quality: u8,
    /// Lossless when WebP is chosen.
    #[prop]
    pub webp_lossless: bool,
}

impl Default for ExportFormatDefaults {
    /// Quality 85 for both, lossless WebP.
    fn default() -> Self {
        Self { jpeg_quality: 85, webp_quality: 85, webp_lossless: true }
    }
}

/// The preview and estimate the app computes for one revision of the settings. The dialog reports each revision it
/// wants in `ExportAsOutput::wanted_preview`; the app gives the answer back with `ExportAsDialog::preview` for as long
/// as it is the newest. An answer for a revision older than the one last asked for is dropped.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct ExportPreview {
    /// The revision of `wanted_preview` this answers.
    pub revision: u64,
    /// What the preview pane shows: the encoded proxy, or that it is still being made or failed.
    pub state: super::PreviewState,
    /// The file size estimate for these settings; `None` until the app has one.
    pub estimate: Option<SizeEstimate>,
}
