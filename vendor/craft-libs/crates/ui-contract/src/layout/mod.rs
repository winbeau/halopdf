//! The layout services: `LabelColumn`, `ColumnGroup`, the `Grid` cursor, `measure_slot` and `arrange`.

pub(crate) mod arrange;
pub(crate) mod body;
pub(crate) mod column_group;
mod label;
mod slot;

pub use arrange::Placed; /*G44*/
#[allow(dead_code, unused_imports)]/*K*/ pub use arrange::arrange; /*G44*/
pub use body::BodyLayout; /*G45*/
pub use body::CellAlign; /*G45*/
pub use body::GridFit; /*G45*/
pub use body::RowAlign; /*G45*/
pub use body::ShrinkOrder; /*G45*/
pub use body::ShrinkUnit; /*G45*/
pub use body::empty_cell; /*G45*/
pub use body::levelled_unit; /*G45*/
pub use body::plan_levels; /*G45*/
pub use body::shrink_widths; /*G45*/
pub(in crate) use column_group::ColumnGroup;
#[doc(hidden)]
pub use column_group::ambient_width;
#[doc(hidden)]
pub use column_group::report_beyond;
pub(crate) use column_group::{Columns, GLYPHS, LABELS, Reached, ambient_room};
pub(in crate) use label::control_baseline; /*G46*/
pub(in crate) use label::place_label; /*G46*/
pub(in crate) use label::record_control_baseline; /*G46*/
pub(in crate) use slot::measure_slot;

pub(crate) use crate::runtime::env::Shrink;

#[doc(hidden)]
pub use body::place_in_flow;
#[cfg(feature = "testing")]
pub(crate) use body::run_body;
pub(crate) use body::{
    BodyLine, BracketTook, HeldKind, InFlow, at_flow_start, close_first_line, close_flow_start_in, counting_fills, fill_share, fill_size,
    flow_fill_room, flow_region, flow_room, flow_start, grid_cell, held_kind, in_grid_content_column, leaf_fill_room, members_line, open_first_lines,
    place_in_cell, report_bracket_control, report_held, report_labelled, report_least, report_shrink, row_alone_room, run_body_measured, shares_y,
    shrink_cap, take_bracket, take_cell, take_in_flow, view_room,
};
