//! The size dialogs `ImageSize` and `CanvasSize`: the rows, the readouts and the dialog around them that the two share,
//! and the `Resample` and `CanvasExtension` choices.

use super::size_model::LinkedSize;
use serde::{Deserialize, Serialize};

pub(crate) mod canvas;
pub(crate) mod image;

/// How the pixels are made when the size changes: Photoshop's Resample list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum Resample {
    /// The method suited to the change.
    Automatic,
    /// Enlarges and keeps the detail.
    PreserveDetails,
    /// Smooth gradients for an enlargement.
    BicubicSmoother,
    /// Sharp edges for a reduction.
    BicubicSharper,
    /// Smooth gradients.
    Bicubic,
    /// Hard edges.
    NearestNeighbor,
    /// The average of the four nearest pixels.
    Bilinear,
    /// Sharp results.
    Lanczos,
}

/// What fills the area a larger canvas adds. Serialised camelCase (`"background"`, `{"other": [r, g, b]}`), the
/// form automation reads and writes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum CanvasExtension {
    /// The foreground colour.
    Foreground,
    /// The background colour.
    Background,
    /// White.
    White,
    /// Black.
    Black,
    /// Mid gray.
    Gray,
    /// A colour the app chose, as red, green and blue between 0 and 1.
    Other([f32; 3]),
    /// Nothing: the added area is transparent (a document with no background).
    Transparent,
}
