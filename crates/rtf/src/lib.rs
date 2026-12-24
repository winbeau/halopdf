#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
//! Rich Text Format.
//!
//! Three layers, each usable alone:
//!
//! - [`Tokens`]: the tokens of a file (groups, control words, `\'hh`, text runs, `\bin` data).
//! - [`TextDecoder`] and [`codepage`]: text in the file's code pages, `\uN` with its fallback
//!   characters and surrogate pairs. [`esc`] goes the other way. [`dttm_to_iso`] and
//!   [`iso_to_dttm`] are RTF's two date forms.
//! - [`read`] and [`fn@write`]: a file to and from a small neutral model ([`Document`]):
//!   paragraphs with outline level, alignment, indents and spacing, runs with bold, italic,
//!   underline, strikethrough, superscript and subscript, size, colour and font, and tables.
//!
//! A reader that keeps more than the model holds (styles, lists, fields, notes, pictures) is
//! built on the first two layers.
//!
//! ```
//! use halopdf_rtf::{Block, read, write};
//!
//! let doc = read(br"{\rtf1\ansi\pard\outlinelevel0 Caf\'e9 {\b \u8364?5}\par}")?;
//! let Some(Block::Para(p)) = doc.blocks.first() else { return Ok(()) };
//! assert_eq!((p.text().as_str(), p.outline_level), ("Café €5", Some(0)));
//! assert!(p.runs[1].fmt.bold);
//! assert_eq!(read(write(&doc, "Helvetica").as_bytes())?, doc);
//! # Ok::<(), halopdf_rtf::NotRtf>(())
//! ```
//!
//! ```
//! use halopdf_rtf::{Block, CharFmt, Document, Para, Run, read, write};
//!
//! let bold = CharFmt { bold: true, ..CharFmt::default() };
//! let doc = Document {
//!     blocks: vec![Block::Para(Para {
//!         runs: vec![Run { text: "Plan {Q3} ".into(), fmt: bold }, Run { text: "café 😀".into(), fmt: CharFmt::default() }],
//!         outline_level: Some(0),
//!         ..Para::default()
//!     })],
//!     pictures_left_out: 0,
//! };
//! let rtf = write(&doc, "Liberation Sans");
//! assert!(rtf.contains(r"\outlinelevel0 {\b Plan \{Q3\} }caf\u233?"));
//! assert_eq!(read(rtf.as_bytes()).unwrap(), doc);
//! ```
//!
//! # Text
//!
//! - 8-bit text is in the current font's code page (`\fcharset`, `\cpg`), else the default font's (`\deff`), else the
//!   document's (`\ansicpg`, `\mac`, `\pc`, `\pca`), else Windows-1252. The multibyte pages stream through one decoder, so
//!   a lead byte and its trail byte decode together whatever falls between them. Raw bytes above 0x7F are text in the code
//!   page, as `\'hh` is; they are not read as UTF-8.
//! - `\uN` is one UTF-16 code unit, taken modulo 65,536. A high surrogate pairs only with a low surrogate in the very next
//!   `\u`. The `\ucN` characters after a `\u` are its fallback and are skipped: a text byte, a `\'hh`, a control word and
//!   a control symbol each count as one, a following `\u` does not, and the skipping ends with the group.
//! - `\'` without two hex digits is dropped with the hex digits it has; a `}` or `\` after it keeps its meaning. A control
//!   word is at most 32 letters and a parameter at most 10 digits; a parameter outside `i32` is clamped.
//!
//! # The small model
//!
//! In [`Run::text`], a tab is `\t`, and [`LINE_BREAK`], [`PAGE_BREAK`] and [`COLUMN_BREAK`] are `\line`, `\page` and
//! `\column`. Lengths are in twips and sizes in half-points, as the file has them.
//!
//! [`read`] leaves out headers, footers, footnotes, comments, field instructions (a field's result is kept), list labels, the
//! stylesheet, pictures and objects (counted), and every destination marked `\*`. Paragraph properties end with their group,
//! as character properties do. A trailing `\par` does not leave an empty last paragraph; empty paragraphs elsewhere are kept.
//! The reader does not recurse, and what it returns is never larger than a small multiple of the file. Groups past
//! [`MAX_GROUPS`] are read in the state of the group around them; fonts and colours past [`MAX_FONTS`], [`MAX_FONT_NAME`] and
//! [`MAX_COLORS`] are not kept.
//!
//! # The word model
//!
//! [`doc`] reads RTF into `halopdf_wordmodel::Document` and writes it back, through `halopdf_flow`: styles, lists, fields,
//! bookmarks, pictures (PNG, JPEG, metafiles; other formats re-encoded as PNG within a bounded decode), tables, notes,
//! comments, tracked changes, sections, headers and footers. Its limits: 512 nested groups, 64 MiB a picture, 5,000 notes of
//! 500 blocks each, 10,000 sections, 10,000 revision authors and 4,096 fonts. It keeps its own tokenizing loop, which has
//! rules [`Tokens`] does not.

pub mod codepage;
mod date;
pub mod doc;
mod lex;
mod model;
mod read;
mod text;
mod write;

pub use date::{dttm_to_iso, iso_to_dttm};
pub use lex::{Token, Tokens, is_rtf};
pub use model::{Align, Block, COLUMN_BREAK, Cell, CharFmt, Document, LINE_BREAK, PAGE_BREAK, Para, Run, Table, VertAlign};
pub use read::{MAX_COLORS, MAX_FONT_NAME, MAX_FONTS, MAX_GROUPS, NotRtf, read};
pub use text::TextDecoder;
pub use write::{esc, esc_font, push_esc, write};
