//! The typefaces a scan's text is compared with, and their glyphs as ink on a pixel grid.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use halopdf_font_catalog::{Catalog, FaceInfo};
use halopdf_fonts::GlyphOutline;

use super::pixels::{Blur, Field};

/// The families most printed documents are set in, for Latin text.
const LATIN: &[&str] = &[
    "Arial",
    "Helvetica",
    "Helvetica Neue",
    "Times New Roman",
    "Times",
    "Calibri",
    "Cambria",
    "Georgia",
    "Verdana",
    "Tahoma",
    "Trebuchet MS",
    "Courier New",
    "Courier",
    "Garamond",
    "EB Garamond",
    "Palatino",
    "Palatino Linotype",
    "Book Antiqua",
    "Baskerville",
    "Didot",
    "Bodoni 72",
    "Century",
    "Century Schoolbook",
    "Century Gothic",
    "Gill Sans",
    "Gill Sans MT",
    "Futura",
    "Avenir",
    "Avenir Next",
    "Optima",
    "Candara",
    "Corbel",
    "Constantia",
    "Consolas",
    "Menlo",
    "Monaco",
    "Lucida Grande",
    "Segoe UI",
    "Franklin Gothic Book",
    "Franklin Gothic Medium",
    "Rockwell",
    "American Typewriter",
    "Charter",
    "Hoefler Text",
    "Cochin",
    "Arial Narrow",
    "Arial Black",
    "Arial Rounded MT Bold",
    "Impact",
    "DIN Alternate",
    "DIN Condensed",
    "Comic Sans MS",
    "PT Sans",
    "PT Serif",
    "Roboto",
    "Open Sans",
    "Lato",
    "Montserrat",
    "Source Sans Pro",
    "Source Sans 3",
    "Source Serif Pro",
    "Noto Sans",
    "Noto Serif",
    "Liberation Sans",
    "Liberation Serif",
    "Liberation Mono",
    "DejaVu Sans",
    "DejaVu Serif",
    "DejaVu Sans Mono",
    "Carlito",
    "Caladea",
    "Ubuntu",
    "Cantarell",
    "Latin Modern Roman",
    "CMU Serif",
    "Computer Modern",
    "STIX Two Text",
    "Libre Baskerville",
    "TeX Gyre Termes",
    "TeX Gyre Heros",
    "TeX Gyre Pagella",
    "Nimbus Sans",
    "Nimbus Roman",
    "SimSun",
    "STSong",
    "Songti SC",
];

/// The families Chinese and Japanese text is mostly set in.
const CJK: &[&str] = &[
    "SimSun",
    "NSimSun",
    "STSong",
    "Songti SC",
    "SimHei",
    "STHeiti",
    "Heiti SC",
    "Hiragino Sans GB",
    "Microsoft YaHei",
    "PingFang SC",
    "KaiTi",
    "Kaiti SC",
    "STKaiti",
    "FangSong",
    "STFangsong",
    "Noto Sans CJK SC",
    "Noto Serif CJK SC",
    "Source Han Sans SC",
    "Source Han Serif SC",
    "Songti TC",
    "Heiti TC",
    "MingLiU",
    "PMingLiU",
    "Microsoft JhengHei",
    "Hiragino Sans",
    "Hiragino Mincho ProN",
    "MS Gothic",
    "MS Mincho",
    "Yu Gothic",
    "Yu Mincho",
    "Noto Sans CJK JP",
    "Noto Serif CJK JP",
];

/// The largest font file read to compare with.
const MAX_FILE: u64 = 80 << 20;
/// The most glyphs one face keeps.
const MAX_GLYPHS: usize = 4096;

enum Source {
    Installed(Box<FaceInfo>),
    Bundled(&'static [u8]),
    /// Another face, made to look otherwise.
    Dressed(Arc<Face>, Dress),
}

/// What a program does to the letters of a face, as marks across a page often have it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Dress {
    /// How far they lean: so much across for each em up.
    pub leans: f64,
    /// How wide the lines round them are that are drawn in their place (ems); 0 when they are filled.
    pub hollow: f64,
    /// Upright letters stand one under the other: along such a row each lies on its side.
    pub stacked: bool,
}

type Glyphs = HashMap<char, Option<Arc<GlyphOutline>>>;

/// One face, with the glyphs read from it so far. The font's own bytes aren't kept.
pub(super) struct Face {
    pub name: String,
    source: Source,
    glyphs: Mutex<Glyphs>,
}

