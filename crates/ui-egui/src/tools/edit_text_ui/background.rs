use egui::Color32;
use halopdf_ui::primitives::textures::{CachedTexture, Revision, TextureState, TextureStore, TextureStoreOptions};
use halopdf_ui::primitives::{ContentPainterCx, Draw};

use super::latest::Latest;
use super::scan::ScanDraft;
use super::{Arc, Edit, LineEditor, PageXform, Pos2, TextTarget};
use crate::canvas::pictures::AskedPictures;

/// The store's salt: the one raster of the open paragraph's page lives under it.
pub(super) const BACKGROUND_SALT: &str = "pdf-text-editor-background";

/// What the store keys the raster by: the document generation, the page and the paragraph or added
/// text it was rendered without.
pub(super) type BackgroundKey = (u64, usize, TextTarget);

/// The store the raster lives in: the page-sized budget, since the raster stands in for the page.
pub(super) fn background_store(ctx: &egui::Context) -> TextureStore<BackgroundKey> {
    TextureStore::in_context(ctx, BACKGROUND_SALT, TextureStoreOptions::pages())
}

/// A cached, read-only page background. The source glyphs are removed before rasterization;
/// colour, pictures and unselected text beneath the editor remain visible.
#[derive(Default)]
pub(crate) struct TextBackground {
    key: Option<BackgroundKey>,
    renderer: Option<halopdf_render::RenderPool>,
    /// The page without the text, being made for the renderer, and what it is made for.
    making: Latest<(BackgroundKey, Option<halopdf_engine::TextEditPreview>)>,
    /// The scale (in thousandths) the raster in flight was asked for; the raster's revision.
    pub(super) tag: Option<u64>,
    received: Option<u64>,
    /// The raster as the store holds it, kept so `ready` and `paint` need no context. Its id stays
    /// valid while the key is in the store; every `prepare` marks the entry seen so it is not evicted.
    shown: Option<CachedTexture>,
    draft_key: Option<(String, halopdf_engine::BlockStyle)>,
    draft: Option<MeasuredDraft>,
    /// How the open paragraph looked in its editor last frame.
    look: Option<EditorLook>,
    /// An applied paragraph's last look. The page raster still has the old text until the page
    /// is rendered again, so the textless page and this look stay up until then.
    settling: Option<EditorLook>,
    /// The scan under an open OCR phrase, redrawn with its draft.
    pub(super) scan: ScanDraft,
}

/// A paragraph's draft, laid out as applying it will.
#[derive(Clone, Copy)]
pub(super) struct MeasuredDraft {
    /// Its box in user space, as the page is turned for the paragraph to run level.
    pub(super) rect: Option<[f64; 4]>,
    /// It lies over other text of the page, which the paragraph itself didn't.
    pub(super) over_text: bool,
    /// A part of it is past the edge of the page, where the paragraph itself wasn't.
    pub(super) off_page: bool,
}

/// A paragraph editor's text as last drawn: its laid-out rows, where they were on the page (in
/// the page's 0..1 coordinates), and the page's width and turn on screen then.
struct EditorLook {
    page: usize,
    block: usize,
    galley: Arc<egui::Galley>,
    /// How far the galley is turned about its start, clockwise in radians.
    angle: f32,
    /// The lines drawn along its letters, from where the galley is.
    lines: Vec<egui::Shape>,
    at: (f32, f32),
    color: Color32,
    page_width: f32,
    rot: u16,
}

impl MeasuredDraft {
    pub(super) fn of(layout: &halopdf_engine::TextEditLayout) -> Self {
        MeasuredDraft { rect: layout.draft_rect, over_text: layout.over_text, off_page: layout.leaves_page() }
    }
}

impl TextBackground {
    pub fn pending(&self) -> bool {
        self.making.is_busy() || (self.renderer.is_some() && self.received != self.tag) || self.scan.is_busy()
    }

    /// Where the page view's source notes how it draws the pages, for what is drawn over them to look the same.
    pub fn asked(&self) -> &AskedPictures {
        &self.scan.pages
    }

    /// Hears what is known by now of the scan under the open paragraph.
    pub fn listen(&mut self, ctx: &egui::Context) {
        self.scan.listen(ctx);
    }

    /// Lets go of everything but the scan, which has its own times to.
    fn reset(&mut self) {
        *self = Self { scan: std::mem::take(&mut self.scan), ..Self::default() };
    }

    /// The open paragraph's editor drew no text of its own this frame.
    pub fn no_look(&mut self) {
        self.look = None;
    }

