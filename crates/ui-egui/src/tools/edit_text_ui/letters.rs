//! The open paragraph's draft as the page will have it once it is applied: its letters in the page's own fonts, in the rows
//! they will be in, over the page without the paragraph. It is set away from the interface; until it is there the page shows the
//! last one. Where that can't be had, or takes too long for every letter that is typed, the editor lays the text out itself.

use std::sync::Arc;

use halopdf_engine::{BlockStyle, Document, TextDrafter};
use halopdf_render::Tile;
use halopdf_ui::primitives::textures::Revision;

use super::background::MeasuredDraft;
use super::latest::Latest;
use super::scan::{Patch, Picture, Place, Placed, ScanKey, ScanRow, Shown};
use super::{LineEditor, PageXform};
use crate::canvas::pictures::PagePicture;

/// A draft that took longer to set, in seconds, is the last one of its paragraph: what is seen would lag behind the keys.
const LONGEST: f64 = 0.25;

/// A text as it is typed and formatted.
type Draft = (String, BlockStyle);

/// A draft and its picture, set away from the interface.
struct Lettered {
    key: ScanKey,
    /// Which wish it is the answer to.
    turn: u64,
    draft: Draft,
    placed: Option<Arc<Placed>>,
    measured: Option<MeasuredDraft>,
    picture: Option<(egui::ColorImage, Place)>,
    page: PagePicture,
    /// How long setting it took, in seconds.
    took: f64,
}

/// The draft of the open paragraph and its picture.
#[derive(Default)]
pub(super) struct Letters {
    key: Option<ScanKey>,
    drafter: Option<Arc<TextDrafter>>,
    /// The last draft that was set, and how (`None`: it can't be).
    set: Option<(Draft, Option<Arc<Placed>>)>,
    /// How the last draft lies.
    pub(super) measured: Option<MeasuredDraft>,
    /// What is asked for, with the pixels of the page it goes over when it is a change, and how many times something was.
    wish: Option<(Draft, Option<(u32, Option<Tile>)>)>,
    turn: u64,
    work: Latest<Lettered>,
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

/// The draft of the open paragraph as the editor's pass sees it.
pub(super) struct OpenLetters {
    /// The draft, set, or the last one that was, while the next is on its way.
    pub(super) placed: Option<Arc<Placed>>,
    /// Its picture is on the page.
    pub(super) drawn: bool,
    /// Its first picture is on its way: the page still shows the paragraph as it was.
    pub(super) waiting: bool,
}

impl Placed {
    /// The draft `text`, formatted by `style`, as the document will have it.
    fn of_letters(drafter: &TextDrafter, text: &str, style: &BlockStyle) -> Option<Arc<Placed>> {
        let preview = drafter.draft(text, style).ok().filter(|preview| !preview.rows.is_empty())?;
        let rows = preview.rows.iter().map(|row| {
            let [left, top, bottom] = [row.left, row.top, row.bottom].map(|v| v as f32);
            let cells = row.cells.iter().map(|cell| [cell[0] as f32, cell[1] as f32, top, bottom]).collect();
            ScanRow { chars: row.chars.clone(), top, bottom, left, cells }
        });
        let rows = rows.collect();
        Some(Arc::new(Placed { draft: text.to_owned(), picture: Picture::Letters(Box::new(preview)), rows }))
    }
}

/// Whether letters of `style` are to be in a font file, which would be read again for every letter that is typed.
fn reads_fonts(style: &BlockStyle) -> bool {
    style.ranges.iter().any(|range| !range.fonts.is_empty())
}

/// How the draft lies: in the text's own font where another would have to be read first.
fn measured(drafter: &TextDrafter, text: &str, style: &BlockStyle, placed: Option<&Placed>) -> Option<MeasuredDraft> {
    if let Some(Placed { picture: Picture::Letters(preview), .. }) = placed {
        return Some(MeasuredDraft::of(&preview.layout));
    }
    let mut style = style.clone();
    style.ranges.iter_mut().for_each(|range| range.fonts = Default::default());
    drafter.measure(text, &style).ok().map(|layout| MeasuredDraft::of(&layout))
}

impl Letters {
    /// The pass's step before anything is painted: has a draft that changed set, and brings its picture up to date.
    pub(super) fn prepare(&mut self, ctx: &egui::Context, doc: &Document, editor: Option<&LineEditor>, page_of: &dyn Fn(usize) -> PagePicture) {
        if let Some(patch) = &mut self.settled {
            patch.upload(ctx, doc, page_of(patch.key.1));
        }
        let editor = editor.filter(|ed| !ed.over_scan());
        let key = editor.map(|ed| (doc.edit_generation(), ed.page, ed.block));
        if self.key != key {
            self.close();
            self.key = key;
            self.drafter = key.and_then(|(_, page, block)| doc.text_drafter(page, block).ok()).map(Arc::new);
        }
        let (Some(ed), Some(key), Some(drafter)) = (editor, key, self.drafter.clone()) else { return };
        let done = self.work.hear(ctx);
        self.take(ctx, done);
        let (page, draft) = (page_of(ed.page), (ed.text.clone(), ed.style()));
        let lost = self.patch.as_ref().and_then(|patch| patch.shown).is_some_and(|shown| !shown.is_there(ctx, &key));
        let wish = (draft, ed.has_changes().then_some(page.pixels()));
        if self.wish.as_ref() == Some(&wish) && !lost {
            return;
        }
        self.turn += 1;
        let known = self.set.clone().filter(|(known, _)| *known == wish.0).map(|(_, placed)| placed);
        let size = doc.info.pages.get(ed.page).map_or([1.0; 2], |page| [page.width, page.height]);
        let (turn, draft, changed, slow) = (self.turn, wish.0.clone(), wish.1.is_some(), self.slow);
        self.wish = Some(wish);
        self.work.ask(ctx, move || {
            let begun = std::time::Instant::now();
            let (text, style) = &draft;
            let placed = known.unwrap_or_else(|| if slow || reads_fonts(style) { None } else { Placed::of_letters(&drafter, text, style) });
            let took = begun.elapsed().as_secs_f64();
            let measured = measured(&drafter, text, style, placed.as_deref());
            let picture = placed.as_ref().filter(|_| changed).and_then(|placed| placed.picture(size, None, page));
            Lettered { key, turn, draft, placed, measured, picture, page, took }
        });
        let done = self.work.hear_soon(ctx);
        self.take(ctx, done);
    }

