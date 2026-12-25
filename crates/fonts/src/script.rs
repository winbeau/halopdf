//! Typed signatures and bounded glyph outlines from approved fonts (bundled, or craft-fonts).

use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, GlyphId, MetadataProvider};

/// Dancing Script, the font of typed signatures.
pub static DANCING_SCRIPT: &[u8] = include_bytes!("../../../assets/fonts/DancingScript.ttf");

/// Inter Regular, the interface font. Typed signatures fall back to it, slanted, for characters
/// the script font lacks (Dancing Script is Latin and Vietnamese only: no Cyrillic or Greek).
pub static INTER_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");

/// Forward slant of fallback glyphs in a typed signature (about 12°), so they lean like the script.
const FALLBACK_SLANT: f64 = 0.21;

/// How Chinese, Japanese and Korean sit beside the script: slightly larger than its letters' em, so that a character is
/// about as tall as a capital with its swash, a little below the baseline, and leaning less than a letter does, as a
/// hand leans them (about 6°).
const CJK_SCALE: f64 = 1.06;
const CJK_DROP: f64 = 0.03;
const CJK_SLANT: f64 = 0.1;

/// Bound signature work while allowing long personal names.
pub const MAX_SIGNATURE_CHARS: usize = 256;

/// Outlines of a line of existing text at a font size of 1 (em units).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScriptOutline {
    pub contours: Vec<Vec<[f64; 2]>>,
    pub width: f64,
    pub ascent: f64,
    pub descent: f64,
}

impl ScriptOutline {
    /// Layout bounds including glyph overhangs, so previews and PDF appearances never clip ink.
    pub fn bounds(&self) -> [f64; 4] {
        self.contours.iter().flatten().fold([0.0, self.descent, self.width, self.ascent], |mut b, p| {
            b[0] = b[0].min(p[0]);
            b[1] = b[1].min(p[1]);
            b[2] = b[2].max(p[0]);
            b[3] = b[3].max(p[1]);
            b
        })
    }
}