    /// The open paragraph's editor drew `galley` at `pos` this frame, turned by `angle` about it, with `lines` along its letters.
    pub fn remember(
        &mut self,
        xf: &PageXform,
        page: usize,
        block: usize,
        (galley, angle, lines): (Arc<egui::Galley>, f32, Vec<egui::Shape>),
        pos: Pos2,
        color: Color32,
    ) {
        self.look =
            Some(EditorLook { page, block, galley, angle, lines, at: xf.screen_to_norm(pos), color, page_width: xf.rect.width(), rot: xf.rot });
    }

    /// An edit was applied. When it is the open paragraph's, its last look stays up over the
    /// textless page until the page is rendered again; any other edit ends both.
    pub fn committed(&mut self, edit: &Edit) {
        self.scan.committed(edit);
        let look = self.look.take().filter(|look| {
            matches!(edit, Edit::EditTextBlock { page, block, .. } if (look.page, look.block) == (*page, *block))
                && self.key.is_some_and(|(_, page, target)| (page, target) == (look.page, TextTarget::Block(look.block)))
                && self.shown.is_some()
        });
        match look {
            Some(look) => {
                self.renderer = None;
                self.settling = Some(look);
            }
            None => self.reset(),
        }
    }

    pub fn page_received(&mut self, page: usize) {
        self.scan.page_received(page);
        if self.settling.as_ref().is_some_and(|look| look.page == page) {
            self.reset();
        }
    }

