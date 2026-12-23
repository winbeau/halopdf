//! The format of text as something to take and to give: what Format painter takes and gives, Clear formatting, and the page as
//! a change of format would make it, to show before the change is made.

use std::ops::Range;
use std::sync::Arc;

use halopdf_edit::{AddedText, FormatNote, TextPaint};
use halopdf_render::{RenderConfig, RenderedPage};

use crate::document::EditNotice;
use crate::edit::EditCtx;
use crate::session::run_checked_edit;
use crate::text_script::Script;
use crate::{Document, Edit, guard};

/// A paragraph of a page and the bytes of its text a change of format is for. The text is what the paragraph is to say, which
/// can be more than the page has while it is being typed.
#[derive(Clone, Debug, PartialEq)]
pub struct TextPlace {
    pub page: usize,
    pub block: usize,
    pub text: String,
    pub range: Range<usize>,
}

impl TextPlace {
    pub(crate) fn as_edit(&self) -> halopdf_edit::Place<'_> {
        halopdf_edit::Place { page: self.page, block: self.block, draft: &self.text, range: &self.range }
    }

    /// The place with the superscript and subscript characters of its range as plain ones.
    fn without_scripts(&self) -> TextPlace {
        let plain = |c: char| Script::Super.plain(c).or_else(|| Script::Sub.plain(c)).unwrap_or(c);
        let part = |range: Range<usize>| self.text.get(range).unwrap_or_default();
        let (before, after) = (part(0..self.range.start), part(self.range.end..self.text.len()));
        let own: String = part(self.range.clone()).chars().map(plain).collect();
        let range = before.len()..before.len() + own.len();
        TextPlace { text: format!("{before}{own}{after}"), range, ..self.clone() }
    }
}

impl Edit {
    /// Takes the format off the letters at `place` ([`Edit::ClearTextFormat`]), superscripts and subscripts too.
    pub fn clear_text_format(place: &TextPlace) -> Edit {
        Edit::ClearTextFormat { place: place.without_scripts() }
    }
}

/// What a change of format makes of a page, worked out on a copy of the document: nothing of it is in the document, its
/// history or its recovery copy.
pub struct FormatPreview {
    cos: halopdf_cos::Document,
    config: RenderConfig,
    page: usize,
}

impl FormatPreview {
    /// The name the page gives the font file `bytes`, which it takes in.
    pub fn font_name(&mut self, bytes: &[u8]) -> Option<String> {
        guard(|| halopdf_edit::text::register_text_font(&mut self.cos, self.page, bytes).ok()).ok().flatten()
    }

    /// The page once `edits` are made one after another, at `scale`. Slow: for a background thread.
    pub fn render(mut self, edits: &[Edit], scale: f32) -> Result<RenderedPage, String> {
        guard(move || {
            for edit in edits {
                run_checked_edit(&mut self.cos, edit, &mut EditCtx::new(None, 0)).map_err(|e| e.to_string())?;
            }
            let bytes = halopdf_cos::write_incremental(&self.cos, &halopdf_cos::SaveOptions::default()).map_err(|e| e.to_string())?;
            crate::text_preview::render_one(&Arc::new(bytes), &self.config, self.page, scale)
        })?
    }
}

impl Document {
    /// How the letters at `place` are set, to give to others ([`Edit::PaintText`]): as the first of them, or at a caret as the
    /// one before it. All of a paragraph gives its alignment and line spacing too.
    pub fn text_paint(&self, place: &TextPlace) -> Option<TextPaint> {
        let editor = self.editor.as_ref()?;
        guard(|| halopdf_edit::text_paint(&editor.cos, place.as_edit()).ok()).ok().flatten()
    }

    /// The format of added text `text` of `page`, to give to others.
    pub fn added_paint(&self, page: usize, text: &AddedText) -> Option<TextPaint> {
        let editor = self.editor.as_ref()?;
        guard(|| halopdf_edit::added_paint(&editor.cos, page, text)).ok()
    }

    /// Added text `text` of `page` with the format `paint`, and what it can't take of that.
    pub fn painted_added(&self, page: usize, text: &AddedText, paint: &TextPaint) -> Option<(AddedText, Vec<FormatNote>)> {
        let editor = self.editor.as_ref()?;
        guard(|| halopdf_edit::painted_added(&editor.cos, page, text, paint)).ok()
    }

    /// `page` as it is now, for what a change of format would make of it.
    pub fn format_preview(&self, page: usize) -> Option<FormatPreview> {
        let editor = self.editor.as_ref()?;
        Some(FormatPreview { cos: editor.cos.clone(), config: self.config.clone(), page })
    }
}

/// What a change of format left out, as what the edit has to say.
pub(crate) fn notices(notes: Vec<FormatNote>) -> impl Iterator<Item = EditNotice> {
    notes.into_iter().map(EditNotice::Format)
}

/// `note` as English says it.
pub(crate) fn note_text(note: FormatNote) -> &'static str {
    match note {
        FormatNote::StyleKept => "some letters stay bold or italic: the plain font of their family is neither in the document nor on this computer",
        FormatNote::FontGone => "the copied font is no longer in the document, so the text kept its own",
        FormatNote::FontKept => "text that is turned or runs from right to left keeps its font",
        FormatNote::ParagraphKept => "the paragraph kept its alignment and line spacing",
        FormatNote::NoLinesOnScan => "text on a scan can't be underlined or struck through yet",
        FormatNote::NoLinesOnAdded => "added text can't be underlined or struck through yet",
        FormatNote::NearestFont => "added text can't use this font, so it took the most similar standard one",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_become_plain_characters_in_the_range_alone() {
        let text = "x² and H₂O and y³".to_owned();
        let range = text.find("and H").unwrap()..text.len();
        let plain = TextPlace { page: 0, block: 0, range, text }.without_scripts();
        assert_eq!((plain.text.as_str(), &plain.text[plain.range.clone()]), ("x² and H2O and y3", "and H2O and y3"));
    }
}