impl std::fmt::Debug for Face {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Face({})", self.name)
    }
}

impl Face {
    fn new(name: String, source: Source) -> Arc<Face> {
        Arc::new(Face { name, source, glyphs: Mutex::default() })
    }

    /// The face with its letters made to look as `dress` says.
    pub fn dressed(self: &Arc<Face>, dress: Dress) -> Arc<Face> {
        let plain = match &self.source {
            Source::Dressed(plain, _) => plain,
            _ => self,
        };
        Face::new(format!("{}, {dress:?}", plain.name), Source::Dressed(plain.clone(), dress))
    }

    /// What its letters are made to look like.
    pub fn dress(&self) -> Dress {
        if let Source::Dressed(_, dress) = self.source { dress } else { Dress::default() }
    }

    /// Read the glyphs of `chars`, opening the font once.
    pub fn read(&self, chars: impl Iterator<Item = char>) {
        let mut glyphs = self.glyphs.lock().unwrap_or_else(|e| e.into_inner());
        let missing: Vec<char> = chars.filter(|c| !glyphs.contains_key(c)).collect();
        if missing.is_empty() || glyphs.len() + missing.len() > MAX_GLYPHS {
            return;
        }
        let loaded;
        let (bytes, index, variations) = match &self.source {
            Source::Dressed(plain, dress) => {
                plain.read(missing.iter().copied());
                glyphs.extend(missing.into_iter().map(|c| (c, plain.glyph(c).map(|glyph| Arc::new(dressed(&glyph, *dress))))));
                return;
            }
            Source::Bundled(bytes) => (*bytes, 0, &[][..]),
            Source::Installed(info) => match Catalog::global().load(info) {
                Ok(data) => {
                    loaded = data;
                    (&loaded.bytes[..], loaded.index, &info.variations[..])
                }
                Err(_) => {
                    glyphs.extend(missing.into_iter().map(|c| (c, None)));
                    return;
                }
            },
        };
        for c in missing {
            glyphs.insert(c, halopdf_fonts::glyph_at(bytes, index, variations, c).ok().map(Arc::new));
        }
    }

    /// The glyph for `c`, when the face has one.
    pub fn glyph(&self, c: char) -> Option<Arc<GlyphOutline>> {
        if let Some(known) = self.glyphs.lock().unwrap_or_else(|e| e.into_inner()).get(&c) {
            return known.clone();
        }
        self.read(std::iter::once(c));
        self.glyphs.lock().unwrap_or_else(|e| e.into_inner()).get(&c).cloned().flatten()
    }
}

/// How much of the em a Chinese or Japanese letter stands on is above the baseline.
const ASCENT: f64 = 0.88;

/// `glyph` as `dress` says.
fn dressed(glyph: &GlyphOutline, dress: Dress) -> GlyphOutline {
    let mut out = glyph.clone();
    if dress.hollow > 0.0 {
        // What is inside the lines is taken out of what they reach to: it runs the other way round.
        let half = 0.5 * dress.hollow;
        out = thickened(glyph, [half; 2]);
        let inside = thickened(glyph, [-half; 2]).contours;
        out.contours.extend(inside.into_iter().map(|c| c.into_iter().rev().collect()));
        out.bbox = [glyph.bbox[0] - half, glyph.bbox[1] - half, glyph.bbox[2] + half, glyph.bbox[3] + half];
    }
    if dress.stacked {
        // A quarter back from the way the row runs, which is down; each letter takes an em of it.
        let turned = |[x, y]: [f64; 2]| [ASCENT - y, x - (1.0 - ASCENT)];
        out.contours.iter_mut().flatten().for_each(|p| *p = turned(*p));
        let ([left, bottom], [right, top]) = (turned([out.bbox[0], out.bbox[3]]), turned([out.bbox[2], out.bbox[1]]));
        (out.bbox, out.width) = ([left, bottom, right, top], 1.0);
    }
    if dress.leans == 0.0 {
        return out;
    }
    out.contours.iter_mut().flatten().for_each(|p| p[0] += dress.leans * p[1]);
    let across = out.contours.iter().flatten().map(|p| p[0]);
    let (left, right) = across.fold((f64::MAX, f64::MIN), |(l, r), x| (l.min(x), r.max(x)));
    if left <= right {
        (out.bbox[0], out.bbox[2]) = (left, right);
    }
    out
}

