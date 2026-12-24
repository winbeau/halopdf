//! The data of New Document: the document settings, the built-in presets and categories, the lists the dialog
//! remembers and the rules on them.

use craft_behavior::PixelSize;
use serde::{Deserialize, Serialize};




/// The document's colour mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub(in crate) enum ColorMode {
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
pub(in crate) enum BitDepth {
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

impl ColorMode {
    /// Every mode in the Color Mode list's order (Photoshop's).
    pub const ALL: [ColorMode; 5] = [ColorMode::Bitmap, ColorMode::Grayscale, ColorMode::Rgb, ColorMode::Cmyk, ColorMode::Lab];

    /// The depths the mode takes, the one a mode switch lands on first: Bitmap is 1 bit only, every other mode 8,
    /// 16 or 32.
    pub(in crate) fn depths(self) -> &'static [BitDepth] {
        match self {
            ColorMode::Bitmap => &[BitDepth::One],
            _ => &[BitDepth::Eight, BitDepth::Sixteen, BitDepth::ThirtyTwo],
        }
    }

}

/// Which way the page stands. The orientation control swaps width and height, and the built-in cards turn with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub(in crate) enum Orientation {
    /// Taller than wide, or square.
    #[default]
    Portrait,
    /// Wider than tall.
    Landscape,
}

impl Orientation {
    /// Landscape when wider than tall; a square is portrait.
    pub(in crate) fn of(size: PixelSize) -> Self {
        if size.width > size.height { Orientation::Landscape } else { Orientation::Portrait }
    }
}

craft_ui::words! {
    /// The names of the built-in presets, in the order of `PRESET_IDS`.
    pub struct NewDocumentPresetWords {
        names: array [
            "newDocumentPreset.landscape6x4" = "Landscape, 6 x 4",
            "newDocumentPreset.landscape7x5" = "Landscape, 7 x 5",
            "newDocumentPreset.landscape10x8" = "Landscape, 10 x 8",
            "newDocumentPreset.portrait4x6" = "Portrait, 4 x 6",
            "newDocumentPreset.portrait5x7" = "Portrait, 5 x 7",
            "newDocumentPreset.square5x5" = "Square, 5 x 5",
            "newDocumentPreset.letter" = "Letter",
            "newDocumentPreset.legal" = "Legal",
            "newDocumentPreset.tabloid" = "Tabloid",
            "newDocumentPreset.a4" = "A4",
            "newDocumentPreset.a3" = "A3",
            "newDocumentPreset.a5" = "A5",
            "newDocumentPreset.b3" = "B3",
            "newDocumentPreset.b4" = "B4",
            "newDocumentPreset.poster" = "Poster",
            "newDocumentPreset.postcard" = "Postcard",
            "newDocumentPreset.comicBook" = "Comic Book",
            "newDocumentPreset.square12x12" = "Square, 12 x 12",
            "newDocumentPreset.webMostCommon" = "Web Most Common",
            "newDocumentPreset.webMinimum" = "Web Minimum",
            "newDocumentPreset.webLarge" = "Web Large",
            "newDocumentPreset.macbookPro16" = "MacBook Pro 16\"",
            "newDocumentPreset.imac24" = "iMac 24\"",
            "newDocumentPreset.iphone16" = "iPhone 16",
            "newDocumentPreset.iphone16ProMax" = "iPhone 16 Pro Max",
            "newDocumentPreset.ipadPro13" = "iPad Pro 13\"",
            "newDocumentPreset.android1080p" = "Android 1080p",
            "newDocumentPreset.appleWatch45" = "Apple Watch 45mm",
            "newDocumentPreset.hdtv1080p" = "HDTV 1080p",
            "newDocumentPreset.hdtv720p" = "HDTV 720p",
            "newDocumentPreset.uhd4k" = "UHD 4K",
            "newDocumentPreset.dci4k" = "DCI 4K",
            "newDocumentPreset.uhd8k" = "UHD 8K",
        ];
    }
}

