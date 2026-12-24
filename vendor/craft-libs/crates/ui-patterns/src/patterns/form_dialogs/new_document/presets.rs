//! The data of New Document: the document settings, the built-in presets and categories, the lists the dialog
//! remembers and the rules on them.

use crate::runtime::env::UnitKind;
use craft_behavior::PixelSize;
use serde::{Deserialize, Serialize};

/// The resolution a document without one opens at, in pixels per inch.
const DEFAULT_RESOLUTION: f64 = 300.0;
/// The size a document without one opens at: PhotoCraft's default, 7 x 5 in at 300 ppi.
const DEFAULT_SIZE: PixelSize = PixelSize::new(2100, 1500);

/// The document's colour mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum ColorMode {
    /// One bit per pixel, black or white.
    Bitmap,
    /// One grey channel.
    Grayscale,
    /// Red, green and blue.
    #[default]
    Rgb,
    /// Cyan, magenta, yellow and black.
    Cmyk,
    /// Lightness and the two colour-opponent channels.
    Lab,
}

/// Bits per channel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum BitDepth {
    /// 1 bit: a Bitmap document's only depth.
    One,
    /// 8 bits per channel.
    #[default]
    Eight,
    /// 16 bits per channel.
    Sixteen,
    /// 32-bit floating point.
    ThirtyTwo,
}

/// The id of square pixels, the default pixel aspect ratio.
pub const SQUARE_PIXELS: &str = "square";

fn square_pixels() -> String {
    SQUARE_PIXELS.to_owned()
}

/// What fills the new document's background layer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum BackgroundContents {
    /// White.
    #[default]
    White,
    /// Black.
    Black,
    /// The application's current background colour (`NewDocumentDialog::background_color`).
    BackgroundColor,
    /// No fill.
    Transparent,
    /// A colour the user picked with Custom, sRGB, 0 to 1 per channel.
    Custom([f32; 3]),
}

/// Everything New Document creates a document from: the dialog's result, a saved preset, a recent card and the
/// remembered last values are all this.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct DocumentOptions {
    /// The document name ("Untitled-1"); a preset's own name when saved as one.
    pub name: String,
    /// Width and height in pixels.
    pub size: PixelSize,
    /// The resolution in pixels per inch.
    pub pixels_per_inch: f64,
    /// The unit the size fields show; the size itself is always in pixels.
    pub unit: UnitKind,
    /// The unit the resolution field shows; the resolution itself is stored in pixels per inch.
    pub resolution_unit: UnitKind,
    /// The colour mode.
    pub color_mode: ColorMode,
    /// Bits per channel.
    pub depth: BitDepth,
    /// The colour profile's name; `None` is the working profile of the mode.
    pub profile: Option<String>,
    /// What fills the background layer.
    pub background: BackgroundContents,
    /// Artboards: the document starts with one artboard of this size.
    pub artboard: bool,
    /// The pixel aspect ratio's id: one of [`PIXEL_ASPECTS`] or an id the app listed with
    /// `NewDocumentDialog::custom_pixel_aspects`.
    #[serde(default = "square_pixels")]
    pub pixel_aspect: String,
}

impl Default for DocumentOptions {
    /// 2100 x 1500 px at 300 ppi (7 x 5 in), RGB, 8 bit, white.
    fn default() -> Self {
        Self {
            name: String::new(),
            size: DEFAULT_SIZE,
            pixels_per_inch: DEFAULT_RESOLUTION,
            unit: UnitKind::Pixels,
            resolution_unit: UnitKind::PixelsPerInch,
            color_mode: ColorMode::Rgb,
            depth: BitDepth::Eight,
            profile: None,
            background: BackgroundContents::White,
            artboard: false,
            pixel_aspect: square_pixels(),
        }
    }
}

/// One built-in card: a name and a page size.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct DocumentPreset {
    /// Stable id. The name shows through the word set under it for the built-in presets.
    pub id: &'static str,
    /// The English name, shown when no word set names the id.
    pub name: &'static str,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Resolution in pixels per inch.
    pub pixels_per_inch: f64,
    /// Picking the card turns Artboards on (Photoshop's Web and Mobile presets).
    pub artboard: bool,
}

/// A category tab and its cards.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct PresetCategory {
    /// Stable id: `"photo"`.
    pub id: &'static str,
    /// The English title, shown when no word names the id.
    pub title: &'static str,
    /// The category's cards in display order.
    pub presets: Vec<DocumentPreset>,
}

/// The colour profiles one colour mode offers.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct ColorProfiles {
    /// The mode the profiles are for.
    pub mode: ColorMode,
    /// The working profile's name, listed first as "Working: name".
    pub working: String,
    /// The other profiles.
    pub others: Vec<String>,
}
