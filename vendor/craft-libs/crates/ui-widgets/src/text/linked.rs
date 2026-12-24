//! `LinkedFields`: number fields joined by a link toggle that keeps their values in proportion (width and height) or
//! equal (four sides).

#[cfg(feature = "suite")]
pub(crate) mod stories;

use crate::buttons::ToggleButton;
use crate::contract::Bind;
use crate::runtime::env::Label;
use craft_behavior::IconId;

craft_ui::words! {
    /// The words of the link toggle.
    pub struct LinkedWords {
        keep_ratio: "linkedFields.keepRatio" = "Maintain aspect ratio";
        same_values: "linkedFields.sameValues" = "Make all settings the same";
        /// A field with no caption: `{group}` is the group's label and `{n}` the field's place, counted from 1.
        field_name: template "linkedFields.fieldName" = "{group} {n}";
    }
}

/// What the link keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LinkMode {
    /// A value typed into one field scales the others by the same factor: width and height.
    #[default]
    Ratio,
    /// A value typed into one field is copied to the others: four sides, X and Y offsets.
    Equal,
}

impl LinkMode {
    /// The link toggle's tooltip and accessible name for this mode.
    pub fn label(self, words: &LinkedWords) -> Label {
        match self {
            LinkMode::Ratio => words.keep_ratio.clone(),
            LinkMode::Equal => words.same_values.clone(),
        }
    }
}

/// The chain toggle as a `ToggleButton` face: an unlinked chain while off, a linked chain while on, named by `label`
/// (`LinkMode::label`). `LinkedFields` shows it between its fields; a transform bar or form that keeps its own fields
/// shows the same toggle beside them and applies `follow_ratio` or `follow_equal` to its edits.
pub fn link_toggle<'a>(label: impl Into<Label>, linked: Bind<'a, bool>) -> ToggleButton<'a> {
    ToggleButton::new(label, linked).icon(IconId::new("unlink")).on_icon(IconId::new("link")).icon_only()
}