    pub fn prepare(
        &mut self,
        ctx: &egui::Context,
        doc: &halopdf_engine::Document,
        editor: Option<&LineEditor>,
        draft: Option<&crate::content_ui::TextDraft>,
        scale: f32,
    ) {
        self.scan.prepare(ctx, doc, editor, scale);
        let store = background_store(ctx);
        let key = editor
            .map(|ed| (doc.edit_generation(), ed.page, TextTarget::Block(ed.block)))
            .or_else(|| draft.and_then(|d| d.index.map(|index| (doc.edit_generation(), d.page, TextTarget::Added(index)))));
        if key.is_none() && self.settling.is_some() {
            return;
        }
        if self.key != key {
            if let Some(old) = &self.key {
                store.forget(ctx, old);
            }
            self.reset();
            self.key = key;
            let mut asked = false;
            match key {
                // A line that nothing may go over needs no page without it.
                Some(_) if editor.is_some_and(|ed| !ed.alone) => {}
                Some(key @ (_, page, TextTarget::Block(block))) => {
                    if let Ok(job) = doc.text_edit_preview_job(page, block) {
                        self.making.ask(ctx, move || (key, job().ok()));
                        asked = true;
                    }
                }
                Some((_, page, TextTarget::Added(index))) => self.renderer = doc.added_text_preview(page, index).ok().map(|p| p.renderer()),
                None => {}
            }
            let made = if asked { self.making.hear_soon(ctx) } else { None };
            self.made(made);
        }
        let made = self.making.hear(ctx);
        self.made(made);
        // Other text is measured where its draft is set.
        if let Some(ed) = editor.filter(|ed| ed.over_scan() && ed.alone) {
            let mut draft_key = (ed.text.clone(), ed.style());
            // Reading a font file again for every letter would hold the typing up; the draft is measured in the text's own.
            draft_key.1.ranges.iter_mut().for_each(|range| range.fonts = Default::default());
            if self.draft_key.as_ref() != Some(&draft_key) {
                let layout = doc.text_edit_layout(ed.page, ed.block, &ed.text, &draft_key.1).ok();
                self.draft = layout.as_ref().map(MeasuredDraft::of);
                self.draft_key = Some(draft_key);
            }
        }
        let (Some(key), Some(renderer)) = (self.key, self.renderer.as_ref()) else { return };
        let page = key.1;
        let Some(p) = doc.info.pages.get(page) else { return };
        // One raster stands in for the page's tiles while a paragraph is open, so everything
        // around the editor is drawn from it: at the tiling threshold it stays sharp on a Retina
        // display up to about 2.5x on a Letter or A4 page, where the backdrop side (2048) went
        // soft past 1.2x.
        let max_side = ctx.input(|i| i.max_texture_side) as f32;
        let scale = scale.min(crate::canvas::TILE_THRESHOLD.min(max_side) / p.width.max(p.height).max(1.0));
        let tag = (scale * 1000.0) as u64;
        if self.tag != Some(tag) {
            renderer.set_queue(vec![halopdf_render::RenderRequest { page, scale, tag, ..Default::default() }]);
            self.tag = Some(tag);
        }
        if let Some(out) = renderer.try_recv() {
            if out.error.is_some() {
                self.renderer = None;
                self.shown = None;
                store.forget(ctx, &key);
                return;
            }
            if out.request.tag == tag {
                let image = crate::canvas::texture_image([out.width as usize, out.height as usize], out.rgba);
                self.shown = Some(store.put(ctx, key, Revision::new(tag), image));
                self.received = Some(tag);
            }
        }
        // Marks the entry seen this frame, so the store keeps it; one the store dropped is asked for again.
        if self.shown.is_some() && matches!(store.state(ctx, &key, Revision::new(tag)), TextureState::Missing) {
            self.shown = None;
            self.received = None;
        }
        if self.received != Some(tag) {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
    }

    /// Has the page that was `made` without the open text drawn.
    fn made(&mut self, made: Option<(BackgroundKey, Option<halopdf_engine::TextEditPreview>)>) {
        if let Some((_, page)) = made.filter(|(made, _)| self.key == Some(*made)) {
            self.renderer = page.map(|page| page.renderer());
        }
    }

    /// The draft as it was measured, when it was measured for paragraph `block` on `page`.
    pub(super) fn draft_for(&self, page: usize, block: usize) -> Option<MeasuredDraft> {
        self.scan.letters.measured.or(self.draft).filter(|_| self.key.is_some_and(|(_, p, target)| (p, target) == (page, TextTarget::Block(block))))
    }

    /// Whether the page without the open text is on its way.
    pub(super) fn is_coming(&self) -> bool {
        self.shown.is_none() && (self.making.is_busy() || self.renderer.is_some())
    }

    pub fn ready(&self, page: usize, block: usize) -> bool {
        self.key.is_some_and(|(_, p, target)| (p, target) == (page, TextTarget::Block(block))) && self.shown.is_some()
    }

    pub fn ready_added(&self, page: usize, index: usize) -> bool {
        self.key.is_some_and(|(_, p, target)| (p, target) == (page, TextTarget::Added(index))) && self.shown.is_some()
    }

    /// Paints the textless page over `page` where a paragraph or added text is being changed, and an
    /// applied paragraph's last look until the page raster catches up. An open paragraph that has not
    /// changed paints nothing: the page draws its own text. A phrase over a scan is painted into the scan instead.
    pub fn paint(
        &self,
        draw: &Draw<'_>,
        content: &ContentPainterCx<'_>,
        xf: &PageXform,
        page: usize,
        editor: Option<&LineEditor>,
        draft: Option<&crate::content_ui::TextDraft>,
    ) {
        // Nor does one whose first draft isn't there yet: the page shows it as it was.
        let covered = |ed: &&LineEditor| !self.scan.stands_in(ed) && !self.scan.letters.is_waiting(ed);
        self.paint_textless(draw, content, xf, page, editor.filter(covered), draft);
        self.scan.paint(&content.painter, xf, page, editor);
    }

    fn paint_textless(
        &self,
        draw: &Draw<'_>,
        content: &ContentPainterCx<'_>,
        xf: &PageXform,
        page: usize,
        editor: Option<&LineEditor>,
        draft: Option<&crate::content_ui::TextDraft>,
    ) {
        let for_editor = editor.is_some_and(|ed| ed.page == page && ed.has_changes() && self.ready(page, ed.block));
        // A zoom or a turn of the view since the paragraph was applied would misplace its rows:
        // the page raster (with the old text) shows until the new one arrives instead.
        let settled =
            self.settling.as_ref().filter(|look| look.page == page && look.rot == xf.rot && (look.page_width - xf.rect.width()).abs() < 0.5);
        let ready =
            for_editor || draft.is_some_and(|d| d.page == page && d.index.is_some_and(|index| self.ready_added(page, index))) || settled.is_some();
        if !ready {
            return;
        }
        let Some(tex) = self.shown else { return };
        // Font metrics can underestimate the actual glyph ink. Paint the complete textless
        // page so overhanging glyphs cannot remain outside the estimated source rectangle.
        if xf.rot == 0 {
            draw.texture(xf.rect, tex.id, egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)));
        } else {
            // `Draw::texture` paints an upright rect; a turned page maps the raster's corners instead.
            xf.paint_image(&content.painter, tex.id, 0.0, 0.0, 1.0, 1.0);
        }
        if let Some(look) = settled {
            let at = xf.norm_to_screen(look.at.0, look.at.1);
            content.painter.add(super::draft::text_shape(at, look.angle, Arc::clone(&look.galley), look.color));
            content.painter.extend(look.lines.iter().cloned().map(|mut line| {
                line.translate(at.to_vec2());
                line
            }));
        }
    }
}
