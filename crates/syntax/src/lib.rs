//! Reads PDF files for drawing: cross-reference tables of every kind, repaired when they are damaged, objects, object
//! streams, encryption, stream filters, and pages with their content operators. Read-only: `halopdf-cos` is the object
//! layer documents are edited and saved with. Fonts and colour spaces are `halopdf-interpret`'s.
//!
//! Began as hayro-syntax 0.7.2; `crates/raster/CHANGES.md` has its history.
//!
//! ```rust
//! use halopdf_syntax::Pdf;
//! // A small synthetic document; applications ordinarily read these bytes from a file.
//! let data = b"%PDF-1.7\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 40 20] >> endobj\ntrailer << /Root 1 0 R >>\n%%EOF";
//! let pdf = Pdf::new(data.to_vec()).unwrap();
//! for page in pdf.pages().iter() {
//!     let mut ops = page.typed_operations();
//!     while let Some(op) = ops.next_op() {
//!         println!("{op:?}");
//!     }
//! }
//! ```

#![deny(missing_docs)]

extern crate alloc;

#[macro_use]
mod log;

pub(crate) mod sync;

mod cancel;
mod data;
pub use cancel::Cancellation;
pub(crate) mod filter;
pub(crate) mod pdf;
pub(crate) mod trivia;
pub(crate) mod util;

pub mod content;
mod crypto;
pub mod metadata;
pub mod object;
pub mod page;
pub mod transform;
pub mod xref;

// We only expose them so halopdf-interpret can use them, but they are not intended
// to be used by others
#[doc(hidden)]
pub mod bit_reader;
#[doc(hidden)]
pub mod byte_reader;
#[doc(hidden)]
pub mod reader;

pub use data::PdfData;
pub use filter::*;
pub use pdf::*;
