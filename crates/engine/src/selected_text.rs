//! Which letters of a page's paragraphs the text layer's glyphs are: what is selected on the page is formatted as text of its
//! paragraphs, without a click on each of them first.
//!
//! The two are read apart, the layer from the page as it is drawn and the paragraphs from its content, so a glyph is found by
//! its place, and by the letters beside it in its row.

use std::ops::Range;

use halopdf_edit::text::TextEditLayout;
use halopdf_edit::{BlockKey, TextBlock, TextLine};
use halopdf_render::{PageInfo, PageText};

use crate::edit::EditCtx;
use crate::session::run_checked_edit;
use crate::{Document, Edit, EditError, guard};

/// How far outside a row's box a glyph's middle still belongs to it, in points.
const SLACK: f32 = 0.5;

/// The label of a change of format in several paragraphs (one of [`crate::BATCH_LABELS`]).
pub const FORMAT_SEVERAL: &str = "Format text";

/// The letters that the glyphs of a page's text layer are, in the paragraphs of [`Document::text_blocks`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageLetters {
    /// For each glyph its paragraph and its bytes in [`TextBlock::editor_text`]. `None` for a space, and for what no
    /// paragraph has.
    places: Vec<Option<(usize, Range<usize>)>>,
    /// Where each letter of each paragraph starts, spaces left out.
    letters: Vec<Vec<usize>>,
    /// Of each of them, where the paragraphs start that a reader sees in it: they are edited together where they stand
    /// close and look alike.
    starts: Vec<Vec<usize>>,
}

/// How changes of its format that are on the page already made a paragraph grow without room for it, in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Grown {
    /// Down, over what is below it.
    pub lower: f64,
    /// And up.
    pub higher: f64,
    /// Over text above it.
    pub over_above: bool,
}

/// Why glyphs aren't text of the page's paragraphs that a change can be made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfit {
    /// Some of them belong to no paragraph: letters of grouped artwork, for one.
    Elsewhere,
    /// They leave out letters between them.
    Apart,
}

/// A letter, and where it is: a byte of its paragraph's text, or a glyph of the layer.
type Letter = (usize, char);

/// A glyph of the layer and the letter of a paragraph it draws, where one is known.
struct Drawn {
    glyph: usize,
    letter: Option<Letter>,
}

/// A row of a paragraph.
struct Row {
    block: usize,
    /// In view space.
    rect: [f32; 4],
    /// Its letters and where they start in the paragraph's text.
    letters: Vec<Letter>,
    /// The glyphs in it, each with a letter it draws.
    glyphs: Vec<Letter>,
}

impl PageLetters {
    /// The letters of `text`, the text layer of the page `info` tells of, in its paragraphs `blocks`, made of `lines`.
    fn of(info: &PageInfo, text: &PageText, blocks: &[TextBlock], lines: &[TextLine]) -> Self {
        let mut rows = rows_of(info, blocks, lines);
        for (n, glyph) in text.glyphs.iter().enumerate().filter(|(_, glyph)| !glyph.text.trim().is_empty()) {
            let (x, y) = ((glyph.rect[0] + glyph.rect[2]) / 2.0, (glyph.rect[1] + glyph.rect[3]) / 2.0);
            let holds = |r: &[f32; 4]| x >= r[0] - SLACK && x <= r[2] + SLACK && y >= r[1] - SLACK && y <= r[3] + SLACK;
            let area = |r: &[f32; 4]| (r[2] - r[0]) * (r[3] - r[1]);
            let Some(row) = rows.iter_mut().filter(|row| holds(&row.rect)).min_by(|a, b| area(&a.rect).total_cmp(&area(&b.rect))) else { continue };
            row.glyphs.extend(glyph.text.chars().filter(|c| !c.is_whitespace()).map(|c| (n, c)));
        }
        let mut places: Vec<Option<(usize, Range<usize>)>> = vec![None; text.glyphs.len()];
        for row in &rows {
            let Some(own) = matched(row, text) else { continue };
            for (glyph, letter) in own.into_iter().filter_map(|drawn| Some((drawn.glyph, drawn.letter?))) {
                let end = letter.0 + letter.1.len_utf8();
                match places.get_mut(glyph) {
                    Some(Some((_, range))) => *range = range.start.min(letter.0)..range.end.max(end),
                    Some(place) => *place = Some((row.block, letter.0..end)),
                    None => {}
                }
            }
        }
        let inked = |block: &TextBlock| block.editor_text.char_indices().filter(|(_, c)| !c.is_whitespace()).map(|(at, _)| at).collect();
        PageLetters { places, letters: blocks.iter().map(inked).collect(), starts: blocks.iter().map(starts_of).collect() }
    }

