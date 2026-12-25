//! Shared text-or-area marking tool (Redact and Highlight, L-262): a press over text selects it,
//! a press on free page space draws a box that becomes one mark.

use egui::Pos2;
use halopdf_behavior::{CancelReason, Cursor, CursorIcon};
use halopdf_engine::rect_quad;
use halopdf_pages::ui::PlacedPage;
use halopdf_render::DocInfo;
use halopdf_ui::canvas::{CanvasTool, ToolAction, ToolContext, ToolPath, ToolPointer};
use halopdf_ui::primitives::Draw;

use crate::QuickTool;
use crate::canvas::PageXform;
use crate::canvas::page_select::PageSelectTool;
use crate::canvas::{PageBoxDrag, PageGeometry, PageSession, ToolMarks};

/// The smallest box, in screen points on each side, that counts as a mark.
const LEAST_BOX: f32 = 3.0;

/// What the pointer's press is doing. The tool is built each pass, so the session holds this from the press to the
/// release.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum AreaMarkGesture {
    #[default]
    Idle,
    /// A text selection the select tool runs, begun on this page.
    Text { page: usize },
    /// A box being drawn off text.
    Box,
}

/// What a finished gesture asks the document for.
pub(crate) enum AreaMarkResult {
    /// A box on `page`, as a user-space quad, made by `made_by`.
    Area { made_by: QuickTool, page: usize, quad: [f64; 8] },
    /// A text selection that ended for `made_by`; the selection holds what to mark.
    Text { made_by: QuickTool, page: usize },
}

impl AreaMarkResult {
    /// Hands the finished gesture to the session as pending marks, or as a refusal when a
    /// selected page's text could not be read; `geo` places the pages of the pass.
    pub(crate) fn land(self, session: &mut PageSession, info: &DocInfo, geo: PageGeometry<'_>) {
        match self {
            Self::Area { made_by, page, quad } => {
                session.pending_marks = Some((made_by, vec![(page, vec![quad])], page));
            }
            Self::Text { made_by, page } => land_selection(session, made_by, true, Some(page), info, geo),
        }
    }
}

/// Marks a Redact selection that waited for pages still to be read, once they are: called every pass the tool is in hand.
pub(crate) fn land_waiting(session: &mut PageSession, info: &DocInfo, geo: PageGeometry<'_>) {
    if session.pending_marks.is_none() && session.pending_edit.is_none() {
        land_selection(session, QuickTool::Redact, false, None, info, geo);
    }
}

/// Across pages: a mark on each page the selection covers, once all are read; refused when one of them could not be
/// read, rather than leave it unmarked.
fn land_selection(session: &mut PageSession, made_by: QuickTool, finished: bool, page: Option<usize>, info: &DocInfo, geo: PageGeometry<'_>) {
    match session.tool_marks(made_by, finished, page, made_by == QuickTool::Redact, info, geo) {
        ToolMarks::Marks(marks, head) => {
            session.clear_selection();
            session.pending_marks = Some((made_by, marks, head));
        }
        ToolMarks::Unreadable => session.redaction_refused = true,
        ToolMarks::None => {}
    }
}

/// The shared text-or-box marking tool for one pass (Redact and Highlight off text).
pub(crate) struct AreaMarkTool<'a> {
    made_by: QuickTool,
    select: PageSelectTool<'a>,
    drag: &'a mut PageBoxDrag,
    gesture: &'a mut AreaMarkGesture,
    placed: &'a [PlacedPage],
    /// The view's rotation, in degrees clockwise.
    rotation: u16,
    info: &'a DocInfo,
    over_text: Box<dyn Fn(Pos2) -> bool + 'a>,
    finished: &'a mut Option<AreaMarkResult>,
}

