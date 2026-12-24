//! The New Guide Layout calculation and the units the guide dialogs measure in. Pure, so the dialog's live preview
//! and the app's command make the same guides.

use crate::runtime::env::UnitKind;

/// A rectangle a layout fills, in document pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct GuideRect {
    /// Left edge.
    pub x0: f64,
    /// Top edge.
    pub y0: f64,
    /// Right edge.
    pub x1: f64,
    /// Bottom edge.
    pub y1: f64,
}

/// Where New Guide Layout puts its guides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum GuideTarget {
    /// The whole document.
    #[default]
    Document,
    /// Each selected artboard (listed only when the app passes some with `GuideLayoutDialog::artboards`).
    SelectedArtboards,
}

/// The Preset list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum GuideLayoutPreset {
    /// No preset: the fields keep the user's values.
    #[default]
    Custom,
    /// 5 columns, 3 rows, no gutter.
    FiveColumnsThreeRows,
    /// 8 columns, gutter 20 px.
    EightColumns,
    /// 12 columns, gutter 24 px.
    TwelveColumns,
}

/// A length in a unit; a percentage is of the target's width or height.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct GuideLength {
    /// The number of units.
    pub value: f64,
    /// A length unit, or `UnitKind::Percent`.
    pub unit: UnitKind,
}

impl GuideLength {
    /// `value` pixels.
    pub const fn pixels(value: f64) -> Self {
        GuideLength { value, unit: UnitKind::Pixels }
    }
}

/// The document a guide dialog measures in: its size in pixels (for percent), resolution and ruler unit.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct GuideUnits {
    /// The ruler's length unit.
    pub ruler: UnitKind,
    /// Document width in pixels.
    pub width_px: f64,
    /// Document height in pixels.
    pub height_px: f64,
    /// Document resolution, for converting inches, centimetres and points to pixels.
    pub pixels_per_inch: f64,
    /// 72 (PostScript) or 72.27 (traditional): Preferences > Units & Rulers > Point/Pica Size.
    pub points_per_inch: f64,
}

/// Columns or rows of a layout.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct GuideGroup {
    /// The group's check box.
    pub enabled: bool,
    /// 1 to `MAX_COUNT`.
    pub number: u32,
    /// Width of a column or height of a row; `None` shares the room out evenly.
    pub size: Option<GuideLength>,
    /// Space between columns or rows.
    pub gutter: GuideLength,
}

impl GuideGroup {
    /// A group with these settings.
    pub const fn new(enabled: bool, number: u32, size: Option<GuideLength>, gutter: GuideLength) -> Self {
        GuideGroup { enabled, number, size, gutter }
    }
}

/// New Guide Layout's values: what it opens with, what it answers, and the calculation ([`lines`](Self::lines)).
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct GuideLayoutOptions {
    /// The Preset list's choice.
    pub preset: GuideLayoutPreset,
    /// Where the guides go.
    pub target: GuideTarget,
    /// The column group.
    pub columns: GuideGroup,
    /// The row group.
    pub rows: GuideGroup,
    /// The margin group's check box.
    pub margin_enabled: bool,
    /// Top, left, bottom, right.
    pub margin: [GuideLength; 4],
    /// With a fixed column width, centre the columns (and with a fixed row height the rows) between the margins
    /// instead of packing them from the start.
    pub center_columns: bool,
    /// Replaces the existing guides instead of adding to them.
    pub clear_existing: bool,
}

impl Default for GuideLayoutOptions {
    /// The factory layout: 8 columns with a 20 px gutter, rows off, no margin.
    fn default() -> Self {
        GuideLayoutOptions {
            preset: GuideLayoutPreset::Custom,
            target: GuideTarget::Document,
            columns: GuideGroup::new(true, 8, None, GuideLength::pixels(20.0)),
            rows: GuideGroup::new(false, 1, None, GuideLength::pixels(0.0)),
            margin_enabled: true,
            margin: [GuideLength::pixels(0.0); 4],
            center_columns: false,
            clear_existing: false,
        }
    }
}