    /// The paragraphs that `glyphs` of `text` are in, in the order they come, each with the bytes of its text they are.
    pub fn stretches(&self, text: &PageText, glyphs: impl IntoIterator<Item = usize>) -> Result<Vec<(usize, Range<usize>)>, Unfit> {
        /// A paragraph, the bytes from its first letter to its last one, and how many of its letters there are.
        type Stretch = (usize, Range<usize>, usize);
        let mut found: Vec<Stretch> = Vec::new();
        for n in glyphs {
            let Some(glyph) = text.glyphs.get(n).filter(|glyph| !glyph.text.trim().is_empty()) else { continue };
            let Some((block, own)) = self.places.get(n).cloned().flatten() else { return Err(Unfit::Elsewhere) };
            let count = self.between(block, &own).max(usize::from(!glyph.text.is_empty()));
            match found.iter_mut().find(|(known, ..)| *known == block) {
                Some((_, range, letters)) => {
                    *range = range.start.min(own.start)..range.end.max(own.end);
                    *letters += count;
                }
                None => found.push((block, own, count)),
            }
        }
        if found.iter().any(|(block, range, letters)| self.between(*block, range) > *letters) {
            return Err(Unfit::Apart);
        }
        Ok(found.into_iter().map(|(block, range, _)| (block, range)).collect())
    }

    /// The glyphs of the paragraph that glyph `at` is in, as a reader sees it and as far as they follow one another in the
    /// layer: from its first letter to its last one. `None` for a glyph of no paragraph.
    pub fn paragraph(&self, at: usize) -> Option<Range<usize>> {
        let part = |(block, bytes): &(usize, Range<usize>)| {
            let starts = self.starts.get(*block).map_or(0, |starts| starts.partition_point(|start| *start <= bytes.start));
            (*block, starts)
        };
        let own = part(self.places.get(at)?.as_ref()?);
        let block = |n: &usize| self.places.get(*n).map(|place| place.as_ref().map(part));
        // A space is of no paragraph, and stands in this one between its letters.
        let first =
            (0..at).rev().take_while(|n| matches!(block(n), Some(None)) || block(n) == Some(Some(own))).filter(|n| block(n) == Some(Some(own)));
        let last = (at..self.places.len()).take_while(|n| matches!(block(n), Some(None)) || block(n) == Some(Some(own)));
        Some(first.last().unwrap_or(at)..last.filter(|n| block(n) == Some(Some(own))).last().unwrap_or(at) + 1)
    }

    /// The paragraph that glyph `at` is in, among [`Document::text_blocks`].
    pub fn block_of(&self, at: usize) -> Option<usize> {
        self.places.get(at)?.as_ref().map(|(block, _)| *block)
    }

    /// How many letters paragraph `block` has in `range`.
    fn between(&self, block: usize, range: &Range<usize>) -> usize {
        let Some(letters) = self.letters.get(block) else { return 0 };
        letters.partition_point(|at| *at < range.end) - letters.partition_point(|at| *at < range.start)
    }
}

/// Where the paragraphs start that a reader sees in `block`.
fn starts_of(block: &TextBlock) -> Vec<usize> {
    let mut starts = vec![0];
    for (at, _) in block.editor_text.match_indices('\n').filter(|(at, _)| !block.wraps.contains(at)) {
        starts.push(at + 1);
    }
    starts
}

/// The rows of `blocks`.
fn rows_of(info: &PageInfo, blocks: &[TextBlock], lines: &[TextLine]) -> Vec<Row> {
    let mut out = Vec::new();
    for (block, own) in blocks.iter().enumerate() {
        let mut at = 0;
        for (row, text) in own.rows.iter().zip(own.editor_text.split('\n')) {
            let boxes = row.iter().filter_map(|line| lines.get(*line)).map(|line| view_rect(info, line.rect));
            let rect = boxes.reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]);
            let letters = text.char_indices().filter(|(_, c)| !c.is_whitespace()).map(|(i, c)| (at + i, c)).collect();
            at += text.len() + 1;
            out.extend(rect.map(|rect| Row { block, rect, letters, glyphs: Vec::new() }));
        }
    }
    out
}

