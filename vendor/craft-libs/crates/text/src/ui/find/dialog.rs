//! What the bar asks the app to do.

use crate::find::FindOptions;

/// A request of the find bar; the app runs it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FindRequest {
    /// Find the next match.
    #[non_exhaustive]
    FindNext {
        /// The Find what text.
        query: String,
        /// How the Find what text is read.
        options: FindOptions,
    },
    /// Replace the current match, then find the next.
    #[non_exhaustive]
    Replace {
        /// The Find what text.
        query: String,
        /// The Replace with text.
        with: String,
        /// How the Find what text is read.
        options: FindOptions,
    },
    /// Replace every match.
    #[non_exhaustive]
    ReplaceAll {
        /// The Find what text.
        query: String,
        /// The Replace with text.
        with: String,
        /// How the Find what text is read.
        options: FindOptions,
    },
    /// Word's Reading Highlight: highlight every match (`on`) or clear the highlight.
    #[non_exhaustive]
    Highlight {
        /// The Find what text.
        query: String,
        /// How the Find what text is read.
        options: FindOptions,
        /// `true` to highlight every match, `false` to clear the highlight.
        on: bool,
    },
    /// Go To: the index of the kind of place and the typed target.
    #[non_exhaustive]
    GoTo {
        /// Index into the Go To kinds.
        kind: usize,
        /// The typed target, such as a page number.
        target: String,
    },
    /// Next or Previous on an empty Go To target of a [`GoToTarget::Typed`] kind that steps.
    #[non_exhaustive]
    GoToStep {
        /// Index into the Go To kinds.
        kind: usize,
        /// `true` for Next, `false` for Previous.
        forward: bool,
    },
}

impl FindRequest {
    /// Replace the current match of `query` with `with`.
    pub fn replace(query: impl Into<String>, with: impl Into<String>, options: FindOptions) -> Self {
        FindRequest::Replace { query: query.into(), with: with.into(), options }
    }

    /// Replace every match of `query` with `with`.
    pub fn replace_all(query: impl Into<String>, with: impl Into<String>, options: FindOptions) -> Self {
        FindRequest::ReplaceAll { query: query.into(), with: with.into(), options }
    }
}
