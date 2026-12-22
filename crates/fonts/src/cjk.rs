//! CJK characters written into a PDF: which face draws each one, and the clusters (one glyph per
//! character) that [`crate::shaped_text`] turns into Type 3 glyphs. The faces are craft-fonts', and for
//! Chinese a Hei or Song face installed on the machine if the application lets those be used
//! ([`crate::installed`]). A character none of them has is not drawn (callers refuse it by name).

use std::collections::HashSet;
use std::sync::OnceLock;

use skrifa::instance::{LocationRef, Size};
use skrifa::{FontRef, MetadataProvider};

use crate::{CRAFT_FONTS, EmbeddedFace, GlyphError, ShapedCluster, ShapedScript};

/// A face of a CJK script (Japanese, Simplified Chinese or Korean): its place in [`CRAFT_FONTS`], or
/// past its end one of the [`INSTALLED`] ones, so that the glyph ids of different faces never share a
/// cache key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CjkFace(u16);

/// The styles of installed Chinese faces: whether serif (Song, else Hei), whether bold.
const INSTALLED: [(bool, bool); 4] = [(false, false), (false, true), (true, false), (true, true)];

impl CjkFace {
    /// The face's names and bytes.
    pub fn font(self) -> Option<&'static EmbeddedFace> {
        let at = usize::from(self.0);
        CRAFT_FONTS.get(at).or_else(|| {
            let (serif, bold) = *INSTALLED.get(at.checked_sub(CRAFT_FONTS.len())?)?;
            crate::installed::stand_ins("", serif, bold).first().copied()
        })
    }

    /// The installed Chinese face of a style, if there is one and it may be used.
    fn installed(serif: bool, bold: bool) -> Option<Self> {
        let at = CRAFT_FONTS.len() + INSTALLED.iter().position(|style| *style == (serif, bold))?;
        let face = Self(u16::try_from(at).ok()?);
        face.font().map(|_| face)
    }

    fn of(face: &EmbeddedFace) -> Option<Self> {
        let at = CRAFT_FONTS.iter().position(|f| std::ptr::eq(f, face))?;
        u16::try_from(at).ok().map(Self)
    }

    /// The parsed face, once per face.
    pub(crate) fn sfnt(self) -> Option<&'static FontRef<'static>> {
        static PARSED: OnceLock<Vec<OnceLock<Option<FontRef<'static>>>>> = OnceLock::new();
        let all = PARSED.get_or_init(|| (0..CRAFT_FONTS.len() + INSTALLED.len()).map(|_| OnceLock::new()).collect());
        all.get(usize::from(self.0))?
            .get_or_init(|| {
                let face = self.font()?;
                FontRef::from_index(face.bytes, face.index).ok()
            })
            .as_ref()
    }

    fn has(self, c: char) -> bool {
        self.sfnt().is_some_and(|font| font.charmap().map(c).is_some_and(|glyph| glyph.to_u32() != 0))
    }
}

/// Every craft-fonts face of a CJK script, in manifest order. Empty without craft-fonts.
fn faces() -> &'static [CjkFace] {
    static FACES: OnceLock<Vec<CjkFace>> = OnceLock::new();
    FACES.get_or_init(|| {
        CRAFT_FONTS.iter().filter(|f| ["Jpan", "Hans", "Kore"].into_iter().any(|script| f.has_script(script))).filter_map(CjkFace::of).collect()
    })
}

/// Whether some craft-fonts CJK face has a glyph for `c` (Han ideographs, CJK punctuation, full-width
/// forms, kana, Hangul and the symbols those faces carry).
pub fn cjk_has(c: char) -> bool {
    faces().iter().any(|face| face.has(c))
}

/// Hangul: the syllables, the jamo and the compatibility and half-width jamo.
pub fn is_hangul(c: char) -> bool {
    matches!(u32::from(c), 0x1100..=0x11FF | 0x3130..=0x318F | 0xA960..=0xA97F | 0xAC00..=0xD7FF | 0xFFA0..=0xFFDC)
}

/// Whether `text` has Japanese kana.
pub fn has_kana(text: &str) -> bool {
    text.chars().any(|c| matches!(c, '\u{3041}'..='\u{30FF}' | '\u{31F0}'..='\u{31FF}' | '\u{FF66}'..='\u{FF9D}'))
}

/// Which face draws each CJK character of a text. The faces are those of the text's own language
/// first (Korean for text with Hangul, Japanese otherwise) and then the others
/// ([`crate::document_cjk_fonts_for_style`]); before them all, for text with neither kana nor Hangul,
/// the installed Chinese one. When one face has every character of the text, it draws them
/// all, so a text keeps one look; otherwise each character takes the first face that has it.
pub struct CjkPlan {
    order: Vec<CjkFace>,
    one: Option<CjkFace>,
}