/// One glyph outline in em units, with the baseline at y = 0.
#[derive(Clone, Debug, PartialEq)]
pub struct GlyphOutline {
    pub contours: Vec<Vec<[f64; 2]>>,
    pub width: f64,
    pub bbox: [f64; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlyphError {
    /// This build has no Japanese face: it was built without craft-fonts (`CRAFT_FONTS_DIR`).
    NoFont,
    Missing,
    TooComplex,
}

pub(crate) struct Flatten {
    contours: Vec<Vec<[f64; 2]>>,
    cur: Vec<[f64; 2]>,
    scale: f64,
    /// Horizontal shear applied to every point (x += slant × y), for slanted fallback glyphs.
    slant: f64,
    dx: f64,
    /// How far up every point goes.
    dy: f64,
    points: usize,
    too_complex: bool,
    max_points: usize,
}

impl Flatten {
    pub(crate) fn new(scale: f64) -> Self {
        Self { contours: Vec::new(), cur: Vec::new(), scale, slant: 0.0, dx: 0.0, dy: 0.0, points: 0, too_complex: false, max_points: 4096 }
    }

    fn pt(&self, x: f32, y: f32) -> [f64; 2] {
        let (x, y) = (x as f64 * self.scale, y as f64 * self.scale);
        [self.dx + x + self.slant * y, self.dy + y]
    }

    fn last(&self) -> [f64; 2] {
        self.cur.last().copied().unwrap_or([self.dx, 0.0])
    }

    fn push(&mut self, p: [f64; 2]) {
        if self.points >= self.max_points {
            self.too_complex = true;
            return;
        }
        self.points += 1;
        self.cur.push(p);
    }

    fn close(&mut self) {
        if self.cur.len() > 2 {
            self.contours.push(std::mem::take(&mut self.cur));
        } else {
            self.cur.clear();
        }
    }
}

const STEPS: usize = 8;

impl OutlinePen for Flatten {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        self.push(self.pt(x, y));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.push(self.pt(x, y));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (p0, c, p) = (self.last(), self.pt(cx, cy), self.pt(x, y));
        for i in 1..=STEPS {
            let t = i as f64 / STEPS as f64;
            let u = 1.0 - t;
            self.push([u * u * p0[0] + 2.0 * u * t * c[0] + t * t * p[0], u * u * p0[1] + 2.0 * u * t * c[1] + t * t * p[1]]);
        }
    }

    fn curve_to(&mut self, c0x: f32, c0y: f32, c1x: f32, c1y: f32, x: f32, y: f32) {
        let (p0, c0, c1, p) = (self.last(), self.pt(c0x, c0y), self.pt(c1x, c1y), self.pt(x, y));
        for i in 1..=STEPS {
            let t = i as f64 / STEPS as f64;
            let u = 1.0 - t;
            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            self.push([a * p0[0] + b * c0[0] + c * c1[0] + d * p[0], a * p0[1] + b * c0[1] + c * c1[1] + d * p[1]]);
        }
    }

    fn close(&mut self) {
        Flatten::close(self);
    }
}

/// Whether the face has a glyph for `ch` (a cheap character-map probe, no outline work).
pub fn face_has(bytes: &[u8], ch: char) -> bool {
    FontRef::new(bytes).is_ok_and(|font| font.charmap().map(ch).is_some())
}

/// Return one glyph of `face` (a craft-fonts face), bounded so hostile replacement text cannot
/// allocate unbounded outline data.
pub fn craft_glyph(face: &crate::EmbeddedFace, ch: char) -> Result<GlyphOutline, GlyphError> {
    glyph_in_face(face.bytes, ch)
}

/// Return one glyph of the Japanese document face ([`crate::document_japanese_font`], Shippori
/// Mincho from craft-fonts), bounded so hostile replacement text cannot allocate unbounded
/// outline data. [`GlyphError::NoFont`] when the build has no Japanese face.
pub fn japanese_glyph(ch: char) -> Result<GlyphOutline, GlyphError> {
    let Some(face) = crate::document_japanese_font() else { return Err(GlyphError::NoFont) };
    japanese_glyph_from(face, ch)
}

/// The bounded outline and advance from the explicitly selected craft-fonts face.
/// Uses the same complexity and missing-glyph checks as [`japanese_glyph`].
pub fn japanese_glyph_from(face: &crate::EmbeddedFace, ch: char) -> Result<GlyphOutline, GlyphError> {
    glyph_in_face(face.bytes, ch)
}

fn glyph_in_face(bytes: &[u8], ch: char) -> Result<GlyphOutline, GlyphError> {
    glyph_at(bytes, 0, &[], ch)
}

/// Return one glyph of face `index` of `bytes` (a font or a collection) at the axis settings
/// `variations` (tag and user units; none for the default instance), bounded like [`japanese_glyph`].
pub fn glyph_at(bytes: &[u8], index: u32, variations: &[([u8; 4], f32)], ch: char) -> Result<GlyphOutline, GlyphError> {
    let Ok(font) = FontRef::from_index(bytes, index) else { return Err(GlyphError::Missing) };
    let at = font.axes().location(variations.iter().map(|(tag, value)| (skrifa::Tag::new(tag), *value)));
    let loc = LocationRef::from(&at);
    let metrics = font.metrics(Size::unscaled(), loc);
    let scale = 1.0 / metrics.units_per_em.max(1) as f64;
    let Some(gid) = font.charmap().map(ch) else { return Err(GlyphError::Missing) };
    let advances = font.glyph_metrics(Size::unscaled(), loc);
    let width = advances.advance_width(gid).unwrap_or(0.0) as f64 * scale;
    if !width.is_finite() || width <= 0.0 || width > 2.0 {
        return Err(GlyphError::Missing);
    }
    outline_at(&font, gid, width, loc)
}

/// Glyph `gid` of `font` in em units with advance `width`, bounded like [`japanese_glyph`].
pub(crate) fn bounded_outline(font: &FontRef, gid: GlyphId, width: f64) -> Result<GlyphOutline, GlyphError> {
    outline_at(font, gid, width, LocationRef::default())
}

fn outline_at(font: &FontRef, gid: GlyphId, width: f64, loc: LocationRef) -> Result<GlyphOutline, GlyphError> {
    let scale = 1.0 / font.metrics(Size::unscaled(), loc).units_per_em.max(1) as f64;
    let Some(glyph) = font.outline_glyphs().get(gid) else { return Err(GlyphError::Missing) };
    let mut pen = Flatten::new(scale);
    let _ = glyph.draw(DrawSettings::unhinted(Size::unscaled(), loc), &mut pen);
    finished(pen, width)
}

/// The glyph `pen` has drawn, with its box; an error when it is too complex to keep.
pub(crate) fn finished(mut pen: Flatten, width: f64) -> Result<GlyphOutline, GlyphError> {
    pen.close();
    if pen.too_complex || pen.contours.len() > 256 {
        return Err(GlyphError::TooComplex);
    }
    let mut bbox = [0.0, 0.0, width, 0.0];
    let mut any = false;
    for p in pen.contours.iter().flatten() {
        if !p[0].is_finite() || !p[1].is_finite() {
            return Err(GlyphError::Missing);
        }
        if !any {
            bbox = [p[0], p[1], p[0], p[1]];
            any = true;
        } else {
            bbox[0] = bbox[0].min(p[0]);
            bbox[1] = bbox[1].min(p[1]);
            bbox[2] = bbox[2].max(p[0]);
            bbox[3] = bbox[3].max(p[1]);
        }
    }
    Ok(GlyphOutline { contours: pen.contours, width, bbox })
}

/// The face of Chinese in a typed signature: a Kai, as a brush or pen writes (LXGW WenKai). `None` in a build without one.
pub fn signature_kai() -> Option<&'static crate::EmbeddedFace> {
    crate::CRAFT_FONTS.iter().find(|f| f.has_script("Hans") && crate::installed::look(f.family) == Some(crate::installed::Look::Kai))
}