/// A user-space box in view space.
fn view_rect(info: &PageInfo, r: [f64; 4]) -> [f32; 4] {
    let (a, b) = (info.user_to_view(r[0] as f32, r[1] as f32), info.user_to_view(r[2] as f32, r[3] as f32));
    [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])]
}

/// The letter of `row` each of its glyphs draws: one after another where both say the same, as the layer has them or as they
/// stand along the row; else those the two agree on. `None` when they have little in common.
fn matched(row: &Row, text: &PageText) -> Option<Vec<Drawn>> {
    let says = |glyphs: &[Letter]| glyphs.iter().map(|(_, c)| c).eq(row.letters.iter().map(|(_, c)| c));
    let mut glyphs = row.glyphs.clone();
    if !says(&glyphs) {
        let along = |n: usize| {
            text.glyphs.get(n).map_or(0.0, |g| (g.rect[0] + g.rect[2]) / 2.0 * g.direction[0] + (g.rect[1] + g.rect[3]) / 2.0 * g.direction[1])
        };
        let mut sorted = glyphs.clone();
        sorted.sort_by(|a, b| along(a.0).total_cmp(&along(b.0)));
        if says(&sorted) {
            glyphs = sorted;
        }
    }
    if says(&glyphs) {
        return Some(glyphs.into_iter().zip(&row.letters).map(|((glyph, _), letter)| Drawn { glyph, letter: Some(*letter) }).collect());
    }
    let (own, other): (Vec<char>, Vec<char>) = (glyphs.iter().map(|(_, c)| *c).collect(), row.letters.iter().map(|(_, c)| *c).collect());
    let kept = halopdf_edit::kept_letters(&own, &other)?;
    let drawn = |((glyph, _), at): (Letter, Option<usize>)| Drawn { glyph, letter: at.and_then(|at| row.letters.get(at).copied()) };
    Some(glyphs.into_iter().zip(kept).map(drawn).collect())
}

impl Document {
    /// Where the glyphs of `text`, the text layer of `page`, are in the page's paragraphs. `None` for a document that can't be
    /// changed.
    pub fn page_letters(&self, page: usize, text: &PageText) -> Option<PageLetters> {
        let (editor, info) = (self.editor.as_ref()?, self.info.pages.get(page)?);
        guard(|| {
            let lines = halopdf_edit::text_lines(&editor.cos, page).ok()?;
            Some(PageLetters::of(info, text, editor.text_blocks(page).ok()?.as_slice(), &lines))
        })
        .ok()
        .flatten()
    }

    /// `edits`, each of another paragraph of one page as the page is now, as one edit: each finds its paragraph after those
    /// before it, which can give it another number. Refused as a whole, with the reason, when one of them is.
    pub fn format_several(&self, edits: Vec<Edit>) -> Result<Edit, EditError> {
        self.plan_several(edits).map(|(edit, _)| edit)
    }

    /// [`Self::format_several`], with how each of the paragraphs lies then.
    pub fn plan_several(&self, edits: Vec<Edit>) -> Result<(Edit, Vec<TextEditLayout>), EditError> {
        let editor = self.editor.as_ref().ok_or_else(|| EditError::ReadOnly(self.read_only_reason.clone().unwrap_or_default()))?;
        let mut work = editor.cos.clone();
        let (mut out, mut layouts) = (Vec::with_capacity(edits.len()), Vec::with_capacity(edits.len()));
        for mut one in planned(&work, edits.into_iter().map(|edit| (edit, Grown::default())).collect())? {
            let at = one.place(&work)?;
            let before = work.clone();
            run_checked_edit(&mut work, &one.edit, &mut EditCtx::new(None, 0))?;
            layouts.push((one.nth, layout_after(&before, &work, one.page, at)?));
            out.push(one.edit);
        }
        layouts.sort_by_key(|(nth, _)| *nth);
        Ok((Edit::Batch { label: FORMAT_SEVERAL.into(), edits: out }, layouts.into_iter().map(|(_, layout)| layout).collect()))
    }

    /// How paragraph `block` of `page`, of the page as it was before the last edit, which changed it alone, lies now.
    pub fn changed_layout(&self, page: usize, block: usize) -> Option<TextEditLayout> {
        let editor = self.editor.as_ref()?;
        let (_, before, ..) = editor.undo.last()?;
        layout_after(before, &editor.cos, page, block).ok()
    }

