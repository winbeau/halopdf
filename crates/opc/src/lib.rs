#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
//! Open Packaging Conventions (ECMA-376 Part 2): the ZIP container that DOCX, XLSX and PPTX
//! files share.
//!
//! - [`Package`] inflates every part up front, within [`Limits`]. [`LazyPackage`] indexes the
//!   archive and inflates a part when it is asked for, against a running total.
//! - [`Rels`] and [`ContentTypes`] read `_rels/*.rels` and `[Content_Types].xml`.
//! - [`resolve`], [`relative`], [`rels_path`] and the other part-name functions.
//! - [`PackageOut`], [`RelsOut`] and [`ZipOut`] write a package.
//! - [`check_entry_count`] refuses an archive that declares too many entries before the `zip`
//!   crate indexes them. Both readers call it.
//!
//! The limits have no defaults: each format keeps its own numbers.
//!
//! ```
//! use halopdf_opc::{Limits, Package, PackageOut, RelsOut};
//!
//! let mut out = PackageOut::default();
//! out.xml_part("word/document.xml", "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml", b"<w:document/>".to_vec());
//! let mut rels = RelsOut::default();
//! rels.add("officeDocument", "word/document.xml", false);
//! out.rels("", &rels);
//! let bytes = out.finish()?;
//!
//! let pkg = Package::open(&bytes, &Limits::new(1000, 1 << 20, 1 << 22))?;
//! let main = pkg.rels("").first("officeDocument").map(|r| r.target.clone());
//! assert_eq!(main.as_deref(), Some("word/document.xml"));
//! assert!(pkg.content_types().of("word/document.xml").is_some_and(|t| t.ends_with("main+xml")));
//! # Ok::<(), halopdf_opc::Error>(())
//! ```
//!
//! ```
//! use halopdf_opc::{Limits, Package, PackageOut, RelsOut};
//!
//! let mut out = PackageOut::default();
//! out.xml_part("xl/workbook.xml", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml", b"<workbook/>".to_vec());
//! out.binary("xl/media/image1.png", "image/png", vec![0x89, b'P', b'N', b'G']);
//! let mut rels = RelsOut::default();
//! rels.add("officeDocument", "xl/workbook.xml", false);
//! out.rels("", &rels);
//! let bytes = out.finish().unwrap();
//!
//! let limits = Limits::new(10_000, 64 << 20, 256 << 20);
//! let pkg = Package::open(&bytes, &limits).unwrap();
//! let main = pkg.rels("").first("officeDocument").map(|r| r.target.clone()).unwrap();
//! assert_eq!(main, "xl/workbook.xml");
//! assert_eq!(pkg.content_types().of("xl/media/image1.png"), Some("image/png"));
//! assert!(pkg.get("XL/Workbook.xml").is_some());
//! ```
//!
//! # Reading
//!
//! | | [`Package`] | [`LazyPackage`] |
//! | --- | --- | --- |
//! | Inflates | every part, in `open` | a part when `read` asks for it |
//! | Borrows the file's bytes | no | yes |
//! | A part over a limit | refuses the package, or is left out (`Limits::oversized`) | is that read's error |
//! | A damaged entry | left out with a logged warning | is that read's error, and ends the budget (`read_optional_limited`: costs only its own allowance) |
//!
//! Both look parts up without regard to case, leading `/` or `\` for `/`. When entries differ only in case, they are one
//! part: the spelling a relationship names is kept, else the first in byte order.
//!
//! | Limit | Checked | Error |
//! | --- | --- | --- |
//! | `max_entries` | from the end records, before `zip` indexes the entries, and again on the count `zip` found | `TooManyEntries`, `TooManyEndRecords` |
//! | `max_part` | on the declared size, then on what is inflated (a read stops one byte past it) | `PartTooLarge` |
//! | `max_total` | on the bytes kept | `PackageTooLarge` |
//! | `max_work` | on the bytes inflated, kept or not: an entry inflates in full before its checksum is compared, so entries that fail it would otherwise be free | `PackageTooLarge` |
//!
//! [`Limits::new`] sets `max_work` to `max_total` and refuses oversized parts. At most 16 MiB is reserved for a part before
//! its bytes arrive, whatever size it declares.
//!
//! A relationship's type is matched by its full URI or by its last segment, so `first("image")` finds the transitional and
//! the strict spelling ([`type_is`]). The first relationship of a repeated id wins. A target is looked up as written, then
//! with `%hh` escapes decoded. [`resolve`] drops a fragment and cannot climb out of the package. A missing or unreadable
//! relationships or content types part reads as empty, with a logged warning for an unreadable one.
//!
//! # Writing
//!
//! [`PackageOut::finish`] writes `[Content_Types].xml` first and leaves out a second part under a name already written.
//! [`RelsOut::add`] reuses the relationship already made for a type, target and mode; `add_new` never does. Output is
//! deterministic: deflate level 6, one fixed timestamp. Names with an already-compressed extension are stored
//! ([`compression_for`]).

