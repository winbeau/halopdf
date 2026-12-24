//! Save for Web's values: formats, palettes, dither, metadata, views, options, presets, variants, the result and animations.

#[cfg(doc)]
use super::{SaveForWebDialog, four_up_variants};
use crate::patterns::form_dialogs::Resample;
use crate::runtime::env::Label;
use craft_behavior::PixelSize;
use egui::load::SizedTexture;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The formats of Save for Web.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum WebFormat {
    /// GIF, indexed colour.
    Gif,
    /// PNG with an indexed palette of at most 256 colours.
    Png8,
    /// PNG with 24-bit colour.
    Png24,
    /// JPEG.
    #[default]
    Jpeg,
    /// WebP, lossy or lossless.
    WebP,
    /// Wireless bitmap: one bit per pixel.
    Wbmp,
}

/// How an indexed format's palette is chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum ColorTable {
    /// A palette weighted toward colours the eye notices.
    Perceptual,
    /// As Perceptual, favouring broad areas of colour and web-safe colours.
    #[default]
    Selective,
    /// A palette sampled from the colours most common in the image.
    Adaptive,
    /// The 216 web-safe colours.
    Restrictive,
    /// The image's own colours, when it has at most 256.
    Exact,
}

/// How an indexed format spreads colour error.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Dither {
    /// Nearest palette colour, no dither.
    None,
    /// Error diffusion; the amount sets its strength.
    #[default]
    Diffusion,
    /// A regular halftone-like pattern.
    Pattern,
    /// Random noise.
    Noise,
}

/// What metadata goes into a web file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum WebMetadata {
    /// No metadata.
    None,
    /// The copyright notice only.
    #[default]
    Copyright,
    /// The copyright notice and contact details.
    CopyrightAndContact,
    /// All metadata.
    All,
}

/// The view tabs over the panes. 2-Up is the default; the last tab is remembered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum WebView {
    /// The document alone.
    Original,
    /// The current settings' encode alone.
    Optimized,
    /// Original beside the current settings' encode.
    #[default]
    TwoUp,
    /// Original, the current settings and two cheaper variants (`four_up_variants`).
    FourUp,
}

/// Save for Web's settings: the result, what is remembered, and what the app encodes each variant with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SaveForWebOptions {
    /// The file format.
    pub format: WebFormat,
    /// 0 to 100 (JPEG, lossy WebP).
    pub quality: u8,
    /// The palette method; used by indexed formats.
    pub color_table: ColorTable,
    /// 2 to 256 (GIF, PNG-8).
    pub colors: u16,
    /// How colour error is spread; used by indexed formats.
    pub dither: Dither,
    /// 0 to 100.
    pub dither_amount: u8,
    /// Keeps transparency where the format allows it; otherwise the matte fills it.
    pub transparency: bool,
    /// Writes an interlaced file (GIF, PNG).
    pub interlaced: bool,
    /// 0 to 100.
    pub web_snap: u8,
    /// Writes a progressive JPEG.
    pub progressive: bool,
    /// Optimizes the JPEG encoding for a smaller file.
    pub optimized: bool,
    /// Encodes WebP losslessly; the quality is then ignored.
    pub lossless: bool,
    /// Embeds the colour profile in the file.
    pub embed_profile: bool,
    /// The matte, red, green and blue.
    pub matte: [u8; 3],
    /// Converts the colours to sRGB before encoding.
    pub convert_srgb: bool,
    /// What metadata goes into the file.
    pub metadata: WebMetadata,
    /// The output size in percent of the document, 1 to 1000 with two decimals.
    pub percent: f64,
    /// Exact output dimensions after editing either side, when those take precedence over percent.
    #[serde(default)]
    pub size: Option<PixelSize>,
    /// Makes the other side follow the document's proportions when one side is edited.
    #[serde(default = "constrain_default")]
    pub constrain_proportions: bool,
    /// How the pixels are made when the size differs from the document's.
    pub resample: Resample,
    /// The palette colours the user edited, by index, as red, green and blue.
    #[serde(default)]
    pub palette_edits: BTreeMap<u16, [u8; 3]>,
    /// Which slices of the document the file holds.
    #[serde(default)]
    pub slices: WebSlices,
    /// Whether the export writes an HTML file beside the images.
    #[serde(default = "html_default")]
    pub html: bool,
}

fn constrain_default() -> bool {
    true
}

/// The serde default of [`SaveForWebOptions::html`]: on.
fn html_default() -> bool {
    true
}

/// Which slices of the document Save for Web writes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum WebSlices {
    /// The whole image as one file.
    #[default]
    All,
    /// The user slices.
    User,
    /// The slices with these numbers.
    Selected(Vec<u32>),
}

/// A slice of the document: its number and its rectangle in document pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct WebSlice {
    /// The slice's number.
    pub number: u32,
    /// The slice's rectangle in document pixels.
    pub rect: egui::Rect,
}

impl Default for SaveForWebOptions {
    /// The opening values: JPEG quality 60, Selective 128 colours, Diffusion 88 %, transparency, white matte,
    /// Optimized, Convert to sRGB, Copyright, 100 %.
    fn default() -> Self {
        Self {
            format: WebFormat::Jpeg,
            quality: 60,
            color_table: ColorTable::Selective,
            colors: 128,
            dither: Dither::Diffusion,
            dither_amount: 88,
            transparency: true,
            interlaced: false,
            web_snap: 0,
            progressive: false,
            optimized: true,
            lossless: false,
            embed_profile: false,
            matte: [255, 255, 255],
            convert_srgb: true,
            metadata: WebMetadata::Copyright,
            percent: 100.0,
            size: None,
            constrain_proportions: true,
            resample: Resample::Bicubic,
            palette_edits: BTreeMap::new(),
            slices: WebSlices::All,
            html: true,
        }
    }
}

/// A named set of options in the Preset list.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct WebPreset {
    /// The name in the list.
    pub name: String,
    /// The options the preset sets.
    pub options: SaveForWebOptions,
}

/// One encoded pane the app hands back for a variant the dialog asked for.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct WebVariant {
    /// Which pane: 0 is the current settings, 1 and 2 the 4-Up variants.
    pub index: usize,
    /// The revision `WantedVariant::revision` gave; older answers are dropped.
    pub revision: u64,
    /// The encoded picture, drawn at `size` in document pixels (a reduced proxy texture is drawn at the full size),
    /// or why the encode failed.
    pub picture: Result<SizedTexture, Label>,
    /// The encoded file size in bytes.
    pub bytes: u64,
    /// The palette size of an indexed format.
    pub colors: Option<u16>,
    /// The texture is a reduced proxy (the long side is capped at 2048 px).
    pub proxy: bool,
    /// The palette the encode used, as red, green and blue, when it is an indexed format.
    pub palette: Option<Vec<[u8; 3]>>,
}

/// An animation: the panes show one frame, and Play steps through them.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Animation {
    /// The number of frames; fewer than two shows no play row.
    pub frames: u32,
    /// Frames per second; 30 when it is not positive.
    pub fps: f32,
}
