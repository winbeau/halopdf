//! The open paragraph's draft as the page will have it once it is applied: its letters in the page's own fonts, in the rows
//! they will be in, over the page without the paragraph. Where that can't be had, or takes too long for every letter that is
//! typed, the editor lays the text out itself.

use std::sync::Arc;

use halopdf_engine::{BlockStyle, Document};

use super::LineEditor;
use super::scan::{Patch, Picture, Placed, ScanKey, ScanRow};
use crate::canvas::pictures::PagePicture;

/// A draft that took longer to set, in seconds, is the last one of its paragraph: typing would lag behind the keys.
const LONGEST: f64 = 0.25;

/// A text as it is typed and formatted.
type Draft = (String, BlockStyle);

/// The draft of the open paragraph and its picture.
#[derive(Default)]
pub(super) struct Letters {
    key: Option<ScanKey>,
    /// The last draft that was set, and how (`None`: it can't be).
    set: Option<(Draft, Option<Arc<Placed>>)>,
    patch: Option<Patch>,
    /// The page without the paragraph is there for the picture to go over.
    over: bool,
    /// Setting a draft takes too long.
    slow: bool,
    /// The picture of an applied draft, until the page is drawn with it.
    settled: Option<Patch>,
    /// Pictures to let go of.
    pub(super) spent: Vec<ScanKey>,
}

impl Placed {
    /// The draft of `ed` as `doc` will have it.
    fn of_letters(doc: &Document, ed: &LineEditor, style: &BlockStyle) -> Option<Arc<Placed>> {
        // A font file would be read again for every letter that is typed.
        if ed.over_scan() || style.ranges.iter().any(|range| !range.fonts.is_empty()) {
            return None;
        }
        let preview = doc.text_draft(ed.page, ed.block, &ed.text, style).ok().filter(|preview| !preview.rows.is_empty())?;
        let rows = preview.rows.iter().map(|row| {
            let [left, top, bottom] = [row.left, row.top, row.bottom].map(|v| v as f32);
            let cells = row.cells.iter().map(|cell| [cell[0] as f32, cell[1] as f32, top, bottom]).collect();
            ScanRow { chars: row.chars.clone(), top, bottom, left, cells }
        });
        let rows = rows.collect();
        Some(Arc::new(Placed { draft: ed.text.clone(), picture: Picture::Letters(Box::new(preview)), rows }))
    }
}

impl Letters {
    /// The draft of `ed` set, as it was the last time if that was the same.
    pub(super) fn placed(&mut self, doc: &Document, ed: &LineEditor) -> Option<Arc<Placed>> {
        let key = (doc.edit_generation(), ed.page, ed.block);
        if self.key != Some(key) || self.slow {
            return None;
        }
        let style = ed.style();
        if self.set.as_ref().is_none_or(|((text, known), _)| *text != ed.text || *known != style) {
            let begun = std::time::Instant::now();
            let placed = Placed::of_letters(doc, ed, &style);
            self.slow = begun.elapsed().as_secs_f64() > LONGEST;
            self.set = Some(((ed.text.clone(), style), placed));
        }
        self.set.as_ref().and_then(|(_, placed)| placed.clone())
    }

    /// The pass's step before anything is painted: sets a draft that changed and brings its picture up to date.
    pub(super) fn prepare(&mut self, ctx: &egui::Context, doc: &Document, editor: Option<&LineEditor>, page_of: &dyn Fn(usize) -> PagePicture) {
        if let Some(patch) = &mut self.settled {
            patch.upload(ctx, doc, page_of(patch.key.1));
        }
        let editor = editor.filter(|ed| !ed.over_scan());
        let key = editor.map(|ed| (doc.edit_generation(), ed.page, ed.block));
        if self.key != key {
            self.close();
            self.key = key;
        }
        let (Some(ed), Some(key)) = (editor, key) else { return };
        if !ed.has_changes() {
            return;
        }
        match self.placed(doc, ed) {
            Some(placed) => {
                if self.patch.as_ref().is_none_or(|patch| !Arc::ptr_eq(&patch.placed, &placed)) {
                    let shown = self.patch.take().and_then(|patch| patch.shown);
                    let size = doc.info.pages.get(ed.page).map_or([1.0; 2], |page| [page.width, page.height]);
                    self.patch = Some(Patch { shown, ..Patch::new(key, placed, size) });
                }
                if let Some(patch) = &mut self.patch {
                    patch.upload(ctx, doc, page_of(ed.page));
                }
            }
            None => self.spent.extend(self.patch.take().map(|patch| patch.key)),
        }
    }

    /// The draft of `ed` for the editor in this pass, and whether its picture is on the page. `over`: the page without the
    /// paragraph is there.
    pub(super) fn open(&mut self, doc: &Document, ed: &LineEditor, over: bool) -> (Option<Arc<Placed>>, bool) {
        self.over = over;
        let placed = self.placed(doc, ed);
        let drawn = over && placed.is_some() && self.patch.as_ref().is_some_and(|patch| patch.shown.is_some());
        (placed, drawn)
    }

    /// The picture as a shape, with the page at `xf` on screen.
    pub(super) fn shape(&self, xf: &super::PageXform, pixels_per_point: f32) -> Option<egui::Shape> {
        self.patch.as_ref()?.shape(xf, pixels_per_point)
    }

    /// Paints the picture over the page without the paragraph.
    pub(super) fn paint(&self, painter: &egui::Painter, xf: &super::PageXform, page: usize, editor: Option<&LineEditor>) {
        let own = |patch: &&Patch| editor.is_some_and(|ed| (ed.page, ed.block) == (page, patch.key.2) && patch.key.1 == page && ed.has_changes());
        if let Some(patch) = self.patch.as_ref().filter(own).filter(|_| self.over) {
            patch.paint(painter, xf);
        }
    }

    /// The draft was applied: its picture stays up until its page is drawn again. Any other edit ends it.
    pub(super) fn committed(&mut self, page: usize, block: usize) {
        let own = self.patch.take_if(|patch| (patch.key.1, patch.key.2) == (page, block));
        let old = std::mem::replace(&mut self.settled, own);
        self.spent.extend(old.map(|patch| patch.key));
        self.close();
    }

    pub(super) fn page_received(&mut self, page: usize) {
        self.spent.extend(self.settled.take_if(|patch| patch.key.1 == page).map(|patch| patch.key));
    }

    fn close(&mut self) {
        self.spent.extend(self.patch.take().map(|patch| patch.key));
        (self.key, self.set, self.over, self.slow) = (None, None, false, false);
    }
}
