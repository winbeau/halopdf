//! The Edit text tool on the canvas background: an area selection of the page's objects, and the keys of
//! what is selected (arrows move it, Delete removes it, Escape lets go). Tab goes from paragraph to paragraph, whose box shows
//! where it is, and Enter opens it; Escape comes back to the box, and from there puts the tool down.

use halopdf_behavior::press::PressState;
use halopdf_behavior::{CancelReason, Cursor, CursorIcon};
use halopdf_engine::Document;
use halopdf_keymap::{Chord, Key, Mods};
use halopdf_pages::ui::PlacedPage;
use halopdf_render::DocInfo;
use halopdf_ui::canvas::{CanvasTool, ToolAccess, ToolAction, ToolClaims, ToolContext, ToolKey, ToolPath, ToolPointer};
use halopdf_ui::primitives::Draw;

use crate::canvas::{PageGeometry, PageSession};
use crate::object_ui;

const NEXT: Chord = Chord::plain(Key::Tab);
const PREVIOUS: Chord = Chord::new(Mods::SHIFT, Key::Tab);
/// How many pages without a paragraph Tab looks past for the next one.
const PAGES_AHEAD: usize = 32;

/// Edit text's tool of the canvas: what the families' parts leave of a press, and the keys.
pub(crate) struct EditTextTool<'a> {
    session: &'a mut PageSession,
    doc: &'a Document,
    info: &'a DocInfo,
    /// The pages shown this pass.
    placed: &'a [PlacedPage],
    /// The canvas background's press of this pass: the area selection's span is read from it.
    press: &'a PressState,
    /// The page sizes and rotation the pages are placed with.
    geo: PageGeometry<'a>,
    /// A pointer button is down this pass.
    button_held: bool,
    /// The page shown, where Tab starts.
    current: usize,
}

impl<'a> EditTextTool<'a> {
    /// The tool over the page session of document `doc`, built each pass with the pages shown and the background
    /// press of the pass; the tool keeps nothing between passes.
    pub(crate) fn new(
        session: &'a mut PageSession,
        doc: &'a Document,
        info: &'a DocInfo,
        placed: &'a [PlacedPage],
        press: &'a PressState,
        geo: PageGeometry<'a>,
    ) -> Self {
        Self { session, doc, info, placed, press, geo, button_held: false, current: 0 }
    }

    /// The tool with a pointer button down this pass (`held`): Delete waits for it to come up.
    #[must_use]
    pub(crate) fn button_held(mut self, held: bool) -> Self {
        self.button_held = held;
        self
    }

    /// The tool with page `current` shown.
    #[must_use]
    pub(crate) fn current(mut self, current: usize) -> Self {
        self.current = current;
        self
    }

    /// Something is selected that an arrow moves or Delete removes.
    fn has_selection(&self) -> bool {
        self.session.objects.count() > 0 || self.session.image_selection.is_some() || self.session.content.selected.is_some()
    }

    /// The paragraph Tab goes to from the one whose box is selected, or from the page shown: the next one, or with `back` the
    /// one before, on this page or on another. `None` past the last one.
    fn beside(&self, back: bool) -> Option<(usize, usize)> {
        let on = |page: usize| -> Vec<usize> {
            let blocks = crate::edit_text_ui::blocks_of(self.session, self.doc, page);
            let shown = blocks.iter().enumerate().filter(|(_, block)| !block.text.trim().is_empty() && !crate::edit_text_ui::maybe_artwork(block));
            shown.map(|(at, _)| at).collect()
        };
        let from = self.session.objects.paragraph();
        let page = from.map_or(self.current, |(page, _)| page);
        let own = on(page);
        let here = match (from, back) {
            (Some((_, at)), false) => own.iter().find(|own| **own > at),
            (Some((_, at)), true) => own.iter().rfind(|own| **own < at),
            (None, false) => own.first(),
            (None, true) => own.last(),
        };
        if let Some(at) = here {
            return Some((page, *at));
        }
        let pages: Vec<usize> =
            if back { (0..page).rev().take(PAGES_AHEAD).collect() } else { (page + 1..self.info.pages.len()).take(PAGES_AHEAD).collect() };
        pages.into_iter().find_map(|page| if back { on(page).pop() } else { on(page).first().copied() }.map(|at| (page, at)))
    }

    /// Looks for the paragraphs beside the one Tab is on, once for each place.
    fn look_beside(&mut self) {
        let from = (self.doc.edit_generation(), self.current, self.session.objects.paragraph());
        if self.session.objects.beside.is_none_or(|beside| beside.from != from) {
            let beside = object_ui::Beside { from, next: self.beside(false), previous: self.beside(true) };
            self.session.objects.beside = Some(beside);
        }
    }

    /// Goes with the box to paragraph `at` of `page`, which comes into view.
    fn go_to(&mut self, (page, at): (usize, usize)) {
        object_ui::select_box(self.session, self.doc, page, at);
        self.session.objects.take_keys();
        let rect = crate::edit_text_ui::blocks_of(self.session, self.doc, page).get(at).map(|block| block.rect.map(|v| v as f32));
        let on_screen = |rect: [f32; 4]| self.session.page_xform(page, self.geo).map(|xf| xf.user_rect(self.info, page, rect));
        let seen = rect.and_then(on_screen).is_some_and(|rect| self.geo.viewport.contains_rect(rect));
        self.session.pending_page = Some((page, rect.filter(|_| !seen)));
    }

