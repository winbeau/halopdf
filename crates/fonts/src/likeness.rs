//! How alike two typefaces are, by their glyphs, and what a font's name says of its family and style.

use crate::GlyphOutline;

/// Cells to the em, and the part of a glyph's plane looked at: 128 across from a quarter of an em left
/// of the origin, and this many rows from `LOWEST` up.
const CELLS: f64 = 64.0;
const ROWS: usize = 96;
const LOWEST: f64 = -0.4;
const LEFTMOST: f64 = -0.25;

/// A glyph's ink, one bit to the cell.
type Ink = [u128; ROWS];

/// `glyph` drawn `scale` times as large and moved right by `dx` ems.
fn ink(glyph: &GlyphOutline, scale: f64, dx: f64) -> Ink {
    let mut crossings: Vec<Vec<(f64, i32)>> = vec![Vec::new(); ROWS];
    for contour in &glyph.contours {
        for (a, b) in contour.iter().zip(contour.iter().cycle().skip(1)) {
            let at = |p: &[f64; 2]| [(p[0] * scale + dx - LEFTMOST) * CELLS, (p[1] * scale - LOWEST) * CELLS];
            let (a, b) = (at(a), at(b));
            let (turn, low, high) = if a[1] < b[1] { (1, a, b) } else { (-1, b, a) };
            let from = (low[1] - 0.5).ceil().max(0.0) as usize;
            let to = ((high[1] - 0.5).ceil().max(0.0) as usize).min(ROWS);
            for (row, crossed) in crossings.iter_mut().enumerate().take(to).skip(from) {
                let y = row as f64 + 0.5;
                crossed.push((low[0] + (y - low[1]) * (high[0] - low[0]) / (high[1] - low[1]), turn));
            }
        }
    }
    let mut out = [0u128; ROWS];
    for (row, crossed) in out.iter_mut().zip(&mut crossings) {
        crossed.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut winding = 0;
        for pair in crossed.windows(2) {
            winding += pair[0].1;
            let (from, to) = ((pair[0].0 - 0.5).ceil().clamp(0.0, 128.0) as u32, (pair[1].0 - 0.5).ceil().clamp(0.0, 128.0) as u32);
            if winding != 0 && from < to {
                let below = |n: u32| if n >= 128 { u128::MAX } else { (1u128 << n) - 1 };
                *row |= below(to) & !below(from);
            }
        }
    }
    out
}

/// The share of the ink of two glyphs that both have.
fn shared(a: &Ink, b: &Ink) -> f64 {
    let (both, either) = a.iter().zip(b).fold((0, 0), |(both, either), (a, b)| (both + (a & b).count_ones(), either + (a | b).count_ones()));
    if either == 0 { 1.0 } else { f64::from(both) / f64::from(either) }
}

/// Whether two glyphs are the same drawing with the same advance, but for rounding: fonts are embedded
/// at 1000 units to the em, and their versions differ by a unit or two.
pub(crate) fn same(a: &GlyphOutline, b: &GlyphOutline) -> bool {
    (a.width - b.width).abs() < 0.012 && shared(&ink(a, 1.0, 0.0), &ink(b, 1.0, 0.0)) > 0.9
}

/// How large a face has to be drawn for its letters to be as tall as `pairs`' first ones.
pub(crate) fn size_of(pairs: &[(&GlyphOutline, &GlyphOutline)]) -> f64 {
    let mut ratios: Vec<f64> =
        pairs.iter().map(|(a, b)| (a.bbox[3] - a.bbox[1], b.bbox[3] - b.bbox[1])).filter(|(a, b)| *a > 0.3 && *b > 0.3).map(|(a, b)| a / b).collect();
    ratios.sort_by(f64::total_cmp);
    ratios.get(ratios.len() / 2).map_or(1.0, |r| r.clamp(0.8, 1.25))
}

/// How alike the glyphs of each pair look, from 0 to 1, the second ones drawn `scale` times as large:
/// their shapes laid over each other, and how far apart their advances are.
pub(crate) fn likeness(pairs: &[(&GlyphOutline, &GlyphOutline)], scale: f64) -> f64 {
    let middle = |g: &GlyphOutline, scale: f64| 0.5 * (g.bbox[0] + g.bbox[2]) * scale;
    let one = |(a, b): &(&GlyphOutline, &GlyphOutline)| {
        let over = shared(&ink(a, 1.0, 0.0), &ink(b, scale, middle(a, 1.0) - middle(b, scale)));
        over * (1.0 - 2.0 * (a.width - b.width * scale).abs()).max(0.0)
    };
    pairs.iter().map(one).sum::<f64>() / pairs.len().max(1) as f64
}

/// A font's family and style as its name gives them, however the writer spelt it: `TimesNewRomanPSMT`,
/// `TimesNewRoman` and `ABCDEF+TimesNewRoman,Bold` are one family.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Name {
    pub family: String,
    pub bold: bool,
    pub italic: bool,
    /// What else the style says: a weight, a width.
    pub rest: String,
}

