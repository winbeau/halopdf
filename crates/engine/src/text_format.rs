//! The format of text as something to take and to give: what Format painter takes and gives, Clear formatting, and the page as
//! a change of format would make it, to show before the change is made.

use std::ops::Range;
use std::sync::Arc;

use halopdf_edit::{AddedText, BlockStyle, FormatNote, ParagraphForm, TextBlock, TextLine, TextPaint};
use halopdf_render::{PageInfo, PageRenderer, RenderConfig, RenderRequest, RenderedPage, Tile};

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
    info: PageInfo,
}

/// What of a page a picture shows.
#[derive(Clone, Debug, PartialEq)]
pub enum PictureOf {
    /// These letters of a paragraph, and what stands beside them in their row.
    Letters(TextPlace),
    /// A paragraph, from its first row on.
    Paragraph(TextPlace),
    /// A box of the page (user space).
    Area([f64; 4]),
}

/// How many of the text's letters come before byte `at` of `text`: rows and spaces come and go as it is filled again.
fn letters_before(text: &str, at: usize) -> usize {
    text.char_indices().take_while(|(i, _)| *i < at).filter(|(_, c)| !c.is_whitespace()).count()
}

/// The box of the letters from the `from`th to before the `to`th of a paragraph, as far as they are in the row of the first
/// one, and the box of that row.
fn letters_box(block: &TextBlock, lines: &[TextLine], from: usize, to: usize) -> Option<([f64; 4], [f64; 4])> {
    let union = |a: [f64; 4], b: [f64; 4]| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])];
    let text = &block.editor_text;
    let inked: Vec<usize> = text.char_indices().filter(|(_, c)| !c.is_whitespace()).map(|(at, _)| at).collect();
    let start = *inked.get(from).or(inked.last())?;
    let end = *inked.get(to.saturating_sub(1).max(from)).or(inked.last())?;
    let run = |at: usize| block.spans.iter().find(|(range, _)| range.contains(&at)).and_then(|(range, line)| Some((range, *line, lines.get(*line)?)));
    // A run's letters taken as wide as one another: near enough to look at.
    let x = |at: usize| {
        let (range, _, line) = run(at)?;
        let own = text.get(range.clone())?;
        let share = own.char_indices().take_while(|(i, _)| range.start + i < at).count() as f64 / own.chars().count().max(1) as f64;
        Some(line.rect[0] + share * (line.rect[2] - line.rect[0]))
    };
    let (_, first, _) = run(start)?;
    let row = block.rows.iter().find(|row| row.contains(&first))?;
    let whole = row.iter().filter_map(|i| lines.get(*i)).map(|line| line.rect).reduce(union)?;
    let last = run(end).filter(|(_, line, _)| row.contains(line));
    let right = last.and_then(|(_, _, line)| Some(x(end)? + line.size)).map_or(whole[2], |x| x.min(whole[2]));
    let left = x(start)?;
    Some(([left, whole[1], right.max(left), whole[3]], whole))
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

    /// The page with nothing on it, to show text that isn't on any yet.
    pub fn blank(mut self) -> Self {
        if let Some(page) = halopdf_model::pages(&self.cos).get(self.page) {
            let object = page.obj;
            // A page that can't be changed shows what it has.
            let _ = self.cos.update_dict(object, |page| {
                page.remove(b"Contents");
                page.remove(b"Annots");
            });
        }
        self
    }

    /// What `of` shows once `edits` are made one after another, in a pane of `pane` points on screen, each `density` pixels
    /// wide. Slow: for a background thread.
    pub fn picture(mut self, edits: &[Edit], of: &PictureOf, pane: [f32; 2], density: f32) -> Result<RenderedPage, String> {
        guard(move || {
            // Its own size is shown before the change, so that larger letters look larger.
            let size = self.letter_size(of);
            for edit in edits {
                let mut cx = EditCtx::new(None, 0);
                let mut covered = None;
                match edit {
                    Edit::PaintText { place, .. } => cx.over_scan = self.cover(place.block).unwrap_or_default(),
                    Edit::EditTextBlock { page, block, text, style } => {
                        covered = self.cover(*block).map(|cover| {
                            let style = BlockStyle { cover: cover.cover, color: style.color.or(cover.color), ..style.clone() };
                            Edit::EditTextBlock { page: *page, block: *block, text: text.clone(), style }
                        });
                    }
                    _ => {}
                }
                run_checked_edit(&mut self.cos, covered.as_ref().unwrap_or(edit), &mut cx).map_err(|e| e.to_string())?;
            }
            let (area, scale) = self.area(of, size, pane.map(f64::from)).ok_or("nothing to show")?;
            if let PictureOf::Paragraph(place) = of {
                self.leave_alone(place.block);
            }
            let bytes = halopdf_cos::write_incremental(&self.cos, &halopdf_cos::SaveOptions::default()).map_err(|e| e.to_string())?;
            let pixels = scale * f64::from(density);
            let side = |from: f64, long: f64, most: f32| {
                let most = f64::from(most) * pixels;
                let long = (long * pixels).min(most).max(1.0);
                ((from * pixels).clamp(0.0, (most - long).max(0.0)).round() as u32, long.round().max(1.0) as u32)
            };
            let ((x, w), (y, h)) = (side(area[0], area[2], self.info.width), side(area[1], area[3], self.info.height));
            let request = RenderRequest { page: self.page, scale: pixels as f32, tile: Some(Tile { x, y, w, h }), ..Default::default() };
            let out = PageRenderer::new(Arc::new(bytes), self.config.clone()).render(request);
            out.error.clone().map_or(Ok(out), Err)
        })?
    }

    /// Takes the text that paragraph `block` runs over off the page: only parts of its letters would show between the rows.
    fn leave_alone(&mut self, block: usize) {
        let Ok(blocks) = halopdf_edit::text_blocks(&self.cos, self.page) else { return };
        let Some(own) = blocks.get(block).map(|block| block.rect) else { return };
        let over = |r: [f64; 4]| r[0] < own[2] && r[2] > own[0] && r[1] < own[3] && r[3] > own[1];
        // The last first, so that those before keep their numbers. Text that can't be taken away stays.
        for (at, _) in blocks.iter().enumerate().rev().filter(|(at, other)| *at != block && over(other.rect)) {
            let mut without = self.cos.clone();
            if halopdf_edit::rewrite_block(&mut without, self.page, at, Some(""), &BlockStyle::default()).is_ok() {
                self.cos = without;
            }
        }
    }

    /// What covers the scan under paragraph `block` when its letters are typed over it; `None` for text that isn't on one.
    fn cover(&self, block: usize) -> Option<BlockStyle> {
        let blocks = halopdf_edit::text_blocks(&self.cos, self.page).ok()?;
        let (paper, ink) = crate::scan_colours::sample(&self.cos, &self.info, self.page, blocks.get(block)?)?;
        Some(BlockStyle { cover: Some(paper), color: Some(ink), ..BlockStyle::default() })
    }

    /// The size of the letters that `of` shows.
    fn letter_size(&self, of: &PictureOf) -> f64 {
        match of {
            PictureOf::Letters(place) | PictureOf::Paragraph(place) => {
                halopdf_edit::text_blocks(&self.cos, self.page).ok().and_then(|blocks| Some(blocks.get(place.block)?.size)).unwrap_or(12.0)
            }
            PictureOf::Area(area) => area[3] - area[1],
        }
    }

    /// The part of the page that `of` shows (left, top, width and height as displayed), and how many points on screen one of
    /// its points is.
    fn area(&self, of: &PictureOf, size: f64, [wide, high]: [f64; 2]) -> Option<([f64; 4], f64)> {
        let shown = |r: [f64; 4]| {
            let ([ax, ay], [bx, by]) = (self.info.user_to_view_f64(r[0], r[1]), self.info.user_to_view_f64(r[2], r[3]));
            [ax.min(bx), ay.min(by), ax.max(bx), ay.max(by)]
        };
        // In the middle of the pane, or from its start on where there is no room for all.
        let around = |(from, to): (f64, f64), long: f64| if to - from > long { from - 0.04 * long } else { (from + to - long) / 2.0 };
        match of {
            PictureOf::Letters(place) => {
                let blocks = halopdf_edit::text_blocks(&self.cos, self.page).ok()?;
                let lines = halopdf_edit::text_lines(&self.cos, self.page).ok()?;
                let block = blocks.get(place.block)?;
                let (from, to) = (letters_before(&place.text, place.range.start), letters_before(&place.text, place.range.end));
                let (own, row) = letters_box(block, &lines, from, to)?;
                let (own, row) = (shown(own), shown(row));
                // Letters of a usual size as large as in a headline.
                let scale = (22.0 / size.max(1.0)).clamp(0.8, 2.4).min(high / (row[3] - row[1]).max(1.0) * 0.9);
                // The row alone: parts of those above and below would only show that they are cut off.
                let w = wide / scale;
                Some(([around((own[0], own[2]), w), row[1], w, row[3] - row[1]], scale))
            }
            PictureOf::Paragraph(place) => {
                let blocks = halopdf_edit::text_blocks(&self.cos, self.page).ok()?;
                let own = shown(blocks.get(place.block)?.rect);
                // All of it where its letters stay large enough to look at.
                let (across, down) = (0.94 * wide / (own[2] - own[0]).max(1.0), 0.9 * high / (own[3] - own[1]).max(1.0));
                let scale = across.min(down.max(0.6)).clamp(0.3, 1.4);
                // Not what is below it, which would only be cut off.
                let (w, h) = (wide / scale, (high / scale).min(own[3] - own[1]));
                Some(([around((own[0], own[2]), w), around((own[1], own[3]), h), w, h], scale))
            }
            PictureOf::Area(area) => {
                let own = shown(*area);
                let scale = (0.9 * high / (own[3] - own[1]).max(1.0)).min(0.94 * wide / (own[2] - own[0]).max(1.0)).clamp(0.3, 2.0);
                let (w, h) = (wide / scale, high / scale);
                Some(([around((own[0], own[2]), w), around((own[1], own[3]), h), w, h], scale))
            }
        }
    }
}

