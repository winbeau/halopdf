#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
//! Byte-preserving edits of the Exif and XMP blocks of a picture ([`edit`]): orientation, resolution and the thumbnail.

pub mod edit;
