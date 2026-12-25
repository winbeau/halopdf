//! The text interface on halopdf-ui (feature `ui`):
//!
//! - [`editor`]: [`TextEditor`](editor::TextEditor), the text editor on a canvas, over a
//!   [`TextEditorHost`](editor::TextEditorHost) the app implements for its text and layout.
//!   The marked text of an input method is written into the app's text so it lays out like typed text.
//! - [`character`]: the values and the edits of the font and paragraph controls.
//! - `find` (with the `find` feature): the find bar.

pub mod character;
pub mod editor;
#[cfg(feature = "find")]
pub mod find;
