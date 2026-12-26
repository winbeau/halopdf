//! A click beside the text of a scan. The picture there is the whole page, so the click isn't one on a picture: it selects
//! nothing, and the picture is still there to select with a right-click. Where something is drawn that no text was recognized
//! for, it says so, and offers to read that part of the page again.

use egui::{Pos2, Rect, Vec2};
use halopdf_engine::{Document, PageImage};
use halopdf_pages::ui::PageBody;
use halopdf_theme::variant::Tone;
use halopdf_ui::contract::{Politeness, Show as _};
use halopdf_ui::notices::{Notice, NoticeAction, NoticeLayout};

use super::{PageGeometry, PageSession, beside, blocks_of};

/// A click on something in a scan that has no text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Unread {
    pub(crate) page: usize,
    /// Where it was, in the page's view space.
    at: (f32, f32),
    /// The document's edits then.
    generation: u64,
    /// That part of the page is to be read again.
    pub(crate) wanted: bool,
    /// It is being read.
    pub(crate) started: bool,
}

impl Unread {
    /// The part of a page `size` large to read again, in its view space: all across it, for whole rows, and as high as a few of them.
    pub(crate) fn part(&self, (wide, high): (f32, f32)) -> [f32; 4] {
        /// How far it goes on above and below the click, in points.
        const ROWS: f32 = 48.0;
        [0.0, (self.at.1 - ROWS).max(0.0), wide, (self.at.1 + ROWS).min(high)]
    }
}

/// Whether `picture` is a scan of `page`: as large as the page, with recognized words over it.
pub(super) fn is_scan(session: &PageSession, doc: &Document, page: usize, picture: &PageImage) -> bool {
    /// How much of the page's width and height it has to cover.
    const ALL: f64 = 0.95;
    let Some(info) = doc.info.pages.get(page) else { return false };
    let [left, bottom, right, top] = info.crop.map(f64::from);
    let [x0, y0, x1, y1] = picture.visible_rect.unwrap_or(picture.rect);
    let whole = x1 - x0 >= ALL * (right - left) && y1 - y0 >= ALL * (top - bottom);
    !picture.is_form && whole && blocks_of(session, doc, page).iter().any(|block| block.invisible)
}

/// A click at `at`, in the view space of `page`, on the scan that the page is.
pub(super) fn click(session: &mut PageSession, doc: &Document, page: usize, at: (f32, f32)) {
    session.image_selection = None;
    session.objects.clear();
    session.unread = doc.shows_ink_at(page, at.into()).then(|| Unread { page, at, generation: doc.edit_generation(), wanted: false, started: false });
}

/// The height of the note with its button, in points.
const NOTE: f32 = 84.0;

/// Says beside a click on a page whose text is still being recognized that what was clicked opens once it is.
fn still_read(ui: &mut egui::Ui, session: &PageSession, doc: &Document, geo: PageGeometry<'_>) {
    let Some(selection) = &session.image_selection else { return };
    let page = selection.page;
    let read = session.being_read.as_ref().is_some_and(|pages| pages.contains(&page));
    let (Some([x, y]), Some(xf)) = (selection.waits_at().filter(|_| read), session.page_xform(page, geo)) else { return };
    // How high the line is isn't known yet: the note stays clear of one of a usual height.
    let near = Rect::from_center_size(super::user_to_screen(&xf, &doc.info, page, x, y), Vec2::new(12.0, 56.0));
    if near.intersects(geo.viewport) {
        super::editor_notes(
            ui,
            near,
            geo.viewport,
            &[(Tone::Info, tl!("This page is still being read. The text you clicked opens as soon as it is."))],
            None,
        );
    }
}

/// Says beside the click that what is there wasn't recognized, with the button to read it again.
pub(super) fn note(ui: &mut egui::Ui, body: &PageBody<'_>, session: &mut PageSession, doc: &Document, geo: PageGeometry<'_>) {
    still_read(ui, session, doc, geo);
    let Some(unread) = session.unread.filter(|unread| !unread.wanted) else { return };
    let placed = body.pages.iter().find(|placed| placed.page == unread.page);
    let Some(placed) = placed.filter(|_| unread.generation == doc.edit_generation() && session.line_editor.is_none()) else {
        session.unread = None;
        return;
    };
    let xf = geo.xform_of(placed);
    let at: Pos2 = xf.norm_to_screen(unread.at.0 / xf.pw, unread.at.1 / xf.ph);
    let near = Rect::from_center_size(at, Vec2::splat(12.0));
    if !near.intersects(geo.viewport) {
        return;
    }
    let out = beside(ui, near, geo.viewport, NOTE, |ui| {
        Notice::new(Tone::Info, tl!("No text was recognized here."))
            .layout(NoticeLayout::Card)
            .action(NoticeAction::new(tl!("Recognize this part again")))
            .announce(Politeness::Polite)
            .dismiss()
            .show(ui)
    });
    if out.action.is_some() {
        session.unread = Some(Unread { wanted: true, ..unread });
        ui.ctx().request_repaint();
    } else if out.dismissed {
        session.unread = None;
    }
}