pub(super) fn is_cjk(c: char) -> bool {
    matches!(u32::from(c), 0x2E80..=0x9FFF | 0xAC00..=0xD7FF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}

/// Whether the installed fonts may be used (`HALOPDF_SYSTEM_FONTS=0` turns them off).
fn installed_allowed() -> bool {
    std::env::var_os("HALOPDF_SYSTEM_FONTS").is_none_or(|v| v != "0")
}

fn installed<'a>(families: impl IntoIterator<Item = &'a str>) -> Vec<Arc<Face>> {
    if !installed_allowed() {
        return Vec::new();
    }
    let catalog = Catalog::global();
    let mut out: Vec<Arc<Face>> = Vec::new();
    let mut taken = std::collections::HashSet::new();
    for family in families {
        let Some(own) = catalog.family(family).filter(|own| taken.insert(own.clone())) else { continue };
        for info in catalog.styles(&own) {
            if info.file_bytes.is_none_or(|n| n > MAX_FILE) || !(300.0..=900.0).contains(&info.weight) {
                continue;
            }
            out.push(Face::new(format!("{} {}", info.family, info.style), Source::Installed(Box::new(info))));
        }
    }
    out
}

/// The faces to compare `text` with. The list is made once; glyphs are read as they are needed.
pub(super) fn candidates(text: &str) -> Vec<Arc<Face>> {
    static LATIN_FACES: OnceLock<Vec<Arc<Face>>> = OnceLock::new();
    static CJK_FACES: OnceLock<Vec<Arc<Face>>> = OnceLock::new();
    static BUNDLED: OnceLock<Vec<Arc<Face>>> = OnceLock::new();
    let bundled = BUNDLED.get_or_init(|| {
        let own = |name: &str, bytes| Face::new(name.to_owned(), Source::Bundled(bytes));
        let mut out = vec![own("Inter", halopdf_fonts::INTER_REGULAR)];
        out.extend(halopdf_fonts::CRAFT_FONTS.iter().map(|f| own(f.family, f.bytes)));
        out
    });
    let faces = if text.chars().any(is_cjk) {
        CJK_FACES.get_or_init(|| installed(CJK.iter().copied()))
    } else {
        LATIN_FACES.get_or_init(|| installed(LATIN.iter().copied()))
    };
    faces.iter().chain(bundled).cloned().collect()
}

/// Every other installed face, for text none of the [`candidates`] is close to. Made once, as they
/// are; a face without the text's characters drops out when its glyphs are read.
pub(super) fn others() -> &'static [Arc<Face>] {
    static OTHERS: OnceLock<Vec<Arc<Face>>> = OnceLock::new();
    OTHERS.get_or_init(|| {
        if !installed_allowed() {
            return Vec::new();
        }
        let catalog = Catalog::global();
        let known: std::collections::HashSet<String> = LATIN.iter().chain(CJK).filter_map(|f| catalog.family(f)).collect();
        let families = catalog.families();
        installed(families.iter().filter(|f| !known.contains(*f) && !halopdf_font_catalog::is_private_family(f)).map(String::as_str))
    })
}

/// A piece of ink on the pixel grid, `x` and `y` its top-left pixel.
#[derive(Clone, Debug, Default)]
pub(super) struct Stamp {
    pub x: i64,
    pub y: i64,
    pub ink: Field,
}

/// Draw the edge from `a` to `b` (pixels) into `field`, which then holds, at each pixel, how much
/// its coverage differs from the pixel on its left ([`filled`] adds these up).
fn edge(field: &mut Field, a: [f64; 2], b: [f64; 2]) {
    let (turn, top, bottom) = if a[1] < b[1] { (1.0, a, b) } else { (-1.0, b, a) };
    let rise = bottom[1] - top[1];
    if rise <= 1e-12 || !rise.is_finite() {
        return;
    }
    let slope = (bottom[0] - top[0]) / rise;
    let x_at = |y: f64| top[0] + (y - top[1]) * slope;
    let last = bottom[1].min(field.h as f64);
    let mut y = top[1].max(0.0);
    while y < last {
        let row = y.floor();
        let next = (row + 1.0).min(last);
        // Along this row the edge goes through one pixel after another.
        let (mut from, to) = (x_at(y), x_at(next));
        let whole = (to - from).abs();
        let mut left = next - y;
        let share = if whole > 1e-12 { left / whole } else { 0.0 };
        loop {
            let column = if to >= from { from.floor() } else { from.ceil() - 1.0 };
            let stop = if to >= from { (column + 1.0).min(to) } else { column.max(to) };
            let height = if whole > 1e-12 && stop != to { ((stop - from).abs() * share).min(left) } else { left };
            left -= height;
            let within = (0.5 * (from + stop) - column).clamp(0.0, 1.0);
            let amount = turn * height;
            field.add(column as i64, row as i64, (amount * (1.0 - within)) as f32);
            field.add(column as i64 + 1, row as i64, (amount * within) as f32);
            if stop == to || left <= 0.0 {
                break;
            }
            from = stop;
        }
        y = next;
    }
}

