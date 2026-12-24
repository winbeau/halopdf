//! SettingsDraft: the draft values by dotted key.

#[cfg(doc)]
use super::{CustomSettings, SettingRule};

/// The draft values by dotted key, for custom rows and pages.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SettingsDraft {
    pub(super) table: toml::Table,
}
