//! View > Guides > New Guide, Edit Selected Guides and New Guide Layout: [`NewGuideDialog`] and [`GuideLayoutDialog`]
//! on `FormDialog`, and their `DialogHost` forms.
//!
//! Positions and sizes are lengths: the fields open in the ruler unit ("0 cm") and take any unit Photoshop's fields
//! take ("50%", "2.5 cm", "1in", "12 pt", "3 pc", "100 px"); a bare number is in the ruler unit. Percent is of the
//! target's width for vertical guides, column widths and the left and right margins, and of its height for the rest.
//! [`GuideLayoutOptions::lines`] is the layout calculation, so the dialog's live preview and the app's command make
//! the same `canvas::Guide`s.

mod layout;
pub(crate) mod new_guide;

pub use layout::{GuideLayoutOptions, GuideRect, GuideUnits};

use crate::runtime::requests::HostAnswer;

use crate::canvas_data::{Guide, GuideColor};

use crate::contract::Bind;

/// The values of New Guide Layout.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct GuideLayoutValues {
    /// The layout's settings.
    pub options: GuideLayoutOptions,
    /// The guides' colour.
    pub color: GuideColor,
}

impl GuideLayoutValues {
    /// The values for `options` and `color`.
    pub fn new(options: GuideLayoutOptions, color: GuideColor) -> Self {
        GuideLayoutValues { options, color }
    }
}

impl Default for GuideLayoutValues {
    fn default() -> Self {
        GuideLayoutValues::new(GuideLayoutOptions::default(), GuideColor::default())
    }
}

/// New Guide Layout, Photoshop's dialog: Preset and Target lists, Color, the Columns and Rows groups (each a check
/// box with Number, Width or Height, and Gutter), the Margin group (a check box and Top, Left, Bottom, Right), Center
/// Columns and Clear Existing Guides; beside them a column of OK and Cancel with Preview under it.
///
/// - Keys: Tab walks the fields, Enter is OK when the layout is valid, Escape cancels. Holding Alt turns Cancel
///   into Reset, which restores the values from when the dialog opened and keeps the dialog open.
/// - Fields: every length takes any unit and shows the ruler unit; Width and Height left empty mean automatic size.
///   Typing in a layout field turns the preset to Custom; changing target, colour or Preview does not. A group whose
///   box is off greys its fields and keeps their values.
/// - Preview: while Preview is on and the layout is valid, [`GuideLayoutOutput::preview`] is the set the app draws.
///   An invalid layout disables OK and shows the reason under the fields.
/// - Colour: Custom asks the host for a colour (`requests`); the host's answers come back through
///   [`answers`](GuideLayoutDialog::answers).
/// - Values: the `values` binding holds them; the app keeps them for the next open.
#[must_use = "show the dialog with `show`"]
#[derive(crate::contract::Pattern, crate::contract::Props)]
pub struct GuideLayoutDialog<'a> {
    units: GuideUnits,
    document: GuideRect,
    values: Bind<'a, GuideLayoutValues>,
    /// The selected artboards the Target list offers.
    #[prop]
    artboards: Vec<GuideRect>,
    /// The guides the document has; the layout is added to them.
    #[prop]
    existing: Vec<Guide>,
    /// The key of the first guide the layout makes.
    #[prop]
    first_key: u64,
    /// The host's answers to earlier requests.
    #[prop]
    answers: Vec<HostAnswer>,
    /// Binds the open state to `open`.
    #[prop(name = "opened")]
    open: Option<Bind<'a, bool>>,
    /// Binds the Preview check box to `preview`; without it every open starts with Preview on.
    #[prop]
    preview: Option<Bind<'a, bool>>,
}