/// The coverage of the outline whose edges `field` holds.
fn filled(mut field: Field) -> Field {
    let w = field.w.max(1);
    for row in field.v.chunks_mut(w) {
        let mut sum = 0.0f32;
        for v in row {
            sum += *v;
            *v = sum.abs().min(1.0);
        }
    }
    field
}

/// How big text is drawn: pixels to the em across and down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Em {
    pub across: f64,
    pub down: f64,
}

/// How much thicker print is than its face on each side of a stroke, across and up, in ems: ink
/// spreads, scanners bloom or bite, and the closest face at hand can be a little light or heavy.
pub(super) type Weight = [f64; 2];

/// `glyph` with its strokes made thicker by `weight`, or thinner where that is negative.
pub(super) fn thickened(glyph: &GlyphOutline, weight: Weight) -> GlyphOutline {
    let mut out = glyph.clone();
    if weight == [0.0; 2] {
        return out;
    }
    let area = |c: &Vec<[f64; 2]>| c.iter().zip(c.iter().cycle().skip(1)).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>();
    // Holes run the other way round than what they are in, so one rule moves both off the ink.
    let turn = if out.contours.iter().map(area).sum::<f64>() < 0.0 { -1.0 } else { 1.0 };
    for contour in &mut out.contours {
        contour.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6);
        while contour.len() > 1 && contour.first().zip(contour.last()).is_some_and(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6) {
            contour.pop();
        }
        let n = contour.len();
        if n < 3 {
            continue;
        }
        let normal = |a: [f64; 2], b: [f64; 2]| {
            let (x, y) = (b[0] - a[0], b[1] - a[1]);
            let long = x.hypot(y).max(1e-9);
            [turn * y / long, -turn * x / long]
        };
        let old = contour.clone();
        for (i, point) in contour.iter_mut().enumerate() {
            let (before, after) = (normal(old[(i + n - 1) % n], old[i]), normal(old[i], old[(i + 1) % n]));
            let sum = [before[0] + after[0], before[1] + after[1]];
            // Both edges move by the weight; a sharp corner no further than twice that.
            let far = (2.0 / (sum[0] * sum[0] + sum[1] * sum[1]).max(0.5)).min(2.0);
            *point = [point[0] + far * sum[0] * weight[0], point[1] + far * sum[1] * weight[1]];
        }
    }
    let grown = weight.map(|w| 2.0 * w.abs());
    out.bbox = [out.bbox[0] - grown[0], out.bbox[1] - grown[1], out.bbox[2] + grown[0], out.bbox[3] + grown[1]];
    out
}

/// How each colour channel shows the ink: moved by `shift` and blurred by `blur` (pixels). They
/// differ where text was drawn for the stripes of a screen, where a scanner's rows of sensors
/// don't line up, and where a picture's colour was kept coarser than its light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Lens {
    pub shift: [[f64; 2]; 3],
    pub blur: [Blur; 3],
    /// The power half-covered pixels are raised to: below 1 the edges are darker than the share of
    /// the pixel under the ink, as screens draw them and as ink that spreads prints them.
    pub curve: [f64; 3],
}

impl Lens {
    /// The same for every channel.
    pub fn plain(blur: Blur) -> Lens {
        Lens { shift: [[0.0; 2]; 3], blur: [blur; 3], curve: [1.0; 3] }
    }

    /// `glyph` as `channel` shows it.
    pub fn stamp(&self, channel: usize, glyph: &GlyphOutline, em: Em, at: [f64; 2]) -> Stamp {
        let [dx, dy] = self.shift[channel];
        let mut out = stamp(glyph, em, [at[0] + dx, at[1] + dy], self.blur[channel]);
        curve(&mut out.ink, self.curve[channel]);
        out
    }
}

/// Raise each amount of ink in `field` to `power`.
pub(super) fn curve(field: &mut Field, power: f64) {
    if (power - 1.0).abs() > 1e-6 {
        field.v.iter_mut().filter(|v| **v > 0.0).for_each(|v| *v = v.powf(power as f32));
    }
}