    /// The last edit, which was `edits`, each of another paragraph of a page, made anew with room below every paragraph that got
    /// longer: what stands under it goes down as far. Each comes with how its paragraph had grown before that. Made of
    /// the page as it was before that edit. Refused as a whole, with the reason, where there is no room.
    pub fn with_room(&self, edits: Vec<(Edit, Grown)>) -> Result<Edit, EditError> {
        let editor = self.editor.as_ref().ok_or_else(|| EditError::ReadOnly(self.read_only_reason.clone().unwrap_or_default()))?;
        let (_, first, ..) = editor.undo.last().ok_or(EditError::NothingToUndo)?;
        let label = if let [(one, _)] = edits.as_slice() { one.label().wording.to_owned() } else { FORMAT_SEVERAL.to_owned() };
        let run = |doc: &mut halopdf_cos::Document, edit: &Edit| run_checked_edit(doc, edit, &mut EditCtx::new(None, 0));
        let mut work = first.clone();
        let mut out = Vec::with_capacity(2 * edits.len());
        // From the lowest one up: each then has below it what is there in the end.
        let mut upwards = planned(first, edits)?;
        upwards.sort_by(|a, b| a.key.rect()[1].total_cmp(&b.key.rect()[1]));
        for mut one in upwards {
            let at = one.place(&work)?;
            let mut changed = work.clone();
            run(&mut changed, &one.edit)?;
            let layout = layout_after(&work, &changed, one.page, at)?;
            // Letters that reach up over what is above go down with the rest.
            let up = layout.higher() + one.grown.higher;
            if (layout.over_above || one.grown.over_above) && up > 0.5 {
                let down = Edit::MakeRoom { page: one.page, block: at, by: up, owed: 0.0, along: true };
                run(&mut work, &down)?;
                out.push(down);
                one.key = one.key.lowered(up);
                one.place(&work)?;
                changed = work.clone();
                run(&mut changed, &one.edit)?;
            }
            let at = one.place(&work)?;
            // What went down for a paragraph beside it has left room for this one as well.
            let space = |doc, block| halopdf_edit::text::space_below(doc, one.page, block, one.grown.lower).ok().flatten();
            let given = space(&work, at).zip(space(first, one.was)).map_or(0.0, |(now, was)| (now - was).max(0.0));
            let by = layout.lower() + one.grown.lower - given;
            if by > 0.5 {
                let room = Edit::MakeRoom { page: one.page, block: at, by, owed: one.grown.lower, along: false };
                let mut moved = work.clone();
                match run(&mut moved, &room) {
                    Ok(()) => {
                        one.place(&moved)?;
                        run(&mut moved, &one.edit)?;
                        work = moved;
                        out.extend([room, one.edit]);
                        continue;
                    }
                    // One that is over nothing can do without.
                    Err(why) if layout.over_text || layout.over_drawing || one.grown.lower > 0.0 => return Err(why),
                    Err(_) => {}
                }
            }
            work = changed;
            out.push(one.edit);
        }
        Ok(Edit::Batch { label, edits: out })
    }
}

/// How paragraph `block` of `page` of `before` lies in `after`, that document after a change of it alone.
fn layout_after(before: &halopdf_cos::Document, after: &halopdf_cos::Document, page: usize, block: usize) -> Result<TextEditLayout, EditError> {
    Ok(guard(|| halopdf_edit::text::changed_layout(before, after, page, block)).map_err(EditError::Invalid)??)
}

/// A change of one paragraph, to make after others on its page.
struct Planned {
    /// Which of the changes it is.
    nth: usize,
    page: usize,
    /// Which paragraph it was, and how it is found again.
    was: usize,
    key: BlockKey,
    grown: Grown,
    edit: Edit,
}

impl Planned {
    /// Finds the paragraph in `doc`, whose number the edit takes.
    fn place(&mut self, doc: &halopdf_cos::Document) -> Result<usize, EditError> {
        let now = halopdf_edit::text_blocks(doc, self.page)?;
        let lost = || EditError::Invalid("the paragraphs moved after the first one was changed".into());
        let at = self.key.find(&now, self.was).ok_or_else(lost)?;
        if let Some((_, block)) = paragraph_of(&mut self.edit) {
            *block = at;
        }
        Ok(at)
    }
}