/// The face a typed signature draws a CJK character in: [`signature_kai`], else the first other one that has it. `None` for
/// characters that no CJK face has, and in a build without them.
fn cjk_face(c: char) -> Option<&'static crate::EmbeddedFace> {
    let (own, other) = crate::document_cjk_fonts_for_style(true, false, crate::is_hangul(c));
    signature_kai().into_iter().chain(own).chain(other).find(|f| face_has(f.bytes, c))
}

/// The first character of `text` (other than white space) that none of the fonts of typed signatures has a glyph for (the
/// script font, Inter, and a Kai face for Chinese): [`script_outline`] would leave it out. `None` when they can draw all
/// of them.
pub fn script_missing(text: &str) -> Option<char> {
    let font = FontRef::new(DANCING_SCRIPT).ok()?;
    let charmap = font.charmap();
    let fallback = FontRef::new(INTER_REGULAR).ok();
    let fallback_map = fallback.as_ref().map(|f| f.charmap());
    text.chars().find(|c| {
        !c.is_whitespace() && charmap.map(*c).is_none() && fallback_map.as_ref().and_then(|m| m.map(*c)).is_none() && cjk_face(*c).is_none()
    })
}

/// A face that draws the characters of a typed signature the script font lacks, and how: its em against the script's, how
/// far it leans and how far it is raised.
struct Beside<'a> {
    font: FontRef<'a>,
    em: f64,
    slant: f64,
    dy: f64,
}

impl<'a> Beside<'a> {
    fn new(font: FontRef<'a>, scale: f64, slant: f64, dy: f64) -> Self {
        let em = scale / font.metrics(Size::unscaled(), LocationRef::default()).units_per_em.max(1) as f64;
        Self { font, em, slant, dy }
    }

    /// Draws `ch` and moves the pen past it. `false` when the face lacks it.
    fn draw(&self, ch: char, pen: &mut Flatten) -> bool {
        let Some(gid) = self.font.charmap().map(ch) else { return false };
        (pen.scale, pen.slant, pen.dy) = (self.em, self.slant, self.dy);
        if let Some(g) = self.font.outline_glyphs().get(gid) {
            let _ = g.draw(DrawSettings::unhinted(Size::unscaled(), LocationRef::default()), pen);
            pen.close();
        }
        pen.dx += self.font.glyph_metrics(Size::unscaled(), LocationRef::default()).advance_width(gid).unwrap_or(0.0) as f64 * self.em;
        true
    }
}

