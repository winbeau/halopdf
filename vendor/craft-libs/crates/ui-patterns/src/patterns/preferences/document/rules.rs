//! SettingRule: what a settings document knows about one setting beyond its type.

#[cfg(doc)]
use super::{CustomSettings, setting_label};
use crate::runtime::env::UnitKind;
use std::ops::RangeInclusive;

/// A rule's control, where the value's type alone isn't enough.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub(in crate) enum RuleKind {
    /// An integer field limited to the range.
    #[non_exhaustive]
    Int {
        /// The values the field accepts.
        range: RangeInclusive<i64>,
        /// What the number counts, shown after the field.
        unit: Option<UnitKind>,
    },
    /// A number field limited to the range.
    #[non_exhaustive]
    Float {
        /// The values the field accepts.
        range: RangeInclusive<f64>,
        /// How many decimal places the field shows.
        decimals: u8,
        /// What the number counts, shown after the field.
        unit: Option<UnitKind>,
    },
    /// A list of `(id, English label)`; labels translate under `setting.<key>.<id>`.
    Choice(Vec<(String, String)>),
    /// A `#rrggbb` string as a swatch and hex field.
    Color,
    /// The app draws it ([`CustomSettings::row`]); the window labels it.
    Custom,
    /// The app draws whole rows, labels included ([`CustomSettings::row`]).
    CustomRows,
}