impl<'a> AreaMarkTool<'a> {
    /// The tool over the placed pages, with the select tool that runs text selections, the session's box drag and
    /// gesture, the test of whether a screen point is over text (the same one the I-beam uses), and the slot where
    /// a finished gesture lands.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        made_by: QuickTool,
        select: PageSelectTool<'a>,
        drag: &'a mut PageBoxDrag,
        gesture: &'a mut AreaMarkGesture,
        placed: &'a [PlacedPage],
        rotation: u16,
        info: &'a DocInfo,
        over_text: impl Fn(Pos2) -> bool + 'a,
        finished: &'a mut Option<AreaMarkResult>,
    ) -> Self {
        Self { made_by, select, drag, gesture, placed, rotation, info, over_text: Box::new(over_text), finished }
    }

    fn placed_at(&self, p: Pos2) -> Option<&'a PlacedPage> {
        self.placed.iter().find(|placed| placed.rect.contains(p))
    }

    /// A screen point of `placed` in the page's user space.
    fn to_user(&self, placed: &PlacedPage, p: Pos2) -> Option<[f64; 2]> {
        let page = self.info.pages.get(placed.page)?;
        let xf = PageXform::of(placed, self.rotation, (page.width, page.height));
        let (vx, vy) = xf.screen_to_view(p);
        let u = page.view_to_user(vx, vy);
        Some([u[0] as f64, u[1] as f64])
    }
}

