//! How the text is set that the formatting controls act on, as one value: what the ribbon and the panel show, and what
//! can be given to other text. It is worked out from the target alone, so whoever asks gets the same answer.

use halopdf_engine::text_script::Script;
use halopdf_engine::{FontFamily, TextAlign, TextFormat, TextLine};

use super::{BaselinePosition, Target};

/// How a text is set: its letters, and the paragraph they are in.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Format {
    /// The letters: the selected ones, or at a caret what a letter typed there gets. A value that differs among them is
    /// `None`.
    pub text: TextFormat,
    /// The name of their font as the font box shows it.
    pub font: Option<String>,
    /// The standard family their font is most like.
    pub family: Option<FontFamily>,
    pub script: BaselinePosition,
    pub align: TextAlign,
    /// As a multiple of the size; 0 is the paragraph's own. `None` for text that has none to set.
    pub line_spacing: Option<f64>,
    /// In points, beyond the paragraph's own.
    pub paragraph_spacing: f64,
}

impl Format {
    /// Whether all of the letters are bold, and italic.
    pub(crate) fn weight(&self) -> (bool, bool) {
        (self.text.bold == Some(true), self.text.italic == Some(true))
    }

    /// How `target` is set. `sources` are the fonts of its page, by resource and face.
    pub(crate) fn of(target: &Target, sources: &[(String, String)]) -> Self {
        let look = target.look();
        let extras = target.extras();
        let paragraphs = target.paragraphs();
        let typed = match target {
            Target::Paragraph(ed) => ed.typing().and_then(|typing| typing.script),
            _ => None,
        };
        let is = |script| {
            typed == Some(script) || paragraphs.as_ref().is_some_and(|p| halopdf_engine::text_script::is_in(p.text, p.selection.as_ref(), script))
        };
        let script = if is(Script::Super) {
            BaselinePosition::Superscript
        } else if is(Script::Sub) {
            BaselinePosition::Subscript
        } else {
            BaselinePosition::Normal
        };
        let (text, font, family) = match target {
            Target::Paragraph(ed) => ed.letters(sources),
            Target::Draft(_) | Target::Added { .. } | Target::Armed(_) => {
                let face = |resource: &String| sources.iter().find(|(own, _)| own == resource).map(|(_, face)| face.clone());
                let font = look.font_resource.as_ref().and_then(face).unwrap_or_else(|| look.family.label().to_string());
                // A document font has its own style.
                let styled = look.font_resource.is_none();
                let text = TextFormat {
                    font: look.font_resource.clone().map(|resource| (resource, font.clone())),
                    size: Some(look.size),
                    color: Some(look.color),
                    bold: Some(look.bold && styled),
                    italic: Some(look.italic && styled),
                    underline: Some(false),
                    strike: Some(false),
                    char_spacing: Some(look.char_spacing),
                    scale: Some(100.0),
                };
                (text, Some(font), Some(look.family))
            }
        };
        Format {
            text,
            font,
            family,
            script,
            align: paragraphs.as_ref().map_or(look.align, |p| p.shown(look)),
            line_spacing: extras.map(|e| e.line_spacing),
            paragraph_spacing: extras.map_or(0.0, |e| e.paragraph_spacing),
        }
    }
}

/// The name of a run's font as the font box lists it: its face among the page's fonts (`sources`), the standard family
/// for a font named after one, or else its own. `name` is that of the letters' font: letters in several weights of one
/// share less of a name than the run's.
pub(crate) fn font_name(line: &TextLine, name: &str, sources: &[(String, String)], family: FontFamily) -> String {
    let whole = name == halopdf_engine::strip_subset_tag(&line.base_font);
    if let Some((_, face)) = sources.iter().find(|(resource, face)| whole && (*resource == line.font || face == name)) {
        return face.clone();
    }
    let lower = name.to_ascii_lowercase();
    if ["times", "serif", "roman", "courier", "helvetica", "arial"].iter().any(|s| lower.contains(s)) {
        return family.label().to_string();
    }
    if name.is_empty() { tl!("Keep source fonts").to_string() } else { name.to_string() }
}