/// The outlines of `text` in the script font. Characters it lacks (Cyrillic, Greek, …) are drawn
/// from Inter, slanted and scaled to the script's capital height, and Chinese from a Kai face; characters no font has are
/// skipped (check [`script_missing`] first where nobody sees a preview). Over-limit input returns
/// an empty outline instead of a silently truncated signature.
pub fn script_outline(text: &str) -> ScriptOutline {
    if text.chars().take(MAX_SIGNATURE_CHARS + 1).count() > MAX_SIGNATURE_CHARS {
        return ScriptOutline::default();
    }
    let Ok(font) = FontRef::new(DANCING_SCRIPT) else { return ScriptOutline::default() };
    let loc = LocationRef::default();
    let metrics = font.metrics(Size::unscaled(), loc);
    let scale = 1.0 / metrics.units_per_em.max(1) as f64;
    // Inter, scaled so its capitals are as tall as the script's.
    let inter = FontRef::new(INTER_REGULAR).ok().map(|f| {
        let m = f.metrics(Size::unscaled(), loc);
        let em = 1.0 / m.units_per_em.max(1) as f64;
        let ratio = match (metrics.cap_height, m.cap_height) {
            (Some(ours), Some(theirs)) if ours > 0.0 && theirs > 0.0 => (ours as f64 * scale) / (theirs as f64 * em),
            _ => 1.0,
        };
        let ratio = if ratio.is_finite() { ratio.clamp(0.5, 2.0) } else { 1.0 };
        Beside::new(f, ratio, FALLBACK_SLANT, 0.0)
    });
    let script = Beside::new(font, 1.0, 0.0, 0.0);
    let mut pen = Flatten::new(scale);
    // The 4096-point budget is for one untrusted document glyph (japanese_glyph), not a
    // whole signature in our bundled font. Keep a separate bounded budget for the line.
    pen.max_points = 262_144;
    for ch in text.chars() {
        if script.draw(ch, &mut pen) || inter.as_ref().is_some_and(|inter| inter.draw(ch, &mut pen)) {
            continue;
        }
        if let Some(font) = cjk_face(ch).and_then(|face| FontRef::from_index(face.bytes, face.index).ok()) {
            Beside::new(font, CJK_SCALE, CJK_SLANT, -CJK_DROP).draw(ch, &mut pen);
        }
    }
    pen.close();
    if pen.too_complex {
        return ScriptOutline::default();
    }
    ScriptOutline { contours: pen.contours, width: pen.dx, ascent: metrics.ascent as f64 * scale, descent: metrics.descent as f64 * scale }
}

#[cfg(test)]
mod tests {
    #[test]
    fn long_names_keep_every_glyph_with_bounded_outline_work() {
        let text = "Alexandria Catherine Elizabeth Montgomery-Wellington";
        let o = super::script_outline(text);
        let expected: usize = text.chars().map(|c| super::script_outline(&c.to_string()).contours.len()).sum();
        assert_eq!(o.contours.len(), expected, "the entire name must be drawn");
        let max_x = o.contours.iter().flatten().map(|p| p[0]).fold(0.0, f64::max);
        assert!(max_x > o.width - 0.5, "ink reaches the last letter: {max_x} / {}", o.width);
        assert!(!super::script_outline(&"W".repeat(super::MAX_SIGNATURE_CHARS)).contours.is_empty());
        assert!(super::script_outline(&"W".repeat(super::MAX_SIGNATURE_CHARS + 1)).contours.is_empty());
    }

    /// Issue #846: Cyrillic (and Greek) names come out of the fallback face instead of vanishing.
    #[test]
    fn cyrillic_and_greek_names_are_drawn_from_the_fallback_face() {
        for name in ["Саша Дермановић", "Љубица Ђорђевић", "Ђурђа Џаковић", "Νίκος"] {
            let o = super::script_outline(name);
            let letters = name.chars().filter(|c| !c.is_whitespace()).count();
            assert!(o.contours.len() >= letters, "{name}: {} contours for {letters} letters", o.contours.len());
            for ch in name.chars().filter(|c| !c.is_whitespace()) {
                let one = super::script_outline(&ch.to_string());
                assert!(!one.contours.is_empty() && one.width > 0.0, "{name}: {ch} has no outline");
            }
            let [_, bottom, right, top] = o.bounds();
            assert!(right <= o.width + 0.5 && top <= o.ascent + 0.2 && bottom >= o.descent - 0.2, "{name}: {:?}", o.bounds());
        }
        // Capitals from the fallback are about as tall as the script's.
        let cap = |c: &str| super::script_outline(c).contours.iter().flatten().map(|p| p[1]).fold(0.0, f64::max);
        let (latin, cyrillic) = (cap("H"), cap("Н"));
        assert!((cyrillic / latin - 1.0).abs() < 0.2, "Н {cyrillic} vs H {latin}");
        // Mixed names keep every letter, in order: the Cyrillic follows the Latin.
        let mixed = super::script_outline("Ana Ана");
        let latin_only = super::script_outline("Ana ");
        assert!(mixed.width > latin_only.width + 0.5, "{} vs {}", mixed.width, latin_only.width);
    }

