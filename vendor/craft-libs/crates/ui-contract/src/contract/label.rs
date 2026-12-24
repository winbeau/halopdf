//! The label step (B2, 16.3): a side label's placement, label scope, scrub, double-click reset and reset dot. A
//! container with `ContainerProps.label` runs it in its body step and `PaintUi::labelled` runs it for one leaf
//! child, so the two line up and behave alike.

pub(in crate) use crate::runtime::access::scope::FieldLabelRole;

pub(crate) mod leaf;
mod place;
mod props;
mod step;

#[doc(hidden)]
pub use leaf::colon_of;
pub(crate) use place::{control_after, label_gap};
pub(crate) use props::inside;
pub(in crate) use props::CellWidth; /*G37*/
pub use props::FieldLayout; /*G37*/
pub use props::GlyphLabel; /*G37*/
pub use props::InsideLabel; /*G37*/
pub use props::LabelKind; /*G37*/
pub use props::LabelScheme; /*G37*/
pub use props::Scrub; /*G37*/
pub use props::SideLabel; /*G37*/
pub use step::reserve_caption;
pub(crate) use step::{LabelIn, LeafLabel, Trailing, flow_leaf, in_column, leaf, leaf_under, report_after_reach, run, show_leaf_in_flow};