    /// Takes the draft that was set since. The one before it stays on screen until then.
    fn take(&mut self, ctx: &egui::Context, done: Option<Lettered>) {
        if let Some(done) = done.filter(|done| self.key == Some(done.key)) {
            let Lettered { key, turn, draft, placed, measured, picture, page, took } = done;
            self.slow |= took > LONGEST;
            match (&placed, picture) {
                (Some(placed), Some(picture)) => {
                    let shown = Some(Shown::put(ctx, key, Revision::new(turn), picture, page));
                    self.patch = Some(Patch { shown, ..Patch::new(key, Arc::clone(placed), [1.0; 2]) });
                }
                _ => self.spent.extend(self.patch.take().map(|patch| patch.key)),
            }
            (self.set, self.measured) = (Some((draft, placed)), measured);
        }
        // One that broke off can't be set.
        if let Some((draft, _)) = self.wish.as_ref().filter(|_| !self.work.is_busy())
            && self.set.as_ref().is_none_or(|(known, _)| known != draft)
        {
            self.set = Some((draft.clone(), None));
        }
    }

    pub(super) fn is_busy(&self) -> bool {
        self.work.is_busy()
    }

    /// Whether the draft of `ed` is still being set.
    fn is_behind(&self, ed: &LineEditor) -> bool {
        self.set.as_ref().is_none_or(|((text, style), _)| *text != ed.text || *style != ed.style())
    }

    /// Whether the first picture of a change of `ed` is still on its way: the page shows the paragraph as it was until then.
    pub(super) fn is_waiting(&self, ed: &LineEditor) -> bool {
        let own = self.key.is_some_and(|(_, page, block)| (page, block) == (ed.page, ed.block));
        own && self.over && self.patch.is_none() && self.drafter.is_some() && !self.slow && ed.has_changes() && self.is_behind(ed)
    }

    /// The draft of `ed` for the editor in this pass. `over`: the page without the paragraph is there.
    pub(super) fn open(&mut self, ed: &LineEditor, over: bool) -> OpenLetters {
        self.over = over;
        let own = self.key.is_some_and(|(_, page, block)| (page, block) == (ed.page, ed.block)) && !self.slow;
        let placed = self.set.as_ref().filter(|_| own).and_then(|(_, placed)| placed.clone());
        let drawn = over && placed.is_some() && self.patch.as_ref().is_some_and(|patch| patch.shown.is_some());
        OpenLetters { placed, drawn, waiting: self.is_waiting(ed) }
    }

    /// The picture as a shape, with the page at `xf` on screen.
    pub(super) fn shape(&self, xf: &PageXform, pixels_per_point: f32) -> Option<egui::Shape> {
        self.patch.as_ref()?.shape(xf, pixels_per_point)
    }

    /// Paints the picture over the page without the paragraph.
    pub(super) fn paint(&self, painter: &egui::Painter, xf: &PageXform, page: usize, editor: Option<&LineEditor>) {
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
        (self.key, self.drafter, self.set, self.measured, self.wish) = (None, None, None, None, None);
        (self.over, self.slow) = (false, false);
    }
}
