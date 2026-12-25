//! The link toggle between number fields that keep their values in proportion (width and height) or equal (four sides).

use crate::buttons::ToggleButton;
use crate::contract::Bind;
use crate::runtime::env::Label;
use halopdf_behavior::IconId;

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

/// The chain toggle as a `ToggleButton` face: an unlinked chain while off, a linked chain while on, named by `label`.
pub fn link_toggle<'a>(label: impl Into<Label>, linked: Bind<'a, bool>) -> ToggleButton<'a> {
    ToggleButton::new(label, linked).icon(IconId::new("unlink")).on_icon(IconId::new("link")).icon_only()
}
