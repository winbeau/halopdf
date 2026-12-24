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

pub use badge::Badge;
pub use divider::Divider;
pub use icon::Icon;
pub use inspect_overlay::InspectOverlay;
pub use kbd::{ChordWrite, Kbd};
pub use picture::{Picture, PictureSize};
pub use progress::Progress;
pub use spinner::Spinner;
pub use target_mark::TargetMark;
pub use text::{Elide, Shade, Text};
pub use words::DisplayWords;

use crate::contract::Common;
use craft_behavior::Sense;

/// The sense of a display leaf: hover when the instance has a tooltip or `label_is_tip` says its label is shown
/// as one, nothing otherwise.
fn display_sense(common: &Common, label_is_tip: bool) -> Sense {
    if common.tooltip.is_some() || (label_is_tip && !common.label.as_str().is_empty()) { Sense::HOVER } else { Sense::empty() }
}
