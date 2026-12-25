//! What the text being formatted would look like in the font the pointer or the arrow keys are on in the font list. The change
//! is made on a copy of the document in the background and the page is drawn from that over the page shown, so the document,
//! its history and its recovery copy know nothing of it.

use std::path::PathBuf;
use std::sync::Arc;

use egui::{Pos2, Rect};
use halopdf_engine::{AddedContent, AddedText, DocId, Edit};
use halopdf_host::queue::Priority;
use halopdf_render::RenderedPage;
use halopdf_ui::primitives::textures::{CachedTexture, Revision, TextureStore, TextureStoreOptions};

use super::{Current, Target, current};
use crate::canvas::PageXform;
use crate::edit_text_ui::LineEditor;
use crate::{HaloPdfApp, Queue};

/// The store's salt: the one picture of a preview lives under it.
const SALT: &str = "pdf-font-preview";

/// The pictures asked for, by the number of each: the last one asked for is the one to show.
pub(crate) type Jobs = Queue<(), (u64, Option<RenderedPage>)>;

/// The preview of a view.
#[derive(Default)]
pub(crate) struct FontPreview {
    /// The picture asked for last: its number and its page. `None` while nothing is previewed.
    asked: Option<(u64, usize)>,
    shown: Option<(usize, CachedTexture)>,
    /// The font was picked: the picture stays until the page itself is drawn in it.
    picked: bool,
    /// The document's edits when it was asked for: another one ends it.
    generation: u64,
    /// The scale the page is drawn at.
    scale: f32,
}

impl FontPreview {
    pub(crate) fn is_shown(&self) -> bool {
        self.shown.is_some()
    }

    pub(crate) fn pending(&self) -> bool {
        self.asked.is_some() && self.shown.is_none()
    }

    /// The page shows as it is.
    fn end(&mut self) {
        *self = FontPreview { scale: self.scale, ..Self::default() };
    }

    /// `page` is drawn as the document is now.
    pub(crate) fn page_received(&mut self, page: usize) {
        if self.picked && self.shown.is_some_and(|(shown, _)| shown == page) {
            self.end();
        }
    }

    /// Paints the preview over `page`.
    pub(crate) fn paint(&self, draw: &halopdf_ui::primitives::Draw<'_>, painter: &egui::Painter, xf: &PageXform, page: usize) {
        let Some((_, picture)) = self.shown.filter(|(shown, _)| *shown == page) else { return };
        if xf.rot == 0 {
            draw.texture(xf.rect, picture.id, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)));
        } else {
            xf.paint_image(painter, picture.id, 0.0, 0.0, 1.0, 1.0);
        }
    }
}

/// Text to show in another font.
enum Text {
    /// What is selected in paragraphs of one page.
    Paragraphs(Vec<LineEditor>),
    Added {
        page: usize,
        index: usize,
        text: Box<AddedText>,
    },
}

/// Previews `family` on the page, or ends the preview.
pub(super) fn show(app: &mut HaloPdfApp, family: Option<&str>) {
    let Some((view, id)) = app.active_ids() else { return };
    let Some(family) = family else { return app.views[view].session.font_preview.end() };
    let Some((text, page, weight)) = text(app) else { return };
    let Some(face) = app.installed_face(family, None, weight) else { return app.views[view].session.font_preview.end() };
    let scale = app.views[view].session.font_preview.scale;
    let generation = app.session.get(id).map_or(0, |doc| doc.edit_generation());
    if let Some(job) = job(app, id, text, page, face, scale) {
        app.font_preview_ticket += 1;
        let ticket = app.font_preview_ticket;
        app.font_previews.submit((), Priority::VISIBLE, move |_| (ticket, halopdf_engine::guard(job).ok().flatten()));
        let preview = &mut app.views[view].session.font_preview;
        (preview.asked, preview.picked, preview.generation) = (Some((ticket, page)), false, generation);
    }
}

