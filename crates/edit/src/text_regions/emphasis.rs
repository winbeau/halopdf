//! Bold and italic letters. A family that has them gives them: a font of the page, or one installed that a document may carry.
//! Most Chinese fonts have neither. Their own letters are then drawn with an outline that makes them heavier, or leaning,
//! which is what Word writes too: the letters and their widths stay, and what was done is told from the page again and can
//! be taken back ([`TextLine::thickened`], [`TextLine::leaning`]).

use std::collections::{HashMap, HashSet};

use halopdf_content::Matrix;
use halopdf_fonts::EmbeddedFace;
use halopdf_fonts::installed::{in_style, same_family};

use super::super::interp::{OUTLINE, leaning, leant, straight};
use super::styled::{FontResolver, page_font_metrics};
use super::{Dict, Document, Object, TextBlock, TextLine, source_family, strip_subset_tag};

/// Bold, and italic.
type Style = (bool, bool);

/// Where the letters of some styled runs come from.
#[derive(Default)]
pub(super) struct Emphasis {
    /// Drawn from an installed face, by run.
    pub(super) faces: HashMap<usize, &'static EmbeddedFace>,
    /// Drawn with an outline: the letters of a Type 3 font, which those of an installed face become, take none from the page.
    pub(super) outlined: HashSet<usize>,
    /// In another font than the page has them in, so their widths are that font's.
    pub(super) refitted: HashSet<usize>,
    /// Whether only the fonts of the page are looked through.
    pub(super) on_page: bool,
    /// Letters that were to lose their bold or italic kept it, in their own font.
    pub(super) kept: bool,
}

/// `line`, the first of paragraph `block`, as `text` in it is set all bold or not and italic or not. The font it is in then
/// is one of the page's, or a standard one that is added to `fonts`.
pub(in crate::text) fn emphasised(
    (doc, fonts): (&mut Document, &mut Dict),
    (block, lines, line): (&TextBlock, &[TextLine], &TextLine),
    wanted: Style,
    text: &str,
) -> TextLine {
    let mut resources = Dict::new();
    resources.set(b"Font".to_vec(), Object::Dict(fonts.clone()));
    let (_, mut metrics) = page_font_metrics(doc, &resources, block, lines);
    let mut out = Emphasis { on_page: true, ..Emphasis::default() };
    let mut run = [line.clone()];
    FontResolver::new(doc, fonts, &mut metrics).emphasise(&mut run, (0, wanted), text, None, &mut out);
    let [run] = run;
    run
}

/// A font to draw letters in.
enum Font {
    Own,
    Page(String),
    Installed(&'static EmbeddedFace),
}

/// The name of a bold font of the family of `font`, or of one that isn't bold.
pub(in crate::text) fn weighted_name(font: &str, bold: bool) -> String {
    let name = strip_subset_tag(font);
    if !bold {
        let plain = name.strip_suffix(",Bold").or(name.strip_suffix("-Bold")).or(name.strip_suffix("Bold"));
        return plain.filter(|plain| !plain.is_empty()).map_or(name.to_owned(), |plain| plain.to_owned());
    }
    match name.strip_suffix("Regular").or(name.strip_suffix("Roman")) {
        Some(plain) if plain.ends_with(['-', ',']) => format!("{plain}Bold"),
        _ if name.contains(['-', ',']) => format!("{name}Bold"),
        _ => format!("{name},Bold"),
    }
}

impl FontResolver<'_> {
    /// What the font resource `name` is, whatever the page does to its letters.
    fn style_of(&self, name: &str) -> Option<Style> {
        self.metrics.get(name).map(|m| (m.bold, m.italic))
    }

    fn is_type3(&self, name: &str) -> bool {
        self.fonts.get(name.as_bytes()).and_then(|f| self.doc.dict(f)).is_some_and(|f| f.name(b"Subtype") == Some(b"Type3"))
    }

    /// A font of the family of `line` that is `style` and shows all of `text`.
    fn in_family(&mut self, line: &TextLine, style: Style, text: &str, on_page: bool) -> Option<Font> {
        if self.style_of(&line.font) == Some(style) {
            return Some(Font::Own);
        }
        let fits = |m: &halopdf_fonts::pdf::Metrics| (m.bold, m.italic) == style && same_family(&m.base_font, &line.base_font);
        let named: Vec<String> = self.metrics.iter().filter(|(_, m)| fits(m)).map(|(name, _)| name.clone()).collect();
        if let Some(name) = named.into_iter().find(|name| self.shows(name, text)) {
            return Some(Font::Page(name));
        }
        // Letters whose shapes depend on one another need more of a font than their outlines.
        if on_page || halopdf_fonts::source_shaping::required(text) {
            return None;
        }
        let face = in_style(&line.base_font, style.0, style.1)?;
        text.chars().filter(|c| !c.is_whitespace()).all(|c| halopdf_fonts::face_has(face.bytes, c)).then_some(Font::Installed(face))
    }

