//! The contrast sweep over every appearance of a theme, shared by the `craft-theme` CLI and the
//! Theme workspace's Problems panel.

use crate::{AppId, Appearance, ContrastCheck};

/// The resolve warnings of one appearance of a theme, for the theme itself or one of its apps.
#[derive(Clone, Debug)]
pub(in crate) struct AppearanceReport {
    /// The app the sweep resolved for; `None` for the theme itself.
    pub(in crate) app: Option<AppId>,
    /// Text size is the default and reduced motion is off.
    pub(in crate) appearance: Appearance,
    /// The contrast checks that failed in this appearance.
    pub(in crate) warnings: Vec<ContrastCheck>,
}

/// [`AppearanceReport`]s in sweep order: the theme itself, then each app; within each, modes the
/// theme has, then contrast (standard, high), then size (compact, comfortable).
#[derive(Clone, Debug, Default)]
pub(in crate) struct ContrastReport {
    /// One report per appearance, in sweep order.
    pub(in crate) appearances: Vec<AppearanceReport>,
}

impl ContrastReport {
    /// Iterates over the appearances in sweep order.
    pub(in crate) fn iter(&self) -> std::slice::Iter<'_, AppearanceReport> {
        self.appearances.iter()
    }

}

impl<'a> IntoIterator for &'a ContrastReport {
    type Item = &'a AppearanceReport;
    type IntoIter = std::slice::Iter<'a, AppearanceReport>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