impl CanvasTool for AreaMarkTool<'_> {
    fn each_pass(&mut self, cx: &mut ToolContext<'_>) {
        self.select.each_pass(cx);
    }

    fn press(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) -> ToolAction {
        let Some(placed) = self.placed_at(pointer.pos) else { return ToolAction::Ignored };
        if (self.over_text)(pointer.pos) {
            let action = self.select.press(pointer, cx);
            match action {
                ToolAction::Claimed => *self.gesture = AreaMarkGesture::Text { page: placed.page },
                // A double click selects a word whole: Redact ends the selection at once; Highlight follows
                // up through `page_after_text`.
                ToolAction::Done if self.made_by == QuickTool::Redact => {
                    *self.finished = Some(AreaMarkResult::Text { made_by: self.made_by, page: placed.page });
                }
                _ => {}
            }
            return action;
        }
        self.drag.press(placed, pointer.pos);
        *self.gesture = AreaMarkGesture::Box;
        ToolAction::Claimed
    }

    fn drag(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) {
        match *self.gesture {
            AreaMarkGesture::Text { .. } => self.select.drag(pointer, cx),
            AreaMarkGesture::Box => self.drag.drag(pointer.pos),
            AreaMarkGesture::Idle => {}
        }
    }

    fn release(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) {
        match std::mem::take(self.gesture) {
            AreaMarkGesture::Text { page } => {
                self.select.release(pointer, cx);
                if self.made_by == QuickTool::Redact {
                    *self.finished = Some(AreaMarkResult::Text { made_by: self.made_by, page });
                }
            }
            AreaMarkGesture::Box => {
                self.drag.drag(pointer.pos);
                // A click with no drag marks nothing: `release` gives no box below the least size.
                if let Some((page, rect)) = self.drag.release(LEAST_BOX)
                    && let Some(placed) = self.placed.iter().find(|p| p.page == page)
                    && let (Some(a), Some(b)) = (self.to_user(placed, rect.min), self.to_user(placed, rect.max))
                {
                    *self.finished = Some(AreaMarkResult::Area { made_by: self.made_by, page, quad: rect_quad([a[0], a[1], b[0], b[1]]) });
                }
            }
            AreaMarkGesture::Idle => {}
        }
    }

    fn hover(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) {
        self.select.hover(pointer, cx);
    }

    fn cancel(&mut self, reason: CancelReason, cx: &mut ToolContext<'_>) {
        if matches!(std::mem::take(self.gesture), AreaMarkGesture::Text { .. }) {
            self.select.cancel(reason, cx);
        }
        *self.drag = PageBoxDrag::default();
    }

    fn paint(&self, draw: &Draw<'_>, cx: &ToolContext<'_>) {
        self.select.paint(draw, cx);
        self.drag.paint(cx);
    }

    fn command_form(&self) -> ToolPath {
        ToolPath::Command("the Mark Page Range command")
    }

    fn cursor(&self, cx: &ToolContext<'_>) -> Cursor {
        match cx.pointer {
            Some(p) if self.placed_at(p.pos).is_some() && !(self.over_text)(p.pos) => Cursor::System(CursorIcon::Crosshair),
            _ => self.select.cursor(cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use egui_kittest::Harness;
    use halopdf_host::{AppInfo, Host, ManualJobs};
    use halopdf_pages::ui::{TextSelection, TextSpan};

    use crate::HaloPdfApp;

    type App = Harness<'static, HaloPdfApp>;

    const PAGES: &[u8] = b"%PDF-1.7
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj
2 0 obj << /Type /Pages /Kids [4 0 R 5 0 R 6 0 R] /Count 3 /MediaBox [0 0 200 100] /Resources << /Font << /F1 3 0 R >> >> >> endobj
3 0 obj << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> endobj
4 0 obj << /Type /Page /Parent 2 0 R /Contents 7 0 R >> endobj
5 0 obj << /Type /Page /Parent 2 0 R /Contents 7 0 R >> endobj
6 0 obj << /Type /Page /Parent 2 0 R /Contents 7 0 R >> endobj
7 0 obj << /Length 39 >> stream
BT /F1 14 Tf 20 50 Td (Secret name) Tj ET
endstream endobj
trailer << /Root 1 0 R >>
%%EOF";

    /// Three pages with a line each, in view and read but for the second, whose text is not there yet; the text of all
    /// three is selected.
    fn selected() -> App {
        let jobs = Arc::new(ManualJobs::new());
        let held = jobs.clone();
        let mut h = Harness::builder().with_size(egui::vec2(1200.0, 1000.0)).build_eframe(move |cc| {
            HaloPdfApp::install_runtime(&cc.egui_ctx);
            let info = AppInfo { id: "halopdf", name: "HaloPDF", version: "0" };
            let mut app = HaloPdfApp::for_unit_tests_on(Arc::new(Host::builder(info).jobs(held).build()));
            let ctx = egui::Context::default();
            app.set_option(&ctx, "language", "en").expect("English");
            app.open_bytes(&ctx, "doc.pdf", None, PAGES.to_vec()).expect("opens");
            app.set_option(&ctx, "layout", "continuous").expect("a layout");
            app.set_option(&ctx, "zoom", "100").expect("a size");
            app
        });
        for _ in 0..8 {
            jobs.run_all();
            h.run_steps(2);
        }
        let session = &mut h.state_mut().views[0].session;
        assert_eq!(session.texts.len(), 3, "every page is read");
        session.texts.remove(&1);
        session.text.selection = Some(TextSelection::new(0, TextSpan::run(0, 2, 5)));
        h
    }

    fn pick_redact(h: &mut App) {
        let ctx = h.ctx.clone();
        assert!(h.state_mut().execute(&ctx, "redact.mark"));
        h.run_steps(3);
    }

    fn marks(h: &App) -> usize {
        let app = h.state();
        app.session.get(app.views[0].id).map_or(0, halopdf_engine::Document::redaction_marks)
    }

    fn told(h: &mut App) -> bool {
        let ctx = h.ctx.clone();
        crate::notices::texts(h.state_mut(), &ctx).iter().any(|text| text.contains("could not be read, so nothing was marked for redaction"))
    }

    /// A page whose text can't be read would be left as it is among marked ones: nothing is marked, and the user is told.
    #[test]
    fn redaction_refuses_a_selection_over_an_unreadable_page() {
        let mut h = selected();
        h.state_mut().views[0].session.text_failed.insert(1);
        pick_redact(&mut h);
        assert_eq!(marks(&h), 0, "not the two that were read either");
        assert!(told(&mut h));
        assert!(h.state().views[0].session.text.selection.is_some(), "the text stays selected");
    }

    /// The same when that is found out only while the selection waits for the page.
    #[test]
    fn redaction_refuses_a_waiting_selection_when_a_page_turns_out_unreadable() {
        let mut h = selected();
        pick_redact(&mut h);
        assert!(marks(&h) == 0 && !told(&mut h), "it waits");
        h.state_mut().views[0].session.text_failed.insert(1);
        h.run_steps(3);
        assert_eq!(marks(&h), 0);
        assert!(told(&mut h));
        assert!(h.state().views[0].session.marks_waiting.is_none(), "it waits no more");
    }
}
