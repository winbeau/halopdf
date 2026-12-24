//! DOCX reader and writer (ECMA-376 / ISO/IEC 29500 WordprocessingML).
//!
//! [`read`] turns a `.docx` package into a [`halopdf_wordmodel::Document`]; [`fn@write`] does the
//! reverse. Both are written from the public specification. The reader is lenient (unknown
//! markup is skipped, bad numbers fall back to defaults) and bounded (zip entry sizes, total
//! decompressed size, XML depth, element counts per part and a package-wide element budget are
//! capped), so hostile input yields an error or a best-effort document, never a panic.
//!
//! ```
//! use halopdf_wordmodel::Document;
//!
//! let doc = Document::from_text("Hello\nWorld");
//! let bytes = halopdf_docx::write(&doc).unwrap();
//! let back = halopdf_docx::read(&bytes).unwrap();
//! assert_eq!(back.plain_text(halopdf_wordmodel::StoryRef::Body), doc.plain_text(halopdf_wordmodel::StoryRef::Body));
//! ```
//!
//! # What is read
//!
//! Limits: 20,000 ZIP entries (checked before the archive is indexed), 256 MiB for one part and 512 MiB for all of them
//! (entries that fail their checksum count), 256 open XML elements, 8,000,000 elements in one part, 1,024 attributes on
//! one element.
//!
//! Markup the model does not hold is kept in `Document::passthrough` and the `kept` markup, and written back as it was
//! read. Equations go through `halopdf_math::omml`. Shape fills, lines, custom geometry and colours of DrawingML are
//! partly read with this crate's own code rather than `halopdf-drawingml`'s.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
// The code came from an app whose lints allow this.
#![allow(clippy::type_complexity)]

mod bibliography;
mod chart_spec;
mod custom;
mod package;

static APPLICATION_NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Names the application written to `docProps/app.xml` (`<Application>`), for an app that
/// embeds this writer under its own name; "WordCraft" until set. Only the first call counts.
pub fn set_application_name(name: &str) {
    let _ = APPLICATION_NAME.set(name.to_owned());
}

/// The application `docProps/app.xml` names (see [`set_application_name`]).
pub fn application_name() -> &'static str {
    APPLICATION_NAME.get().map_or("WordCraft", String::as_str)
}
mod read;
mod smart_art;
#[cfg(test)]
mod test_log;
mod units;
mod write;
mod xml;

pub use bibliography::read_sources;
pub use chart_spec::chart_items;
pub use read::{AltChunk, ChunkImporter, ReadOptions, read};
pub use smart_art::smart_art_items;
pub use write::write;

/// The `a:ext` URI under a Drawing Canvas's `wpc:extLst` that holds its turn and flips as an
/// `a:xfrm` (`rot`, `flipH`, `flipV`). Neither the canvas schema nor `wp:anchor` carries a
/// transform, so this rides in the extension list Word and other readers skip.
pub(crate) const CANVAS_SPIN_EXT: &str = "urn:wordcraft:canvas-xfrm";

/// Read a package with an importer for `w:altChunk` content in formats other than
/// WordprocessingML (see [`ChunkImporter`]).
pub fn read_with(bytes: &[u8], opts: &ReadOptions) -> Result<halopdf_wordmodel::Document, DocxError> {
    read::read_package(bytes, opts.chunks)
}

/// Which kind of WordprocessingML package to write. The main part's content type differs per
/// kind, and Word refuses a file whose content type doesn't match its extension.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Flavor {
    /// `.docx`
    #[default]
    Document,
    /// `.docm`: may carry a VBA project.
    MacroDocument,
    /// `.dotx`
    Template,
    /// `.dotm`: may carry a VBA project.
    MacroTemplate,
}

impl Flavor {
    /// Content type of the main document part.
    pub fn main_content_type(self) -> &'static str {
        match self {
            Flavor::Document => "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
            Flavor::MacroDocument => "application/vnd.ms-word.document.macroEnabled.main+xml",
            Flavor::Template => "application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml",
            Flavor::MacroTemplate => "application/vnd.ms-word.template.macroEnabledTemplate.main+xml",
        }
    }

    /// Can this package hold macros?
    pub fn macros(self) -> bool {
        matches!(self, Flavor::MacroDocument | Flavor::MacroTemplate)
    }
}

/// Bound the tooltip at both file boundaries. A whole link can have many formatted runs.
fn bounded_link_tooltip(text: &str) -> Option<&str> {
    const MAX_BYTES: usize = 4096;
    text.get(..text.floor_char_boundary(MAX_BYTES)).filter(|tip| !tip.is_empty())
}

/// Errors from reading or writing a DOCX package.
#[derive(Debug, thiserror::Error, Clone, PartialEq)]
pub enum DocxError {
    /// The bytes are not a readable zip archive.
    #[error("not a valid zip package: {0}")]
    Zip(String),
    /// A required part is absent.
    #[error("missing part: {0}")]
    MissingPart(String),
    /// A part is not well-formed XML.
    #[error("malformed XML: {0}")]
    Xml(String),
    /// The input exceeds a safety limit (size, nesting, element count).
    #[error("limit exceeded: {0}")]
    Limit(String),
    /// The package is readable but isn't a WordprocessingML document.
    #[error("not a Word document: {0}")]
    NotWord(String),
    /// The retained mail-merge settings cannot be written with their original source.
    #[error("mail merge: {0}")]
    MailMerge(String),
}
