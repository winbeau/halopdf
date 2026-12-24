//! `NewGuideDialog`: View > Guides > New Guide and Edit Selected Guides.

use super::layout::GuideUnits;
use crate::runtime::requests::HostAnswer;

use crate::canvas_data::{Guide, GuideColor, GuideKey};

use crate::contract::{Bind, SaveKey};

use crate::dialog::StackDialog;

use crate::runtime::env::Label;

use craft_behavior::Axis;

use craft_theme::Rgba;

/// The values of New Guide.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct NewGuideValues {
    /// The axis the guide runs along: `Axis::X` for a horizontal guide.
    pub along: Axis,
    /// The position in document pixels.
    pub position_px: f64,
    /// The guide's colour.
    pub color: GuideColor,
}

impl NewGuideValues {
    /// A guide running `along` at `position_px` in `color`.
    pub fn new(along: Axis, position_px: f64, color: GuideColor) -> Self {
        NewGuideValues { along, position_px, color }
    }
}

impl Default for NewGuideValues {
    /// A horizontal guide at 0 in Cyan.
    fn default() -> Self {
        NewGuideValues::new(Axis::X, 0.0, GuideColor::default())
    }
}

/// New Guide, and Edit Selected Guides when it edits a guide: an orientation, a position with a unit and a colour.
///
/// - Keys: Tab walks the fields, Enter is OK, Escape cancels. Holding Alt turns Cancel into Reset, which restores the
///   values from when the dialog opened and keeps the dialog open. The Position field has the focus when the dialog
///   opens.
/// - Position: a number field in the ruler unit over the document's width (vertical guides) or height (horizontal),
///   so "50%", "2 cm" and "12 pt" work; text that is not a length is refused with the field's message.
/// - Colour: Photoshop's nine colours or Custom, which asks the host for a colour (`requests`); the host's answers
///   come back through [`answers`](NewGuideDialog::answers), and a cancelled pick leaves the colour as it was.
/// - Edit: the values start as [`NewGuideValues::of_guide`] whatever the binding held; the edited guide keeps its
///   other settings, and a guide with no colour of its own keeps using the app's preference unless the colour is
///   changed here.
/// - Values: the `values` binding holds them; the app keeps the last guide's for the next open.
#[must_use = "show the dialog with `show`"]
#[derive(crate::contract::Pattern, crate::contract::Props)]
pub struct NewGuideDialog<'a> {
    units: GuideUnits,
    values: Bind<'a, NewGuideValues>,
    edit: Option<(Guide, Rgba)>,
    /// The key of the guide a new guide makes.
    #[prop]
    key: GuideKey,
    /// The app's message when it refused the position: shown above the fields.
    #[prop]
    error: Option<Label>,
    /// The host's answers to earlier requests.
    #[prop]
    answers: Vec<HostAnswer>,
    /// Binds the open state to `open`.
    #[prop(name = "opened")]
    open: Option<Bind<'a, bool>>,
    /// Remembers a new guide's values under `key`: the remembered values replace the opening ones, and OK stores the
    /// confirmed ones for the next open. Edit Selected Guides neither recalls nor stores.
    #[prop]
    remember: Option<SaveKey>,
    /// Whether the values already start from the remembered ones, so the first pass recalls nothing: a hosted
    /// dialog recalls before any pass, and automation may have set a field since.
    recalled: bool,
}
