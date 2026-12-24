//! `Looks`: the app's style replacements (4.4).

use crate::style::StyleReplacements;

/// Only apps write `Looks`: a replacement for one component type's style function, keyed by its `StyleKey`.
/// Variants and token groups describe themselves and are not registered. `InstallSpec::looks` freezes it.
#[derive(Default)]
pub struct Looks {
    replacements: StyleReplacements,
}

impl From<Looks> for StyleReplacements {
    fn from(looks: Looks) -> Self {
        looks.replacements
    }
}