    /// Queue `edit` for the app to apply, when there is one.
    fn queue(&mut self, edit: Option<halopdf_engine::Edit>) {
        if edit.is_some() {
            self.session.pending_edit = edit;
        }
    }
}

impl CanvasTool for EditTextTool<'_> {
    fn each_pass(&mut self, _cx: &mut ToolContext<'_>) {
        self.look_beside();
    }

    fn press(&mut self, pointer: &ToolPointer, _cx: &mut ToolContext<'_>) -> ToolAction {
        if self.session.objects.input_blocked() {
            return ToolAction::Ignored;
        }
        let Some((page, xf)) = self.session.page_xforms(self.geo).into_iter().find(|(_, xf)| xf.rect.contains(pointer.pos)) else {
            return ToolAction::Ignored;
        };
        // A press with Shift or ⌘ on an object toggles it; where none lies it starts an area selection
        // that adds to the selection.
        if (pointer.mods.shift || pointer.mods.cmd || pointer.mods.ctrl)
            && object_ui::modified_press_at(self.session, self.doc, self.info, page, &xf, pointer.pos)
        {
            return ToolAction::Done;
        }
        let edit = object_ui::begin_marquee(self.session, pointer.mods);
        self.queue(edit);
        ToolAction::Claimed
    }

    fn drag(&mut self, _pointer: &ToolPointer, _cx: &mut ToolContext<'_>) {}

    fn release(&mut self, pointer: &ToolPointer, _cx: &mut ToolContext<'_>) {
        if self.session.objects.input_blocked() {
            return;
        }
        if let Some(start) = self.press.phase.start() {
            object_ui::end_marquee(self.session, self.doc, self.info, start, pointer.mods, pointer.pos, self.geo);
        }
    }

    fn cancel(&mut self, _reason: CancelReason, _cx: &mut ToolContext<'_>) {}

    fn claims(&self) -> ToolClaims {
        let claims = if self.has_selection() { ToolClaims::NONE.deletes().nudges() } else { ToolClaims::NONE };
        // Past the first and the last paragraph Tab goes on to the other controls.
        let beside = self.session.objects.beside;
        match (beside.is_some_and(|beside| beside.next.is_some()), beside.is_some_and(|beside| beside.previous.is_some())) {
            (true, true) => claims.keys(&[NEXT, PREVIOUS]),
            (true, false) => claims.keys(&[NEXT]),
            (false, true) => claims.keys(&[PREVIOUS]),
            (false, false) => claims,
        }
    }

    /// The paragraph whose box is selected says what it is.
    fn access(&self, _cx: &ToolContext<'_>) -> Option<ToolAccess> {
        let text = self.session.objects.paragraph_text()?;
        Some(ToolAccess::new(tl!("Paragraph")).value(text).description(tl!("Press Enter to edit it, Tab for the next one, Escape to stop")))
    }

    fn key(&mut self, key: &ToolKey, _cx: &mut ToolContext<'_>) -> bool {
        match key {
            ToolKey::Nudge { direction, mods, .. } => {
                // With Alt they go back and forward in the views, as with the keyboard anywhere else.
                if mods.alt && direction.x != 0.0 {
                    self.session.run = Some(if direction.x < 0.0 { "view.previous_view" } else { "view.next_view" });
                    return true;
                }
                if !self.has_selection() {
                    return false;
                }
                let edit = object_ui::nudge(self.session, self.doc, *direction, mods.shift, self.geo);
                self.queue(edit);
                true
            }
            ToolKey::Delete { .. } => {
                if !self.has_selection() {
                    return false;
                }
                // Delete waits for the button to come up: the press held would then name another item, whose
                // drag or click would follow. The key is still the tool's.
                if self.button_held {
                    return true;
                }
                let edit = object_ui::delete(self.session)
                    .or_else(|| crate::edit_text_ui::delete_picture(self.session, self.placed, self.geo.viewport))
                    .or_else(|| crate::content_ui::delete_selected(self.session));
                self.queue(edit);
                true
            }
            ToolKey::Kept(chord) if [NEXT, PREVIOUS].contains(chord) => {
                self.look_beside();
                let to = self.session.objects.beside.and_then(|beside| if *chord == PREVIOUS { beside.previous } else { beside.next });
                if let Some(to) = to {
                    self.go_to(to);
                    self.look_beside();
                }
                to.is_some()
            }
            ToolKey::Submit => {
                let Some((page, block)) = self.session.objects.paragraph() else { return false };
                self.session.objects.clear();
                let edit = crate::edit_text_ui::open_by_click(self.session, self.doc, page, block, self.geo);
                self.queue(edit);
                true
            }
            ToolKey::Cancel => {
                if let Some(image) = &mut self.session.image_selection
                    && image.crop.take().is_some()
                {
                    return true;
                }
                let had_objects = self.session.objects.let_go();
                let deselected = crate::content_ui::deselect(self.session);
                had_objects || deselected
            }
            _ => false,
        }
    }

    fn paint(&self, draw: &Draw<'_>, cx: &ToolContext<'_>) {
        let Some(rect) = object_ui::marquee_rect(&self.press.phase) else { return };
        crate::prepare::tool::marquee_fill(draw, cx, rect);
    }

    fn command_form(&self) -> ToolPath {
        ToolPath::Command("the Select All command, the arrow keys and Delete")
    }

    fn cursor(&self, _cx: &ToolContext<'_>) -> Cursor {
        if object_ui::marquee_rect(&self.press.phase).is_some() { Cursor::System(CursorIcon::Crosshair) } else { Cursor::System(CursorIcon::Default) }
    }
}