    #[test]
    fn missing_script_glyphs_are_named() {
        assert_eq!(super::script_missing("Ada Lovelace-King"), None);
        assert_eq!(super::script_missing("Zoë Ñúñez"), None);
        // Chinese comes from the Kai face, in a build that has it.
        let han = |c| if crate::cjk_has(c) { None } else { Some(c) };
        assert_eq!(super::script_missing("Ada 张三"), han('张'));
        assert_eq!(super::script_missing("张三\u{fdd0}"), han('张').or(Some('\u{fdd0}')));
        // Cyrillic and Greek come from the Inter fallback (#963), so they aren't missing.
        assert_eq!(super::script_missing("Саша Дермановић Νίκος"), None);
        assert_eq!(super::script_missing("Саша \u{fdd0}"), Some('\u{fdd0}'));
        assert_eq!(super::script_missing(" \t"), None);
    }

    /// A Chinese name is drawn whole, in the Kai face, about as tall as the script's capitals and on their baseline, and
    /// Latin beside it stays the script's.
    #[test]
    fn a_chinese_name_is_drawn_from_the_kai_face() {
        if !crate::cjk_has('张') {
            eprintln!("skipping: built without craft-fonts (set CRAFT_FONTS_DIR)");
            assert!(super::script_outline("张三").contours.is_empty());
            return;
        }
        assert!("张三欧阳·娜".chars().filter(|c| *c != '·').all(|c| super::cjk_face(c).is_some_and(|f| f.family.contains("WenKai"))));
        // A character the Kai face lacks comes from another.
        assert!(super::cjk_face('한').is_some_and(|f| !f.family.contains("WenKai")));
        let ink = |text: &str| {
            let o = super::script_outline(text);
            let ys = || o.contours.iter().flatten().map(|p| p[1]);
            (o.contours.len(), o.width, ys().fold(f64::MAX, f64::min), ys().fold(f64::MIN, f64::max))
        };
        let ((_, _, _, cap), (count, width, bottom, top)) = (ink("H"), ink("张三"));
        assert!(count >= 2 && (1.9..2.3).contains(&width), "{count} {width}");
        assert!(top > cap && top < 1.35 * cap && bottom < 0.0 && bottom > -0.25, "{bottom}..{top} beside capitals of {cap}");
        let (latin, mixed) = (ink("Li "), ink("Li 张三"));
        assert_eq!((mixed.0, (mixed.1 - latin.1 - width).abs() < 1e-9), (latin.0 + count, true), "nothing is left out");
        // Every character of a long name, and not one of a text too long to draw.
        assert!(!super::script_outline(&"爱新觉罗".repeat(10)).contours.is_empty());
    }

    #[test]
    fn a_name_becomes_outlines() {
        let o = super::script_outline("Ada L.");
        assert!(o.contours.len() >= 5, "{}", o.contours.len());
        assert!(o.width > 1.0 && o.width < 6.0, "{}", o.width);
        assert!(o.ascent > 0.5 && o.descent < 0.0);
        let max_x = o.contours.iter().flatten().map(|p| p[0]).fold(0.0, f64::max);
        assert!(max_x <= o.width + 0.2);
        assert!(super::script_outline("").contours.is_empty());
    }

    #[test]
    fn japanese_glyphs_come_from_craft_fonts() {
        if crate::document_japanese_font().is_none() {
            eprintln!("skipping the glyph checks: built without craft-fonts (set CRAFT_FONTS_DIR)");
            assert_eq!(super::japanese_glyph('こ'), Err(super::GlyphError::NoFont));
            return;
        }
        for ch in "日本語の文字こ".chars() {
            let g = super::japanese_glyph(ch).expect("craft-fonts face has the Japanese glyph");
            assert!(g.width > 0.2 && g.width < 2.0);
            assert!(!g.contours.is_empty());
        }
        assert_eq!(super::japanese_glyph('\u{1f4a9}'), Err(super::GlyphError::Missing));
    }
}
