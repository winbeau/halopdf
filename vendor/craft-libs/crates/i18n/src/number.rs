//! Reading numbers people type or paste, in any digits and with their locale's separators.

/// The marks a [`Format`] writes, as [`Format::parse`] reads them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Marks {
    /// `.` is the decimal mark and `,` grouping; else the other way round. For a format in
    /// Arabic-Indic digits, as the locale writes Latin ones.
    pub(crate) point: bool,
    /// The format's own decimal and grouping marks when they are neither `.` nor `,` (`٫`, `'`, a
    /// mark the system sets).
    decimal: Option<char>,
    group: Option<char>,
}

impl Default for Marks {
    fn default() -> Self {
        Marks { point: true, decimal: None, group: None }
    }
}

impl Marks {
    pub(crate) fn new(decimal: &str, group: &str, point: bool) -> Marks {
        let own = |s: &str| {
            let mut chars = s.chars();
            chars.next().filter(|c| !matches!(c, '.' | ',') && chars.next().is_none())
        };
        Marks { point, decimal: own(decimal), group: own(group) }
    }
}

/// Marks bidi formatting adds around numbers: LRM, RLM, ALM, embeddings, overrides and isolates.
pub(crate) fn is_bidi_mark(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{061c}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}
