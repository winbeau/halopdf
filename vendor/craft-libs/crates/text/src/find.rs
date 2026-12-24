//! [`FindMatches`] holds the matches of a document, page by page, in document order, with the current match and Acrobat's
//! rule for the first match a search shows (the first at or after the page the search started from, wrapping round).
//! [`FindOptions`] says how the text to find is read; the app searches its own text.

mod matches;
mod pattern;

pub use matches::FindMatches;
pub use pattern::FindOptions;
