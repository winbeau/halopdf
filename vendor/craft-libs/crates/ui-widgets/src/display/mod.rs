//! Display and status components: `Badge`, `Kbd`, `Progress`, `Spinner`, `TargetMark`, `Text`, `Icon`, `Picture` and `Divider`.
//!
//! None of them takes input or a Tab stop. A tooltip, or a label no text paints, gives the root a hover sense so the
//! tooltip can show.

pub(crate) mod badge;
pub(crate) mod divider;
pub(crate) mod icon;
pub(crate) mod inspect_overlay;
pub(crate) mod kbd;
pub(crate) mod picture;
pub(crate) mod progress;
pub(crate) mod spinner;
pub(crate) mod target_mark;
pub(crate) mod text;
mod words;

pub use badge::Badge; /*G75*/
pub(in crate) use badge::BadgeStyle; /*G75*/
pub use divider::Divider; /*G76*/
pub(in crate) use divider::DividerStyle; /*G76*/
pub use icon::Icon; /*G77*/
pub(in crate) use icon::IconStyle; /*G77*/
pub(in crate) use inspect_overlay::InspectLayers; /*G78*/
pub use inspect_overlay::InspectOverlay; /*G78*/
pub(in crate) use inspect_overlay::InspectOverlayStyle; /*G78*/
pub use kbd::ChordWrite; /*G79*/
pub use kbd::Kbd; /*G79*/
pub(in crate) use kbd::KbdStyle; /*G79*/
pub use picture::Picture; /*G80*/
pub use picture::PictureSize; /*G80*/
pub(in crate) use picture::PictureStyle; /*G80*/
pub use progress::Progress; /*G81*/
pub(in crate) use progress::ProgressStyle; /*G81*/
pub use spinner::Spinner; /*G82*/
pub(in crate) use spinner::SpinnerSize; /*G82*/
pub(in crate) use spinner::SpinnerStyle; /*G82*/
pub use target_mark::TargetMark; /*G83*/
pub(in crate) use target_mark::TargetMarkStyle; /*G83*/
pub use text::Elide; /*G84*/
pub use text::Shade; /*G84*/
pub use text::Text; /*G84*/
pub(in crate) use text::TextStyle; /*G84*/
pub use words::DisplayWords;

use crate::contract::Common;
use craft_behavior::Sense;

/// The sense of a display leaf: hover when the instance has a tooltip or `label_is_tip` says its label is shown
/// as one, nothing otherwise.
fn display_sense(common: &Common, label_is_tip: bool) -> Sense {
    if common.tooltip.is_some() || (label_is_tip && !common.label.as_str().is_empty()) { Sense::HOVER } else { Sense::empty() }
}
