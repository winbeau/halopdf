//! The resolution a raster file records, read from its headers without decoding any pixels.
//!
//! A layout app placing a picture wants its physical size before (or without) decoding it: a
//! 600-pixel photo saved at 600 ppi places one inch wide. [`file_resolution`] answers from the
//! container alone:
//!
//! - JPEG: the resolution [`crate::decode`] reports, from the same marker scan (stopping at the
//!   start of scan): Photoshop ResolutionInfo, then XMP, then EXIF, then the JFIF density.
//! - PNG: the `pHYs` chunk when its unit is the metre (read as the decoder reads it, so a stored
//!   11811 is 300 ppi), else the `eXIf` resolution; the chunk scan stops at `IDAT` or `IEND`.
//! - WebP: the IFD0 resolution of the `EXIF` chunk.
//! - BMP: the pixels-per-metre fields of a `BITMAPINFOHEADER` or later header.
//! - Classic TIFF: the IFD0 resolution tags.
//!
//! EXIF and TIFF resolution tags are read by [`crate::resolution::exif_resolution`]. Every scan
//! is bounded by the input length and a chunk count, and anything malformed, absent,
//! non-positive or past [`MAX_PPI`] gives `None`, so the caller keeps its own default.

/// Resolutions above this many pixels per inch are treated as corrupt.
pub const MAX_PPI: f32 = 100_000.0;

/// Whether both axes are finite and between 1 and [`MAX_PPI`].
pub fn usable((x, y): (f32, f32)) -> bool {
    let ok = |v: f32| v.is_finite() && (1.0..=MAX_PPI).contains(&v);
    ok(x) && ok(y)
}