/// `edits` of paragraphs of `doc`, the last first, which usually leaves those before it where they are.
fn planned(doc: &halopdf_cos::Document, edits: Vec<(Edit, Grown)>) -> Result<Vec<Planned>, EditError> {
    let mut out = Vec::with_capacity(edits.len());
    for (nth, (mut edit, grown)) in edits.into_iter().enumerate() {
        let lost = || EditError::Invalid("the paragraph no longer exists".into());
        let (page, was) = paragraph_of(&mut edit).map(|(page, block)| (page, *block)).ok_or_else(lost)?;
        let key = halopdf_edit::text_blocks(doc, page)?.get(was).map(BlockKey::of).ok_or_else(lost)?;
        out.push(Planned { nth, page, was, key, grown, edit });
    }
    out.sort_by_key(|one| std::cmp::Reverse((one.page, one.was)));
    Ok(out)
}

/// The page and the paragraph that `edit` gives a format.
fn paragraph_of(edit: &mut Edit) -> Option<(usize, &mut usize)> {
    match edit {
        Edit::EditTextBlock { page, block, .. } => Some((*page, block)),
        Edit::PaintText { place, .. } | Edit::ClearTextFormat { place } => Some((place.page, &mut place.block)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{BlockStyle, DocId, RangeStyle, Session, TextPaint, TextPlace};

    /// Two columns of two rows, a row in two sizes, and a row in capitals that is drawn from its end to its start.
    fn page() -> Vec<u8> {
        page_of(
            b"BT /F1 12 Tf 14 TL 20 250 Td (Left one is) Tj T* (here twice) Tj ET \
            BT /F1 12 Tf 14 TL 160 250 Td (Right one is) Tj T* (over there) Tj ET \
            BT /F1 12 Tf 20 180 Td (Small and ) Tj /F1 18 Tf (large) Tj ET \
            BT /F1 12 Tf 60 120 Td (TWO) Tj -40 0 Td (SIX) Tj ET",
        )
    }

    fn page_of(content: &[u8]) -> Vec<u8> {
        halopdf_testkit::Pdf::new()
            .obj("<< /Type /Catalog /Pages 2 0 R >>")
            .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 300] >>")
            .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>")
            .stream("", content)
            .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
            .build()
    }

    fn open() -> (Session, DocId) {
        opened(page())
    }

    fn opened(bytes: Vec<u8>) -> (Session, DocId) {
        let mut session = Session::new();
        let id = session.open("a.pdf", None, Arc::new(bytes), None).unwrap();
        (session, id)
    }

    fn layer(session: &Session, id: DocId) -> Arc<PageText> {
        let (doc, config) = (session.get(id).unwrap(), session.render_config(id).unwrap_or_default());
        let request = halopdf_render::RenderRequest { page: 0, kind: halopdf_render::RequestKind::Text, ..Default::default() };
        halopdf_render::PageRenderer::new(doc.display.clone(), config).render(request).text.unwrap()
    }

    /// What the paragraphs have where the layer has `words`.
    fn found(doc: &Document, text: &PageText, words: &str) -> Vec<String> {
        let glyphs = text.find(words).remove(0);
        let blocks = doc.text_blocks(0);
        let stretches = doc.page_letters(0, text).unwrap().stretches(text, glyphs).unwrap();
        stretches.into_iter().map(|(block, range)| blocks[block].editor_text[range].to_owned()).collect()
    }

    #[test]
    fn the_glyphs_selected_are_letters_of_the_paragraphs() {
        let (session, id) = open();
        let (doc, text) = (session.get(id).unwrap(), layer(&session, id));
        for (words, taken) in [("one is here", "one is\nhere"), ("over", "over"), ("and large", "and large"), ("TWO", "TWO"), ("SIX", "SIX")] {
            assert_eq!(found(doc, &text, words), [taken], "{words}");
        }
        // Over the end of one paragraph and the start of the next, in the order they are read.
        let letters = doc.page_letters(0, &text).unwrap();
        let (from, to) = (text.find("twice").remove(0).start, text.find("Right").remove(0).end);
        assert_eq!(letters.stretches(&text, from..to).unwrap().len(), 2);
        // Two words that aren't side by side, and what no paragraph has.
        let apart = text.find("Left").remove(0).chain(text.find("is").remove(0));
        assert_eq!(letters.stretches(&text, apart), Err(Unfit::Apart));
        // A paragraph from any letter of it, over its rows.
        let whole = letters.paragraph(text.find("twice").remove(0).start).unwrap();
        assert_eq!(text.text_of(whole).replace('\n', " "), "Left one is here twice");
        let none = PageLetters { places: vec![None; text.glyphs.len()], ..letters };
        assert_eq!(none.stretches(&text, 0..1), Err(Unfit::Elsewhere));
    }

    /// Paragraphs that stand close are edited together. Three clicks took all of them.
    #[test]
    fn a_paragraph_ends_where_a_reader_sees_it_end() {
        let rows = b"BT /F1 12 Tf 14 TL 20 250 Td (The first paragraph fills its first row) Tj T* (and ends here.) Tj \
            T* (The second one stands right below, too) Tj T* (long for one row.) Tj ET";
        let (session, id) = opened(page_of(rows));
        let (doc, text) = (session.get(id).unwrap(), layer(&session, id));
        assert_eq!(doc.text_blocks(0).len(), 1);
        let letters = doc.page_letters(0, &text).unwrap();
        for (word, whole) in [
            ("fills", "The first paragraph fills its first row and ends here."),
            ("ends", "The first paragraph fills its first row and ends here."),
            ("second", "The second one stands right below, too long for one row."),
            ("long", "The second one stands right below, too long for one row."),
        ] {
            let own = letters.paragraph(text.find(word).remove(0).start).unwrap();
            assert_eq!(text.text_of(own).split_whitespace().collect::<Vec<_>>().join(" "), whole, "from {word}");
        }
    }

    /// Several paragraphs take a format in one step, also where the first one to change shares its rows out anew, and one of
    /// them that has the format already doesn't stop the others.
    #[test]
    fn several_paragraphs_take_a_format_in_one_step() {
        let (mut session, id) = open();
        let bold = |doc: &Document| doc.text_lines(0).iter().filter(|line| line.bold).map(|line| line.text.trim().to_owned()).collect::<Vec<_>>();
        let doc = session.get(id).unwrap();
        let before = doc.text_blocks(0);
        let all = |(block, own): (usize, &TextBlock)| Edit::PaintText {
            place: TextPlace { page: 0, block, text: own.editor_text.clone(), range: 0..own.editor_text.len() },
            paint: Box::new(TextPaint { bold: Some(true), picked: true, ..TextPaint::default() }),
        };
        let edit = doc.format_several(before.iter().enumerate().map(all).collect()).unwrap();
        assert_eq!(edit.label().to_string(), FORMAT_SEVERAL);
        session.apply(id, edit).unwrap();
        let doc = session.get(id).unwrap();
        assert_eq!((doc.undo_depth(), bold(doc).len(), doc.text_lines(0).len()), (1, doc.text_lines(0).len(), doc.text_lines(0).len()));
        // The first one is bold already.
        session.undo(id).unwrap();
        let doc = session.get(id).unwrap();
        session.apply(id, all((0, &doc.text_blocks(0)[0]))).unwrap();
        let doc = session.get(id).unwrap();
        let edit = doc.format_several(doc.text_blocks(0).iter().take(2).enumerate().map(all).collect()).unwrap();
        session.apply(id, edit).unwrap();
        let doc = session.get(id).unwrap();
        let (first, rest) = ("Left one is here twice Right one is over there", "Small and large TWO SIX");
        assert_eq!((doc.undo_depth(), bold(doc).join(" ")), (2, first.to_owned()));
        assert!(rest.split(' ').all(|word| !bold(doc).iter().any(|own| own == word)));
        // Larger letters move rows and paragraphs: each is found again.
        let large = |(block, own): (usize, &TextBlock)| Edit::EditTextBlock {
            page: 0,
            block,
            text: own.editor_text.clone(),
            style: BlockStyle {
                ranges: vec![RangeStyle { range: 0..own.editor_text.len(), size: Some(15.0), ..Default::default() }],
                ..Default::default()
            },
        };
        let edit = doc.format_several(doc.text_blocks(0).iter().enumerate().map(large).collect()).unwrap();
        session.apply(id, edit).unwrap();
        let doc = session.get(id).unwrap();
        assert!(doc.text_lines(0).iter().all(|line| (line.size - 15.0).abs() < 0.01), "{:?}", doc.text_lines(0));
        let letters = |blocks: &[TextBlock]| blocks.iter().flat_map(|b| b.editor_text.chars()).filter(|c| !c.is_whitespace()).collect::<String>();
        assert_eq!(letters(&doc.text_blocks(0)), letters(&before));
    }
}
