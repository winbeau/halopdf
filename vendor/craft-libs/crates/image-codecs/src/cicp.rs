//! ITU-T H.273 colour descriptions (CICP: coding-independent code points), as HEIF `colr`
//! `nclx` boxes and video streams declare them, and the HDR transfer functions of ITU-R BT.2100.
//!
//! PQ and HLG can't be written as an ICC tone curve, so an image using them is decoded here to
//! linear light (32-bit float) instead: diffuse white (BT.2408's 203 cd/m²) becomes 1.0 and the
//! highlights above it are kept as values over 1.0, as Photoshop holds HDR in a 32-bit document.
//! The caller tags the result with a linear profile on the declared primaries.

/// A colour description: the four H.273 code points as written in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cicp {
    /// Colour primaries: 1 BT.709, 9 BT.2020, 12 P3-D65…
    pub primaries: u16,
    /// Transfer characteristics: 13 sRGB, 1/6/14/15 BT.709, 8 linear, 16 PQ, 18 HLG…
    pub transfer: u16,
    /// Matrix coefficients.
    pub matrix: u16,
    /// Full-range samples rather than studio swing.
    pub full_range: bool,
}

/// HDR content light levels in the units used by PNG `cLLI` (0.0001 cd/m² per unit).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentLightLevel {
    /// Maximum content light level in 0.0001 cd/m² units.
    pub max_content_light_level: u32,
    /// Maximum frame-average light level in 0.0001 cd/m² units.
    pub max_frame_average_light_level: u32,
}

#[cfg(test)]
mod tests {}
