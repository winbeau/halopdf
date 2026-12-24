//! The pure model of the size dialogs: a pixel size, the linked width, height and resolution fields of Image Size and
//! Canvas Size, and the two size rules of the export dialogs. It reads no egui and draws nothing; the dialogs show
//! `LinkedSize` through `UnitSelect` rows, one per field.

use crate::runtime::env::{ColumnSize, UnitKind};
use craft_behavior::PixelSize;

/// The resolution of a document whose dialog names none, in pixels per inch.
const DEFAULT_RESOLUTION: f64 = 72.0;

/// Which side of the size a field edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Width,
    Height,
}

/// A value typed in a width or height field, with the state it produced.
#[derive(Clone, Debug, PartialEq)]
struct Typed {
    side: Side,
    value: f64,
    unit: UnitKind,
    relative: bool,
    size: PixelSize,
    ppi: f64,
}

/// The width, height and resolution of Image Size, Canvas Size, export and Save for Web, linked so that a change in
/// one field changes the others the way Photoshop's dialog does.
///
/// A dialog shows each field as a `UnitSelect` over the value `width()`, `height()` or `resolution()` returns and
/// the unit `unit()` or `resolution_unit()` returns. A value the user commits goes to `set_width`, `set_height` or
/// `set_resolution`, and a unit the user picks goes to `set_unit` or `set_resolution_unit`; the model converts, so
/// the field always shows the pixel size in its unit. Percent is relative to the opening size. With the lock on, a
/// side scales the other by the opening ratio. A value typed in a physical unit shows back exactly while the pixel
/// size it made stands (72.27 pt at 72 ppi is 72 pixels and still reads 72.27 pt).
#[derive(Clone, Debug, PartialEq)]
pub struct LinkedSize {
    original: PixelSize,
    original_ppi: f64,
    current: PixelSize,
    ppi: f64,
    unit: UnitKind,
    resolution_unit: UnitKind,
    lock: bool,
    resampling: bool,
    relative: bool,
    chain: bool,
    points_per_inch: f64,
    /// The document's column size, which makes Columns a width unit; `None` offers no Columns.
    columns: Option<ColumnSize>,
    /// Whether the width shows Columns while the height keeps `unit`. Only ever on with `columns` set.
    width_in_columns: bool,
    typed: Option<Typed>,
}

impl LinkedSize {
    /// Fields for a document of size `original` at 72 ppi, in pixels and pixels per inch, locked, resampling and
    /// absolute, with the chain drawn.
    pub fn new(original: PixelSize) -> Self {
        LinkedSize {
            original,
            original_ppi: DEFAULT_RESOLUTION,
            current: original,
            ppi: DEFAULT_RESOLUTION,
            unit: UnitKind::Pixels,
            resolution_unit: UnitKind::PixelsPerInch,
            lock: true,
            resampling: true,
            relative: false,
            chain: true,
            points_per_inch: UnitKind::POINTS_PER_INCH,
            columns: None,
            width_in_columns: false,
            typed: None,
        }
    }

    /// Whether the dialog draws the chain that links width and height. Off, the sides never scale together
    /// (Canvas Size).
    pub fn chain(mut self, chain: bool) -> Self {
        self.chain = chain;
        self
    }
}