mod name;
mod read;
mod rels;
mod write;

#[cfg(any(test, feature = "test-support"))]
pub use halopdf_zip::zip64_entry_count_sample;

/// Refuse `bytes` when the end record the `zip` crate would use declares more than
/// `max_entries` entries, before anything is indexed ([`halopdf_zip::check_entry_count`]).
pub fn check_entry_count(bytes: &[u8], max_entries: u64) -> Result<(), Error> {
    halopdf_zip::check_entry_count(bytes, max_entries).map_err(zip_error)
}

fn zip_error(e: halopdf_zip::Error) -> Error {
    match e {
        halopdf_zip::Error::TooManyEntries { declared, limit } => Error::TooManyEntries { declared, limit },
        halopdf_zip::Error::TooManyEndRecords(n) => Error::TooManyEndRecords(n),
        halopdf_zip::Error::Write(m) => Error::Write(m),
        halopdf_zip::Error::NotZip(m) => Error::Zip(m),
        e => Error::Zip(e.to_string()),
    }
}
pub use name::{dir_of, file_of, normalize, percent_decode, relative, rels_path, resolve, split_dir};
pub use read::{LazyPackage, Package, declared_oversized};
pub use rels::{ContentTypes, Rel, Rels, type_is};
pub use write::{Compression, PackageOut, RelOut, RelsOut, ZipOut, compression_for, zip_entries};

/// The relationship type namespace of ECMA-376 transitional packages: a type is this and a
/// last segment (`image`, `styles`…).
pub const RT_BASE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
/// The namespace of a relationships part.
pub const NS_RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
/// The namespace of `[Content_Types].xml`.
pub const NS_CONTENT_TYPES: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
/// The content type of a relationships part.
pub const CT_RELATIONSHIPS: &str = "application/vnd.openxmlformats-package.relationships+xml";

/// What a reader refuses to exceed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Most ZIP entries. Checked before the `zip` crate indexes them.
    pub max_entries: usize,
    /// Most bytes one part inflates to.
    pub max_part: u64,
    /// Most bytes kept from the whole package.
    pub max_total: u64,
    /// Most bytes inflated for the whole package, counting parts that are then left out (too
    /// large, or failing part-way). Never less than useful below `max_total`.
    pub max_work: u64,
    /// What [`Package::open`] does with a part over a limit.
    pub oversized: Oversized,
}

/// What [`Package::open`] does with a part over a limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Oversized {
    /// The package is not opened.
    Refuse,
    /// The part is left out with a logged warning; reading stops when `max_work` is spent.
    Skip,
}

impl Limits {
    /// `max_work` is `max_total` (every inflated byte counts, kept or not) and a part over a
    /// limit refuses the package.
    pub const fn new(max_entries: usize, max_part: u64, max_total: u64) -> Limits {
        Limits { max_entries, max_part, max_total, max_work: max_total, oversized: Oversized::Refuse }
    }
}

/// Why a package was not read or written.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The bytes are not a ZIP archive the `zip` crate can read, or an entry is damaged.
    #[error("zip: {0}")]
    Zip(String),
    /// The archive declares more entries than [`Limits::max_entries`].
    #[error("the package declares {declared} entries, more than {limit}")]
    TooManyEntries { declared: u64, limit: u64 },
    /// More end of central directory records than a package can have.
    #[error("more than {0} end of central directory records")]
    TooManyEndRecords(usize),
    /// A part declares or inflates to more than `limit` bytes.
    #[error("part {part} is larger than {limit} bytes")]
    PartTooLarge { part: String, limit: u64 },
    /// The parts together inflate to more than `limit` bytes.
    #[error("the package expands to more than {limit} bytes")]
    PackageTooLarge { limit: u64 },
    /// An XML part could not be read.
    #[error("{part}: {error}")]
    Xml { part: String, error: halopdf_xml::Error },
    /// The archive could not be written.
    #[error("could not write the package: {0}")]
    Write(String),
}

impl Error {
    /// Was a limit exceeded (as opposed to the archive being damaged)?
    pub fn is_limit(&self) -> bool {
        match self {
            Error::TooManyEntries { .. } | Error::TooManyEndRecords(_) | Error::PartTooLarge { .. } | Error::PackageTooLarge { .. } => true,
            Error::Xml { error, .. } => error.is_limit(),
            Error::Zip(_) | Error::Write(_) => false,
        }
    }
}
