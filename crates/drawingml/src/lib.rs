//! DrawingML (ECMA-376 part 1, chapter 20): the parts of it that PresentationML,
//! WordprocessingML and SpreadsheetML drawings share.
//!
//! - Units and placement: EMU conversion ([`emu_to_pt`], [`pt_to_emu`]) and `a:xfrm` ([`Xfrm`]). Lengths in
//!   this crate are points (1/72 inch) as `f64`; files store EMU (12 700 per point), and the conversion is exact for
//!   integer EMU values.
//! - [`color`]: sRGB colours, theme colour slots, the colour transforms (`a:lumMod`, `a:tint`,
//!   `a:alpha` …) and the preset and system colour names.
//! - [`preset`]: outlines of the preset shapes (`a:prstGeom`), by their file names.
//! - [`custgeom`]: custom geometry (`a:custGeom`), with the shape guide formulas.
//! - [`warp`]: preset text warps (`a:prstTxWarp`).
//! - The model: [`style`] (colour references, fills, lines, effects), [`text`] (text bodies,
//!   paragraphs, runs), [`table`], [`chart`] with [`numfmt`] (number format codes), [`theme`]
//!   (colour, font and format schemes) and [`diagram`] (SmartArt outlines). Media are named by
//!   [`MediaId`]; the bytes stay with the caller.
//! - Readers and writers: [`read`] and [`write`](mod@write) (`a:` fills, lines, effects, `a:xfrm`, text
//!   bodies), [`chart::read`], [`chart::chartex`] and [`chart::write`] (`c:chartSpace`,
//!   `cx:chartSpace`), [`theme::read_theme`] and [`theme::theme_xml`], [`table::styles`]
//!   (`a:tblStyleLst`) and [`diagram::parts`] (`dgm:` data, layout, style and colour parts).
//!   What they need from the package is the caller's [`part::Source`] or [`part::Sink`];
//!   [`xmlx`] holds the parser settings and markup-compatibility handling they share.
//!
//! Nothing here opens a package: readers take a [`halopdf_xml::El`] and writers a
//! [`halopdf_xml::Writer`], so the same code serves a slide, a document or a worksheet drawing.
//!
//! # Preset shapes
//!
//! Preset names are the file's (`roundRect`, `rightArrow`, `textArchUp`), so files round-trip. The outlines are constructed
//! in Rust from what each shape looks like and from the meaning of its adjust values. Adjust values use the file's
//! convention: ratios in 1/100 000 of the shorter side (or of the width or height), angles in 1/60 000 degree. Where the
//! text goes comes from the formulas of ECMA-376 (`preset_text.txt`).
//!
//! ```
//! let g = halopdf_drawingml::preset::build("roundRect", 200.0, 100.0, &[25_000.0]).unwrap();
//! assert!(!g.paths.is_empty());
//! assert!(g.text_rect.width() < 200.0);
//! ```
//!
//! # Hostile input
//!
//! [`custgeom::read_cust_geom`] reads at most 1 000 paths per geometry, 100 000 commands per path and 5 000 guides per list,
//! keeps at most 10 000 guide values, and evaluates the guide lists once per coordinate space, for at most 16 spaces and
//! 4 MiB of guide names. Every evaluated value is finite and within ±1e15; a division by zero is 0. An arc that sweeps a full
//! turn or more draws one turn. [`preset::build`] takes any `f64` and returns `None` or a finite outline.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod chart;
pub mod color;
pub mod custgeom;
pub mod diagram;
pub mod numfmt;
pub mod part;
pub mod preset;
mod preset_text;
pub mod read;
pub mod style;
pub mod table;
pub mod text;
pub mod theme;
pub mod write;
pub mod xmlx;

/// Namespace URIs.
pub mod ns {
    pub const NS_A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
    pub const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    pub const NS_A14: &str = "http://schemas.microsoft.com/office/drawing/2010/main";
    pub const NS_C: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
}
pub mod warp;

use kurbo::{Affine, Point, Vec2};
use serde::{Deserialize, Serialize};

pub(crate) fn yes() -> bool {
    true
}

pub(crate) fn some_yes() -> Option<bool> {
    Some(true)
}

macro_rules! id_type {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub u32);
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}", self.0)
            }
        }
    };
}
id_type!(
    /// A picture, sound or other embedded file, by the id its owner gave it. The bytes stay with
    /// the owner (a package part in a file).
    MediaId
);
id_type!(
    /// The target of a link to a slide. Only presentations have them.
    SlideId
);

/// EMU per point.
pub const EMU_PER_PT: f64 = 12_700.0;

pub fn emu_to_pt(emu: i64) -> f64 {
    emu as f64 / EMU_PER_PT
}

/// Points to EMU, rounded. Non-finite input becomes 0; huge values saturate.
pub fn pt_to_emu(pt: f64) -> i64 {
    if !pt.is_finite() {
        return 0;
    }
    let v = (pt * EMU_PER_PT).round();
    if v >= i64::MAX as f64 {
        i64::MAX
    } else if v <= i64::MIN as f64 {
        i64::MIN
    } else {
        v as i64
    }
}

/// A shape's placement on its page (or in its group's child space): offset, extent, rotation
/// (degrees clockwise) and flips. Rotation and flips are about the centre.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Xfrm {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub rot: f64,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub flip_h: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub flip_v: bool,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl Xfrm {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Xfrm { x, y, w, h, ..Default::default() }
    }
    pub fn center(&self) -> Point {
        Point::new(self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    /// Local shape space (0..w, 0..h) → parent space, applying flips and rotation about the centre.
    pub fn affine(&self) -> Affine {
        let c = Vec2::new(self.w / 2.0, self.h / 2.0);
        let sx = if self.flip_h { -1.0 } else { 1.0 };
        let sy = if self.flip_v { -1.0 } else { 1.0 };
        Affine::translate(Vec2::new(self.x, self.y) + c)
            * Affine::rotate(self.rot.to_radians())
            * Affine::scale_non_uniform(sx, sy)
            * Affine::translate(-c)
    }
    /// True when no dimension is NaN/inf.
    pub fn is_finite(&self) -> bool {
        [self.x, self.y, self.w, self.h, self.rot].iter().all(|v| v.is_finite())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emu_roundtrip_is_exact() {
        for emu in [0i64, 1, 12_699, 12_700, 914_400, 12_192_000, 6_858_000, -5, 123_456_789] {
            assert_eq!(pt_to_emu(emu_to_pt(emu)), emu);
        }
        assert_eq!(pt_to_emu(f64::NAN), 0);
        assert_eq!(pt_to_emu(f64::INFINITY), 0);
        assert_eq!(pt_to_emu(1e300), i64::MAX);
        assert_eq!(pt_to_emu(-1e300), i64::MIN);
    }

    #[test]
    fn flips_mirror_local_space() {
        let x = Xfrm { x: 0.0, y: 0.0, w: 100.0, h: 50.0, flip_h: true, ..Default::default() };
        let p = x.affine() * Point::new(0.0, 0.0);
        assert!((p.x - 100.0).abs() < 1e-9 && p.y.abs() < 1e-9);
    }
}
