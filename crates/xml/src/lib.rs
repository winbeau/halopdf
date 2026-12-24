#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
//! Bounded XML for hostile input.
//!
//! - [`parse`] and [`Options::parse`] read bytes into an owned tree of [`El`] and [`Node`], with
//!   limits on input size, nesting, node count and attributes per element ([`Limits`]).
//! - [`Options::parse_streaming`] hands repeated elements to a callback, so a large part never
//!   becomes a whole tree. [`Options::events`] is the pull reader underneath.
//! - [`Names`] chooses how names are read: as written, by local name, or rewritten to the
//!   caller's canonical prefixes by namespace URI.
//! - [`esc`], [`esc_attr`], [`El::to_xml`], [`El::to_xml_pretty`] and [`Writer`] write XML.
//!
//! No document type definition is processed, and no entity is expanded except the five
//! predefined ones (`&amp;` `&lt;` `&gt;` `&quot;` `&apos;`) and numeric character references.
//! The text the reader produces is therefore never more than three times its input.
//!
//! ```
//! let root = halopdf_xml::parse(b"<a x='1'><b>one &amp; two</b><b/></a>")?;
//! assert_eq!(root.attr_u32("x"), Some(1));
//! assert_eq!(root.child("b").map(|b| b.text().into_owned()).as_deref(), Some("one & two"));
//! assert_eq!(root.to_xml(), r#"<a x="1"><b>one &amp; two</b><b/></a>"#);
//! # Ok::<(), halopdf_xml::Error>(())
//! ```
//!
//! ```
//! use halopdf_xml::{Local, Options};
//!
//! let root = halopdf_xml::parse(b"<p:sp id='5'><p:t>one &amp; two</p:t></p:sp>").unwrap();
//! assert_eq!(root.attr_u32("id"), Some(5));
//! assert_eq!(root.child(Local("t")).map(|t| t.deep_text()).as_deref(), Some("one & two"));
//!
//! // Rows go to the callback one at a time; the tree keeps the rest.
//! let part = b"<sheetData><row r='1'/><row r='2'/></sheetData>";
//! let mut rows = 0;
//! let sheet = Options::local().parse_streaming(part, &["row"], |row| {
//!     rows += row.attr_u32("r").unwrap_or(0);
//!     Ok::<(), halopdf_xml::Error>(())
//! });
//! assert_eq!((rows, sheet.map(|s| s.children.len())), (3, Ok(0)));
//! ```
//!
//! # Reading
//!
//! [`Options`] is a plain struct; set what differs from the default. A limit exceeded is an error, never a panic and never a
//! truncated tree. `parse_streaming_partial` returns the error together with what had been read. Elements handed to a
//! streaming callback leave the node and attribute counts, so a streamed part may be of any length.
//!
//! A lenient read keeps what a damaged document had: an end tag closes the innermost open element, whatever its name; an end
//! tag with nothing open is skipped; elements still open at the end are closed; nothing after the root element is looked at; a
//! malformed attribute is skipped; bytes that are not UTF-8 become U+FFFD. A strict read makes each of those an error, and
//! also refuses repeated attribute names and text outside the root.
//!
//! Literal CR LF and CR in text and CDATA are read as LF, and literal tab, LF and CR in an attribute value as spaces;
//! character references stay. A reference to a character XML 1.0 cannot carry is an undefined entity. UTF-16 is recognised by
//! its byte-order mark, or without one by the zero bytes of its first two characters. No other encoding is read, whatever the
//! declaration names. Names are not checked on reading; the writer checks them.
//!
//! With [`Names::Canonical`], an element in a listed namespace is `prefix:local`, in an unlisted one `?:local`, and in none
//! `local`; an unprefixed attribute keeps its name. `?` cannot be part of an XML name, so the writer leaves those out.
//!
//! # The tree
//!
//! | Question | Spellings |
//! | --- | --- |
//! | Is a name matched whole or by local part? | `child("w:p")`, `child(Local("p"))`; every method that takes a name takes either |
//! | How is an attribute looked up? | `attr` (the exact name), `attr_or_plain("w:val")` (exact, else the unprefixed `val`), `attr_local("id")` (exact, else any prefix) |
//! | Does the text include descendants? | `text()` is the element's own text and CDATA, `deep_text()` adds every descendant's |
//! | Is a number read exactly? | `attr_u32`, `attr_i32`, `attr_i64`, `attr_f64` are; `value::to_i64_lossy` and its like truncate a fraction and clamp |
//!
//! Searching, `deep_text`, `node_count` and the writer do not recurse. `node_count` is what `max_nodes` counted for an
//! element: a reader of a package of many parts charges each tree it keeps to one budget and reads the next part with what
//! is left.
//!
//! # Writing
//!
//! [`esc`] escapes text, [`esc_attr`] a double-quoted attribute value; both drop characters XML 1.0 cannot carry. An element
//! or attribute whose name is not an XML name is not written, with everything inside it, so a name can never inject markup.
//!
//! Reading what `to_xml` wrote gives an equal tree. Reading a document and writing it does not keep the XML declaration, the
//! DOCTYPE and anything outside the root; quoting and spacing inside tags; how a character was written; `<a></a>` against
//! `<a/>`; comments, processing instructions and CDATA sections, unless the options keep them; and namespace declarations,
//! when names are read as `Local` or `Canonical`.

