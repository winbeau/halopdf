//! Crate-private logic the trials check without a frame: the geometry of a row, the order of footer buttons, the
//! reorder arithmetic and the submenu pointer triangle.

use crate::list::ListRow;
pub use crate::list::row::RowPlacement;
use crate::sections::DialogRole;
use egui::{Pos2, Rect};

/// Where the parts of `row` lie in a rect of `width`, under fixed sizes.
pub fn place_row(row: &ListRow<'_>, width: f32, rtl: bool) -> RowPlacement {
    crate::list::row::placement_under_fixed_sizes(row, width, rtl)
}

/// The indent steps of `row`.
pub fn row_indent_steps(row: &ListRow<'_>) -> usize {
    crate::list::row::indent_steps(row)
}

/// The indexes of `roles` in display order.
pub fn footer_order(roles: &[DialogRole], windows: bool) -> Vec<usize> {
    crate::sections::footer::display_order(roles, windows, false)
}

/// Whether the pointer at `now`, having come from `from`, heads for `submenu`.
pub fn pointer_heads_toward(from: Pos2, now: Pos2, submenu: Rect) -> bool {
    crate::menu::level::heads_toward(from, now, submenu)
}