    /// One of the standard fonts, which are not embedded: a viewer has each family of them in all styles.
    fn is_standard(&self, line: &TextLine) -> bool {
        let font = self.fonts.get(line.font.as_bytes()).and_then(|f| self.doc.dict(f));
        let embedded = font.as_ref().is_some_and(|f| f.contains(b"FontDescriptor") || f.contains(b"DescendantFonts"));
        let name = strip_subset_tag(&line.base_font);
        !embedded
            && ["Helvetica", "Times-", "TimesNewRoman", "Courier", "Arial"].iter().any(|known| name.starts_with(known))
            && !self.is_type3(&line.font)
    }

    /// Makes run `index` of `lines`, which `text` is set as, bold or not and italic or not as `wanted`. The runs it
    /// can't do that for take the standard font that is the most like theirs, or stay as they are on the page when that is
    /// given, as `own`.
    pub(super) fn emphasise(
        &mut self,
        lines: &mut [TextLine],
        (index, wanted): (usize, Style),
        text: &str,
        own: Option<&TextLine>,
        out: &mut Emphasis,
    ) {
        let Some(line) = lines.get_mut(index) else { return };
        // Without what an edit, or another program, did for it before.
        let had = line.outline();
        line.upright_and_plain();
        (line.bold, line.italic) = wanted;
        let own_font = line.font.clone();
        let mut styles = vec![wanted, (wanted.0, false), (false, wanted.1), (false, false)];
        styles.dedup();
        let mut found = if self.is_standard(line) {
            None
        } else {
            styles.into_iter().find_map(|style| Some((style, self.in_family(line, style, text, out.on_page)?)))
        };
        let type3 = self.is_type3(&line.font);
        if out.on_page && type3 {
            // Its letters take no outline from the page, and are not drawn anew here.
            found = found.filter(|(style, _)| wanted.0 == style.0);
        }
        if found.is_none() && type3 && !wanted.0 && !out.on_page {
            // Letters drawn bold for the page, whose plain ones are gone from it: looked for anew, as when they were typed.
            (line.base_font, line.font, line.face) = (weighted_name(&line.base_font, false), String::new(), None);
            out.refitted.insert(index);
            return;
        }
        if let Some(own) = own.filter(|_| found.is_none() && !self.is_standard(line)) {
            out.kept |= (own.bold && !wanted.0) || (own.italic && !wanted.1);
            line.lettered_like(own);
            out.refitted.remove(&index);
            return;
        }
        let Some((style, font)) = found else {
            let base = source_family(&line.base_font).base_font(wanted.0, wanted.1);
            let name = format!("PCRange{}", base.replace('-', ""));
            self.add_standard(&name, base);
            (line.font, line.base_font, line.face) = (name, base.to_owned(), None);
            return;
        };
        match font {
            Font::Own => {}
            Font::Page(name) => {
                if let Some(m) = self.metrics.get(&name) {
                    line.base_font = m.base_font.clone();
                }
                (line.font, line.face) = (name, None);
                out.refitted.insert(index);
            }
            Font::Installed(face) => {
                out.faces.insert(index, face);
                out.refitted.insert(index);
            }
        }
        if wanted.0 && !style.0 {
            if out.faces.contains_key(&index) || self.is_type3(&line.font) {
                out.outlined.insert(index);
            } else {
                let size = line.origin.state.font.as_ref().map_or(line.size, |(_, size)| *size);
                let m = straight(&Matrix(line.origin.tm));
                // One that was there stays as thick as it was.
                let ems = had.filter(|_| line.font == own_font).unwrap_or(OUTLINE);
                line.origin.state.thicken(ems * size.abs() * m.0[2].hypot(m.0[3]));
            }
        }
        if wanted.1 && !style.1 {
            let whole = Matrix(line.origin.tm).then(&Matrix(line.origin.ctm));
            line.origin.tm = leant(&Matrix(line.origin.tm), leaning(&whole)).0;
        }
    }

    /// Adds the standard font `base` under the name `name`.
    fn add_standard(&mut self, name: &str, base: &str) {
        let mut font = Dict::new();
        font.set(b"Type".to_vec(), Object::name("Font"));
        font.set(b"Subtype".to_vec(), Object::name("Type1"));
        font.set(b"BaseFont".to_vec(), Object::name(base));
        font.set(b"Encoding".to_vec(), Object::name("WinAnsiEncoding"));
        self.metrics.entry(name.to_owned()).or_insert_with(|| super::Metrics::from_dict(self.doc, &font));
        self.fonts.set(name.as_bytes().to_vec(), Object::Dict(font));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bold_name_is_of_the_same_family_and_back() {
        for (name, bold) in [
            ("ABCDEF+STSongti-SC-Regular", "STSongti-SC-Bold"),
            ("SimSun", "SimSun,Bold"),
            ("LXGWWenKaiLite-Regular", "LXGWWenKaiLite-Bold"),
            ("Foo-Light", "Foo-LightBold"),
        ] {
            assert_eq!(weighted_name(name, true), bold);
            assert!(same_family(name, bold), "{name}");
            assert!(same_family(&weighted_name(bold, false), name), "{bold}");
        }
        assert_eq!(weighted_name("Bold", false), "Bold");
    }
}