mod read;
mod tree;
pub mod value;
mod write;

pub use read::{
    AttrValueHook, Canonical, Doctype, ElementHook, Event, Events, Limits, Names, NsName, Options, Scope, UnknownEntity, XML_NS, entity, parse,
    to_utf8, unescape,
};
pub use tree::{Descendants, El, Local, Node, Pat};
pub use write::{DECL, DECL_STANDALONE, Tag, Writer, esc, esc_attr, is_name, is_xml_char, push_esc, push_esc_attr};

/// Why a document was not read.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The input is longer than [`Limits::max_input`].
    #[error("the XML is larger than {0} bytes")]
    TooLarge(usize),
    /// Elements nest deeper than [`Limits::max_depth`].
    #[error("XML elements are nested deeper than {0} levels")]
    TooDeep(usize),
    /// The tree would hold more than [`Limits::max_nodes`] nodes.
    #[error("the XML holds more than {0} nodes")]
    TooManyNodes(usize),
    /// The tree would hold more than [`Limits::max_elements`] elements.
    #[error("the XML holds more than {0} elements")]
    TooManyElements(usize),
    /// One start tag has more than [`Limits::max_attrs`] attributes.
    #[error("an XML element has more than {0} attributes")]
    TooManyAttrs(usize),
    /// The tree would hold more than [`Limits::max_attrs_total`] attributes.
    #[error("the XML holds more than {0} attributes")]
    TooManyAttrsTotal(usize),
    /// The document has a document type declaration that [`Options::doctype`] refuses.
    #[error("the XML has a document type declaration, which is not accepted")]
    Doctype,
    /// A reference to an entity that is neither predefined nor numeric, with
    /// [`UnknownEntity::Error`].
    #[error("the entity `&{name};` at byte {at} is not defined")]
    UnknownEntity { at: usize, name: String },
    /// Text that is not UTF-8, in a strict parse.
    #[error("the XML is not valid UTF-8 at byte {0}")]
    Encoding(usize),
    /// Markup that cannot be read. `at` is a byte offset into the UTF-8 text ([`to_utf8`]).
    #[error("malformed XML at byte {at}: {msg}")]
    Syntax { at: usize, msg: String },
    /// There is no root element.
    #[error("the XML has no root element")]
    NoRoot,
}

impl Error {
    /// Was a limit exceeded (as opposed to the markup being wrong)?
    pub fn is_limit(&self) -> bool {
        matches!(
            self,
            Error::TooLarge(_)
                | Error::TooDeep(_)
                | Error::TooManyNodes(_)
                | Error::TooManyElements(_)
                | Error::TooManyAttrs(_)
                | Error::TooManyAttrsTotal(_)
        )
    }
}