impl Name {
    pub fn of(name: &str) -> Name {
        let name = match name.split_once('+') {
            Some((tag, rest)) if tag.len() == 6 && tag.bytes().all(|b| b.is_ascii_uppercase()) => rest,
            _ => name,
        };
        let name = name.strip_suffix("-Identity-H").or_else(|| name.strip_suffix("-Identity-V")).unwrap_or(name);
        let plain = |s: &str| s.chars().filter(|c| !matches!(c, ' ' | '-' | '_' | ',')).flat_map(char::to_lowercase).collect::<String>();
        let (family, style) = name.split_once([',', '-']).map_or((plain(name), String::new()), |(family, style)| (plain(family), plain(style)));
        let cut = |s: &str, ends: &[&str]| ends.iter().find_map(|end| s.strip_suffix(end).filter(|s| !s.is_empty())).unwrap_or(s).to_owned();
        let family = cut(&family, &["psmt", "mt", "ps"]);
        let mut rest = if style == "mt" { String::new() } else { cut(&style, &["mt"]) };
        let mut take = |words: &[&str]| {
            let found = words.iter().find(|w| rest.contains(*w)).copied();
            if let Some(word) = found {
                rest = rest.replacen(word, "", 1);
            }
            found.is_some()
        };
        let italic = take(&["italic", "oblique", "ital"]);
        // Semibold and the like are weights of their own.
        let bold = !["semibold", "demibold", "extrabold", "ultrabold"].iter().any(|w| style.contains(w)) && take(&["bold"]);
        take(&["regular", "roman", "normal"]);
        Name { family, bold, italic, rest }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glyph(c: char) -> GlyphOutline {
        crate::glyph_at(crate::INTER_REGULAR, 0, &[], c).unwrap()
    }

    #[test]
    fn a_glyph_is_itself_and_no_other() {
        let rounded = |g: &GlyphOutline| {
            let contours = g.contours.iter().map(|c| c.iter().map(|p| p.map(|v| (v * 1000.0).round() / 1000.0)).collect()).collect();
            GlyphOutline { contours, width: (g.width * 1000.0).round() / 1000.0, bbox: g.bbox }
        };
        for c in "aegHM05.".chars() {
            assert!(same(&glyph(c), &rounded(&glyph(c))), "{c}");
        }
        for (a, b) in [('a', 'o'), ('e', 'c'), ('H', 'N'), ('0', 'O'), ('5', '6')] {
            assert!(!same(&glyph(a), &glyph(b)), "{a} {b}");
        }
    }

    #[test]
    fn a_smaller_drawing_of_a_face_is_measured_and_like_it() {
        let small = |g: &GlyphOutline| GlyphOutline {
            contours: g.contours.iter().map(|c| c.iter().map(|p| p.map(|v| v * 0.9)).collect()).collect(),
            width: g.width * 0.9,
            bbox: g.bbox.map(|v| v * 0.9),
        };
        let own: Vec<_> = "aegHM".chars().map(glyph).collect();
        let less: Vec<_> = own.iter().map(small).collect();
        let pairs: Vec<_> = own.iter().zip(&less).collect();
        let scale = size_of(&pairs);
        assert!((scale - 1.0 / 0.9).abs() < 1e-6, "{scale}");
        assert!(likeness(&pairs, scale) > 0.97 && likeness(&pairs, 1.0) < 0.8, "{} {}", likeness(&pairs, scale), likeness(&pairs, 1.0));
    }

    #[test]
    fn the_spellings_of_a_name_are_one_name() {
        let name = |family: &str, bold, italic, rest: &str| Name { family: family.into(), bold, italic, rest: rest.into() };
        for (spelt, meant) in [
            ("ABCDEF+TimesNewRomanPSMT", name("timesnewroman", false, false, "")),
            ("TimesNewRoman", name("timesnewroman", false, false, "")),
            ("BCDEEE+TimesNewRoman,BoldItalic", name("timesnewroman", true, true, "")),
            ("TimesNewRomanPS-BoldItalicMT", name("timesnewroman", true, true, "")),
            ("ArialMT", name("arial", false, false, "")),
            ("Arial-BoldMT", name("arial", true, false, "")),
            ("Helvetica-Oblique", name("helvetica", false, true, "")),
            ("HelveticaNeue-Light", name("helveticaneue", false, false, "light")),
            ("Avenir-Roman", name("avenir", false, false, "")),
            ("SegoeUI-Semibold", name("segoeui", false, false, "semibold")),
            ("YIRKIJ+LMRoman10-Regular-Identity-H", name("lmroman10", false, false, "")),
            ("CMR10", name("cmr10", false, false, "")),
        ] {
            assert_eq!(Name::of(spelt), meant, "{spelt}");
        }
    }
}
