//! The coverage check each app runs over its shipped translations.

use std::fmt;


/// A string the UI shows: one translation, or a sample of content text.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub(in crate) struct Sample<'a> {
    /// The language tag the string belongs to.
    pub(in crate) language: &'a str,
    /// The message key, or a name for a content sample.
    pub(in crate) key: &'a str,
    /// The text to check.
    pub(in crate) text: &'a str,
}

impl<'a> Sample<'a> {
    /// The string `text` of `language`, called `key`.
    pub(in crate) fn new(language: &'a str, key: &'a str, text: &'a str) -> Self {
        Self { language, key, text }
    }
}

/// A character the stack can't draw.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub(in crate) struct Missing {
    /// Language tag of the string.
    pub(in crate) language: String,
    /// Message key, or the name of a content sample.
    pub(in crate) key: String,
    /// The string that holds the uncovered character.
    pub(in crate) text: String,
    /// A character of `text` that no face of the family has.
    pub(in crate) character: char,
}

impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}: U+{:04X} {:?} in {:?}", self.language, self.key, u32::from(self.character), self.character, self.text)
    }
}