impl CjkPlan {
    /// The plan for `text`, in a serif or sans face of the asked weight where there is one.
    pub fn new(text: &str, serif: bool, bold: bool) -> Self {
        let korean = text.chars().any(is_hangul);
        let (own, other) = crate::document_cjk_fonts_for_style(serif, bold, korean);
        let installed = if korean || has_kana(text) { None } else { CjkFace::installed(serif, bold) };
        let order: Vec<CjkFace> = installed.into_iter().chain(own.into_iter().chain(other).filter_map(CjkFace::of)).collect();
        let wanted: HashSet<char> = text.chars().filter(|c| crate::shaped_text::cjk_fallback(*c)).collect();
        let one = if wanted.is_empty() { None } else { order.iter().copied().find(|face| wanted.iter().all(|c| face.has(*c))) };
        Self { order, one }
    }

    /// The face that draws `c`; `None` when no face has it.
    pub fn face_of(&self, c: char) -> Option<CjkFace> {
        self.one.filter(|face| face.has(c)).or_else(|| self.order.iter().copied().find(|face| face.has(c)))
    }

    /// `text` as clusters, one per character, each from the face that draws it.
    /// [`GlyphError::Missing`] when a character has no face.
    pub fn shape(&self, text: &str) -> Result<Vec<ShapedCluster>, GlyphError> {
        text.chars().map(|c| cluster(self.face_of(c).ok_or(GlyphError::Missing)?, c)).collect()
    }
}

/// One character of `face` as a cluster: its glyph and advance, in em units.
fn cluster(face: CjkFace, c: char) -> Result<ShapedCluster, GlyphError> {
    let font = face.sfnt().ok_or(GlyphError::NoFont)?;
    let glyph = font.charmap().map(c).filter(|g| g.to_u32() != 0).ok_or(GlyphError::Missing)?;
    let em = f64::from(font.metrics(Size::unscaled(), LocationRef::default()).units_per_em.max(1));
    let advance = f64::from(font.glyph_metrics(Size::unscaled(), LocationRef::default()).advance_width(glyph).unwrap_or(0.0)) / em;
    Ok(ShapedCluster { script: ShapedScript::Cjk(face), glyphs: vec![(glyph.to_u32(), [0.0, 0.0])], advance, text: c.to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_takes_the_faces_of_its_own_language_and_keeps_one_look() {
        if faces().is_empty() {
            eprintln!("skipping: built without craft-fonts (set CRAFT_FONTS_DIR)");
            assert!(!cjk_has('日') && CjkPlan::new("日本語", false, false).face_of('日').is_none());
            assert_eq!(CjkPlan::new("日", false, false).shape("日"), Err(GlyphError::Missing));
            return;
        }
        let face = |text: &str, c: char, serif: bool| CjkPlan::new(text, serif, false).face_of(c).and_then(CjkFace::font);
        let family = |text: &str, c: char| face(text, c, false).map(|f| f.family);
        // Japanese and Korean text take their own faces, simplified Chinese a Chinese one (the Japanese
        // faces have no 欢).
        assert_eq!(family("日本語", '日'), Some("BIZ UDPGothic"));
        assert_eq!(family("한국어", '한'), Some("NanumGothic"));
        assert!(face("欢迎", '欢', false).is_some_and(|f| f.has_script("Hans")));
        // One Chinese face has all of a mixed text's characters, so it draws them all, 日本 included; the
        // Japanese text alone is drawn in a Japanese face.
        assert!(face("欢迎 日本", '日', false).is_some_and(|f| f.has_script("Hans")));
        assert!(face("日本", '日', false).is_some_and(|f| f.has_script("Jpan")));
        // A serif asks for the Mincho first.
        assert_eq!(face("日本語", '日', true).map(|f| f.family), Some("Shippori Mincho"));
        // No face has a noncharacter.
        assert!(!cjk_has('\u{fdd0}') && CjkPlan::new("日\u{fdd0}", false, false).shape("\u{fdd0}") == Err(GlyphError::Missing));
        let clusters = CjkPlan::new("欢迎", false, false).shape("欢迎").unwrap();
        assert!(clusters.iter().all(|c| c.advance > 0.5 && c.glyphs.len() == 1 && matches!(c.script, ShapedScript::Cjk(_))), "{clusters:?}");
        assert_eq!(clusters.iter().map(|c| c.text.as_str()).collect::<String>(), "欢迎");
        for c in &clusters {
            assert!(!crate::shaped_glyph(c.script, c.glyphs[0].0).unwrap().contours.is_empty());
        }
    }
}
