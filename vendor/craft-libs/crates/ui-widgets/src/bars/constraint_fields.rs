//! `ConstraintFields`: the Style, Width, swap and Height cells of a marquee's options bar. A pattern over the
//! children of a `Bar` with `BarKind::Options`.

use crate::contract::{Bind, Entry, Outcome, Props as _, Show as _, ShowContainer as _};
use crate::runtime::env::UnitKind;
use craft_behavior::PixelSize;
use craft_behavior::geometry::Constraint;

/// The unit of the Fixed Size fields and what converts it.
#[derive(Clone, Copy)]
struct SizeUnits<'a> {
    unit: UnitKind,
    units: &'a [Entry<UnitKind>],
    pixels_per_inch: f64,
    document: PixelSize,
}

/// The Style, Width, swap and Height cells of an options `Bar` that read and write a marquee's [`Constraint`]
/// (Photoshop's Rectangular Marquee bar, the Slice tool's).
///
/// - Cells, in the bar's reading order: "Style:" with a `Select` of Normal, Fixed Ratio and Fixed Size; "Width:"
///   with a number field; a swap icon button; "Height:" with a number field. Each caption scrubs its field.
/// - Normal ([`Constraint::Free`]): Width, swap and Height are greyed and show 1 and 1. Fixed Ratio
///   ([`Constraint::Ratio`]): plain numbers in [`RATIO_RANGE`](Self::RATIO_RANGE). Fixed Size ([`Constraint::Size`],
///   pixels): lengths in the [size unit](Self::size_units) (pixels by default), typed text may carry another
///   unit's spelling (`2in`), a secondary click opens the units menu, values stay in 1..=[`SIZE_MAX`](Self::SIZE_MAX)
///   pixels, and leaving a field that shows a rounded value is no change.
/// - Picking a style resets the numbers (Fixed Ratio 1 : 1, Fixed Size 64 × 64 px). The swap button exchanges Width
///   and Height.
/// - `enabled(false)` greys every cell (Photoshop greys them for the Single Row and Single Column
///   Marquee).
/// - Keyboard: each cell is its own Tab stop in the bar's order; right to left the cells follow the bar's reading
///   order and Width stays before Height.
#[must_use = "show the cells with `show`"]
#[derive(crate::contract::Pattern)]
pub struct ConstraintFields<'a> {
    constraint: Bind<'a, Constraint>,
    size_units: Option<SizeUnits<'a>>,
    enabled: bool,
}

impl<'a> ConstraintFields<'a> {
    /// The cells over the host's `constraint`.
    pub(in crate) fn new(constraint: Bind<'a, Constraint>) -> Self {
        ConstraintFields { constraint, size_units: None, enabled: true }
    }

    /// Shows Fixed Size in `unit`, with `units` in the units menu (the host's ruler units), converting through the
    /// document's resolution `pixels_per_inch` and, for a percentage, its width and height `document`. Without it
    /// Fixed Size is in pixels with no menu.
    pub(in crate) fn size_units(mut self, unit: UnitKind, units: &'a [Entry<UnitKind>], pixels_per_inch: f64, document: PixelSize) -> Self {
        self.size_units = Some(SizeUnits { unit, units, pixels_per_inch, document });
        self
    }
}
