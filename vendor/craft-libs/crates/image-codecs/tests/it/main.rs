//! The crate's integration tests, linked into one test binary.

mod bmp_resolution;
mod camera_raw;
mod common;
mod dds;
mod dds_oracle;
mod dds_write;
mod decode_warnings;
mod deep_exr;
mod detect_caps;
mod dpx;
mod exr_multipart;
mod fidelity;
mod jpegls_oracle;
mod limits;
mod malformed;
mod metadata;
mod orientation;
mod pcx;
mod png_jpeg;
mod pnm_headers;
#[cfg(target_os = "linux")]
mod pnm_peak_memory;
mod resolution;
mod roundtrip;
mod tga;
mod tiff_bands;
mod tiff_bench;
mod tiff_exif;
mod tiff_lab;
mod tiff_pages;
mod tiff_photoshop;
mod tiff_pyramid;
mod tiff_regressions;
mod tiff_ycbcr;
mod webp_lossy;
mod xpm;

mod jxl;
