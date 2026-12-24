//! How the text to find is read.

/// How the Find what text is read. The default is a plain search ignoring case.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FindOptions {
    #[allow(missing_docs)]
    pub match_case: bool,
    /// Whole words only: a match starts and ends at a word boundary.
    pub whole_word: bool,
    /// Match prefix: a match starts at a word's start.
    pub prefix: bool,
    /// Match suffix: a match ends at a word's end.
    pub suffix: bool,
    /// Ignore punctuation characters between the letters of the text found.
    pub ignore_punctuation: bool,
    /// Ignore white-space characters between the letters of the text found.
    pub ignore_space: bool,
    /// Word's Use wildcards. Wildcards always match case and turn off the five options above, as
    /// Word greys them out.
    pub wildcards: bool,
    /// A regular expression (WordCraft's own option; wins over `wildcards`).
    pub regex: bool,
    /// Take the text literally: no `^` codes (Acrobat and PowerPoint, which have none).
    pub literal: bool,
}