/// The text the font list is for, when it can be previewed, its page, and its weight and slant. Letters on a scan would need
/// the scan read first, and at a caret there are none yet.
fn text(app: &HaloPdfApp) -> Option<(Text, usize, (bool, bool))> {
    let Current { target, format, .. } = current(app)?;
    let weight = format.weight();
    match target {
        Target::Paragraph(ed) if !ed.over_scan() && !ed.at_caret() => {
            let page = ed.page;
            Some((Text::Paragraphs(vec![*ed]), page, weight))
        }
        Target::Several(all) => all.first().map(|ed| ed.page).map(|page| (Text::Paragraphs(all), page, weight)),
        Target::Added { page, index, text } => Some((Text::Added { page, index, text: Box::new(text) }, page, weight)),
        _ => None,
    }
}

/// The work of drawing `page` with `text` in face `face` of the font file at `path`.
fn job(
    app: &HaloPdfApp,
    id: DocId,
    text: Text,
    page: usize,
    (path, face): (PathBuf, u32),
    scale: f32,
) -> Option<impl FnOnce() -> Option<RenderedPage> + Send + 'static> {
    let mut preview = app.session.get(id)?.format_preview(page)?;
    Some(move || {
        let bytes = Arc::new(crate::files::read_face(&path, face).ok()?);
        let edits = match text {
            // The last first, which leaves those before it their numbers.
            Text::Paragraphs(mut all) => {
                all.iter_mut().for_each(|ed| ed.choose_font_file(bytes.clone(), ""));
                all.iter().rev().map(LineEditor::format_edit).collect()
            }
            Text::Added { page, index, text } => {
                let resource = preview.font_name(&bytes)?;
                let text = AddedText { font_resource: Some(resource), bold: false, italic: false, ..*text };
                vec![Edit::UpdateContent { page, index, content: AddedContent::Text(text) }]
            }
        };
        preview.render(&edits, scale).ok()
    })
}

/// The font previewed is picked: its picture stays until the page is drawn again.
pub(super) fn pick(app: &mut HaloPdfApp) {
    let Some((view, _)) = app.active_ids() else { return };
    let preview = &mut app.views[view].session.font_preview;
    if preview.shown.is_some() {
        (preview.picked, preview.asked) = (true, None);
    } else {
        preview.end();
    }
}

/// Takes the pictures that are done for view `view`.
pub(crate) fn poll(app: &mut HaloPdfApp, ctx: &egui::Context, view: usize) {
    let Some(shown) = app.views.get_mut(view) else { return };
    let Some(doc) = app.session.get(shown.id) else { return };
    let side = crate::canvas::TILE_THRESHOLD.min(ctx.input(|i| i.max_texture_side) as f32);
    let longest = doc.info.pages.get(shown.current()).map_or(1.0, |p| p.width.max(p.height).max(1.0));
    let scale = shown.render_scale(ctx.pixels_per_point()).min(side / longest);
    let preview = &mut shown.session.font_preview;
    preview.scale = scale;
    // An edit that isn't the pick, or a pick that was refused.
    if (preview.generation != doc.edit_generation()) != preview.picked && (preview.asked.is_some() || preview.shown.is_some()) {
        preview.end();
    }
    while let Some(done) = app.font_previews.try_recv() {
        let (ticket, picture) = done.result;
        let Some((_, page)) = preview.asked.filter(|(asked, _)| *asked == ticket) else { continue };
        let store = TextureStore::<()>::in_context(ctx, SALT, TextureStoreOptions::pages());
        preview.shown = picture.map(|picture| {
            let image = crate::canvas::texture_image([picture.width as usize, picture.height as usize], picture.rgba);
            (page, store.put(ctx, (), Revision::new(ticket), image))
        });
        // The page of this pass was painted before.
        ctx.request_repaint();
    }
    if preview.shown.is_some() {
        // Kept while it shows.
        let store = TextureStore::<()>::in_context(ctx, SALT, TextureStoreOptions::pages());
        let ticket = app.font_preview_ticket;
        let _ = store.state(ctx, &(), Revision::new(ticket));
    }
}