impl Document {
    /// How the letters at `place` are set, to give to others ([`Edit::PaintText`]): as the first of them, or at a caret as the
    /// one before it. All of a paragraph gives its alignment and line spacing too.
    pub fn text_paint(&self, place: &TextPlace) -> Option<TextPaint> {
        let editor = self.editor.as_ref()?;
        let paint = |doc: &halopdf_cos::Document, block| halopdf_edit::text_paint(doc, halopdf_edit::Place { block, ..place.as_edit() }).ok();
        guard(|| editor.look(place.page, place.block, paint)).ok().flatten()
    }

    /// How paragraph `block` of `page` is set.
    pub fn paragraph_form(&self, page: usize, block: usize) -> Option<ParagraphForm> {
        let editor = self.editor.as_ref()?;
        guard(|| editor.look(page, block, |doc, block| halopdf_edit::paragraph_form(doc, page, block).ok())).ok().flatten()
    }

    /// How each of the paragraphs `which` of `page` is set.
    pub fn paragraph_forms(&self, page: usize, which: &[usize]) -> Vec<ParagraphForm> {
        let forms = self.editor.as_ref().map(|editor| {
            guard(|| {
                let blocks = editor.text_blocks(page).ok()?;
                let level = |block: &usize| blocks.get(*block).is_none_or(|own| own.frame.is_level());
                if which.iter().all(level) {
                    return halopdf_edit::paragraph_forms(&editor.cos, page, which).ok();
                }
                Some(which.iter().map(|block| self.paragraph_form(page, *block).unwrap_or_default()).collect())
            })
        });
        forms.and_then(|forms| forms.ok().flatten()).unwrap_or_default()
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
        let info = self.info.pages.get(page)?.clone();
        Some(FormatPreview { cos: editor.cos.clone(), config: self.config.clone(), page, info })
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
