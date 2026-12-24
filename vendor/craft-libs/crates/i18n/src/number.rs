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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Digits, Region};

    /// A lone mark that can't be grouping is the decimal mark; one that can stays grouping.
    #[test]
    fn lone_marks() {
        for (text, locale, want) in [
            ("1.5", "de", 1.5),
            ("0.250", "de", 0.25),
            ("1234.5", "de", 1234.5),
            (".5", "de", 0.5),
            ("-12.34", "ru", -12.34),
            ("1.234", "de", 1234.0),
            ("1.234.567", "de", 1_234_567.0),
            ("1,5", "en", 1.5),
            ("0,5", "en", 0.5),
            ("12,34", "en", 12.34),
            ("1234,567", "en", 1234.567),
            ("1,234", "en", 1234.0),
            ("12,345", "en", 12345.0),
        ] {
            assert_eq!(parse_number(text, locale), Ok(want), "{text:?} in {locale}");
        }
    }

    /// What a format writes reads back, in its digits and with its separators, the system's
    /// included.
    #[test]
    fn reads_what_format_writes() {
        let mut formats: Vec<Format> = ["en", "de", "de-CH", "fr", "hi", "ar-EG", "fa", "bn-BD", "ar-MA", "en-PL", "nb", "pt-PT", "sv"]
            .iter()
            .flat_map(|t| [Format::from_tag(t), Format::new(&Region::from_tag(t), Digits::Latin)])
            .collect();
        for (tag, decimal, grouping) in [
            ("en-US", Some(','), None),
            ("en-US", Some('.'), Some(Some('\u{a0}'))),
            ("en-US", None, Some(None)),
            ("en-US", Some('·'), Some(Some('_'))),
            ("de-DE", Some('·'), None),
        ] {
            let mut region = Region::from_tag(tag);
            region.decimal = decimal;
            region.grouping = grouping;
            formats.push(Format::new(&region, Digits::Locale));
        }
        // Windows sets both marks: a decimal comma the user picks arrives beside a grouping comma.
        let reg = |pairs: &'static [(&'static str, &'static str)]| move |n: &str| pairs.iter().find(|(k, _)| *k == n).map(|(_, v)| v.to_string());
        let windows = crate::region::from_windows(reg(&[("LocaleName", "en-US"), ("sDecimal", ","), ("sThousand", ",")]), || None);
        formats.push(Format::new(&windows, Digits::Locale));
        formats.push(Format::new(&Region::from_tag("ar-EG-u-nu-latn"), Digits::Locale));
        formats.push(Format::new(&Region::from_tag("C"), Digits::Locale));
        for f in &formats {
            for value in [0.0, 1.5, -1234.25, 1_234_567.89, 12.0, 1234.0] {
                let text = f.number(value, 2);
                assert_eq!(f.parse(&text), Ok(value), "{text:?} ({f:?})");
            }
            let text = f.integer(1_234_567);
            assert_eq!(f.parse(&text), Ok(1_234_567.0), "{text:?}");
        }
    }
}
