//! The colour widgets.
//!
//! - The picker: [`ColorPickerDialog`], its body [`ColorPicker`], also in a popover, with the [`ColorArea`], the
//!   [`ColorStrip`], the [`CompareSwatch`] and the [`ColorWarning`]s it is made of.
//! - The palette: [`SwatchPalette`].
//!
//! Colour edits are values of a colour model ([`ModelValues`](halopdf_theme::ModelValues)) or of [`PickedColor`], and
//! report through the edit lifecycle of the contract.

pub(crate) mod area;
mod channels;
pub(crate) mod compare;
pub(crate) mod palette;
pub(crate) mod picker;
pub(crate) mod picker_dialog;
pub(crate) mod popover;
pub(crate) mod strip;
/// The stories and trials this crate registers for the integration binary.
#[cfg(feature = "screen-testing")]
pub mod testing;
pub(crate) mod warning;

pub use crate::AreaMode;
pub use area::{AreaShape, ColorArea};
pub use compare::CompareSwatch;
pub use palette::{SwatchPalette, SwatchPaletteOutput};
pub use picker::{ColorPicker, ColorPickerLayout, ColorPickerOutput, PickedColor, ScreenPickGesture};
pub use picker_dialog::{ColorPickerDialog, ColorPickerDialogLayout, ColorPickerResult, ColorPickerTab};
pub use popover::ColorPopover;
pub use strip::ColorStrip;
pub use warning::{ColorWarning, ColorWarningArrangement, ColorWarningChip};