/// `glyph` with its origin at `at` (pixels, y down), blurred by `sigma`.
pub(super) fn stamp(glyph: &GlyphOutline, em: Em, at: [f64; 2], sigma: Blur) -> Stamp {
    let [l, b, r, t] = glyph.bbox;
    if glyph.contours.is_empty() {
        return Stamp::default();
    }
    let margin = sigma.map(|s| (3.0 * s).ceil() + 1.0);
    let (x0, x1) = ((at[0] + l * em.across).floor() - margin[0], (at[0] + r * em.across).ceil() + margin[0] + 1.0);
    let (y0, y1) = ((at[1] - t * em.down).floor() - margin[1], (at[1] - b * em.down).ceil() + margin[1]);
    let (w, h) = (x1 - x0, y1 - y0);
    if !(w > 0.0 && h > 0.0 && w < 4096.0 && h < 4096.0) {
        return Stamp::default();
    }
    let mut field = Field::new(w as usize, h as usize);
    for contour in &glyph.contours {
        let place = |p: &[f64; 2]| [at[0] + p[0] * em.across - x0, at[1] - p[1] * em.down - y0];
        for (a, b) in contour.iter().zip(contour.iter().cycle().skip(1)) {
            edge(&mut field, place(a), place(b));
        }
    }
    Stamp { x: x0 as i64, y: y0 as i64, ink: filled(field).blurred(sigma) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A shape's ink adds up to its area wherever it lies on the grid, blurred or not.
    #[test]
    fn a_glyphs_ink_is_its_area() {
        let diamond = GlyphOutline { contours: vec![vec![[0.5, 0.0], [1.0, 0.5], [0.5, 1.0], [0.0, 0.5]]], width: 1.0, bbox: [0.0, 0.0, 1.0, 1.0] };
        let em = Em { across: 12.0, down: 10.0 };
        for (at, sigma) in [([5.0, 20.0], [0.0; 2]), ([5.37, 20.81], [0.0; 2]), ([-3.2, 4.4], [1.1, 0.4])] {
            let ink: f32 = stamp(&diamond, em, at, sigma).ink.v.iter().sum();
            assert!((ink - 60.0).abs() < 0.2, "{ink} at {at:?}");
        }
    }

    /// Made to lean, a letter is as far off at each height as that is high, and as wide as before.
    #[test]
    fn a_face_is_made_to_lean() {
        let upright = Face::new("Inter".into(), Source::Bundled(halopdf_fonts::INTER_REGULAR));
        let lean = |leans| Dress { leans, ..Dress::default() };
        let leaning = upright.dressed(lean(0.3)).dressed(lean(0.2));
        assert_eq!((upright.dress(), leaning.dress()), (lean(0.0), lean(0.2)), "it leans as far as it was told last");
        let (a, b) = (upright.glyph('H').unwrap(), leaning.glyph('H').unwrap());
        assert_eq!(a.width, b.width);
        for (p, q) in a.contours.iter().flatten().zip(b.contours.iter().flatten()) {
            assert!((q[0] - p[0] - 0.2 * p[1]).abs() < 1e-9 && q[1] == p[1]);
        }
        assert!((b.bbox[2] - a.bbox[2] - 0.2 * a.bbox[3]).abs() < 1e-6, "{:?} for {:?}", b.bbox, a.bbox);
    }

    /// A letter drawn as lines round it has as much ink as those are long, times how wide they are, and none in its middle.
    #[test]
    fn a_face_is_made_hollow() {
        let square = GlyphOutline { contours: vec![vec![[0.1, 0.1], [0.9, 0.1], [0.9, 0.9], [0.1, 0.9]]], width: 1.0, bbox: [0.1, 0.1, 0.9, 0.9] };
        let hollow = dressed(&square, Dress { hollow: 0.05, ..Dress::default() });
        let drawn = stamp(&hollow, Em { across: 100.0, down: 100.0 }, [0.0, 100.0], [0.0; 2]);
        let ink: f32 = drawn.ink.v.iter().sum();
        assert!((ink - 4.0 * 80.0 * 5.0).abs() < 60.0, "{ink}");
        assert_eq!(drawn.ink.at(50 - drawn.x, 50 - drawn.y), 0.0);
        assert!(drawn.ink.at(10 - drawn.x, 50 - drawn.y) > 0.9);
    }
}
