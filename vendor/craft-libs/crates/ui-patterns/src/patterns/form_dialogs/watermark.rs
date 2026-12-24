//! `Watermark`: the watermark rows of an export dialog: the style (text or graphic), the text or the image, the
//! orientation, the position, the rotation, the size, the opacity, the insets and the shadow.

use crate::contract::{Bind, Props as _};

use crate::pickers::Anchor9;

use crate::runtime::env::Label;

use serde::{Deserialize, Serialize};

/// Text or an image.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum WatermarkStyle {
    /// Watermark text.
    Text(String),
    /// The image file's path.
    Graphic(String),
}

/// A watermark. Sizes are percent of the image's short edge.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct WatermarkSettings {
    /// Text or image.
    pub style: WatermarkStyle,
    /// Lays text out vertically instead of horizontally.
    pub vertical: bool,
    /// One of the nine anchors.
    pub position: Anchor9,
    /// 0, 90, 180 or 270 degrees.
    pub rotation: u16,
    /// 1 to 15 percent.
    pub size: f32,
    /// 5 to 100 percent.
    pub opacity: f32,
    /// 0 to 40 percent each, across and down.
    pub inset: [f32; 2],
    /// Draws a drop shadow behind the watermark.
    pub shadow: bool,
}

impl Default for WatermarkSettings {
    /// Size 3.5 %, opacity 70 %, inset 2.5 % on both axes, bottom right, shadow on.
    fn default() -> Self {
        Self {
            style: WatermarkStyle::Text(String::new()),
            vertical: false,
            position: Anchor9::BottomRight,
            rotation: 0,
            size: 3.5,
            opacity: 70.0,
            inset: [2.5, 2.5],
            shadow: true,
        }
    }
}

/// The watermark rows of an export dialog: Style (Text, Graphic), the text field or the image path with Choose…,
/// Orientation, Position as the 3 by 3 reference point, Rotation, Size, Opacity, Inset X and Y, and Shadow.
///
/// - The text and the image path are kept apart: switching the style restores each.
/// - Size, opacity and the insets are percent of the image's short edge. An inset along an axis the position centres
///   on is disabled.
/// - The preview stays the export dialog's.
#[must_use = "show the rows with `show`"]
#[derive(crate::contract::Pattern)]
pub struct Watermark<'a> {
    label: Label,
    value: Bind<'a, WatermarkSettings>,
}
