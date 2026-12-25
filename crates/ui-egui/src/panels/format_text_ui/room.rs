//! Room below text that a change of its format made longer: the note about what it runs over has a button that makes the change
//! again with everything under the text moved down, as one step.

use halopdf_engine::{Document, Edit};
use halopdf_pages::ui::PageBody;
use halopdf_theme::variant::Tone;
use halopdf_ui::canvas_controls::SelectionOutline;
use halopdf_ui::contract::Show as _;

use super::chosen::{self, Chosen};
use crate::HaloPdfApp;
use crate::canvas::{PageGeometry, PageSession};
use crate::edit_text_ui::{LineEditor, editor_notes};

/// The last change of format: the paragraphs as they were, with what was picked for them, and the edit of each.
#[derive(Debug)]
pub(crate) struct FormatStep {
    /// The document's edits once it was made.
    generation: u64,
    made: Vec<(LineEditor, Edit)>,
    /// The paragraphs selected with them that had what was picked already, each with how many letters come before it.
    unchanged: Vec<(LineEditor, usize)>,
}

impl FormatStep {
    pub(crate) fn new(generation: u64, made: Vec<(LineEditor, Edit)>) -> Self {
        FormatStep { generation, made, unchanged: Vec::new() }
    }

    /// With the paragraphs that the change left as they were. One that an earlier change made run over what is below gets room too.
    pub(crate) fn beside(mut self, unchanged: Vec<(LineEditor, usize)>) -> Self {
        let (over, clear): (Vec<_>, Vec<_>) = unchanged.into_iter().partition(|(ed, _)| ed.runs_over() != (false, false));
        self.made.extend(over.into_iter().map(|(ed, _)| ed.with_its_edit()));
        FormatStep { unchanged: clear, ..self }
    }
}

/// Says beside the text selected on the page, several paragraphs of it, when a change of its format made it run over what is below,
/// with the button that makes room. An open paragraph has the note at its box.
pub(crate) fn note(ui: &mut egui::Ui, body: &PageBody<'_>, session: &mut PageSession, doc: &Document, geo: PageGeometry<'_>) {
    let Some(Chosen::Text(all)) = chosen::shown(session, doc.edit_generation()) else { return };
    // Letters read in another order have no selection that shows them: their paragraphs are framed.
    let framed = session.kept.as_ref().is_some_and(chosen::Kept::is_lost);
    if framed && let Some(xf) = all.first().and_then(|ed| session.page_xform(ed.page, geo)) {
        let boxes: Vec<_> = all.iter().map(|ed| crate::edit_text_ui::paragraph_outline(&body.view, &xf, &doc.info, ed)).collect();
        let _ = SelectionOutline::solid(tl!("Selection"), &boxes).show_at(ui, xf.rect.intersect(body.rect));
    }
    let (over_text, over_drawing) = all.iter().map(LineEditor::runs_over).fold((false, false), |a, b| (a.0 || b.0, a.1 || b.1));
    let off_page = all.iter().any(LineEditor::is_off_page);
    if !(over_text || over_drawing || off_page) || session.line_editor.is_some() {
        if framed && pressed_off(ui, body.rect, None) {
            (session.kept, session.chosen) = (None, None);
        }
        return;
    }
    let Some(page) = all.first().map(|ed| ed.page) else { return };
    let Some(xf) = session.page_xform(page, geo) else { return };
    let live = all.iter().map(|ed| xf.user_rect(&doc.info, page, ed.place())).fold(egui::Rect::NOTHING, egui::Rect::union);
    if !live.intersects(body.rect) {
        return;
    }
    let mut notes = Vec::new();
    if off_page {
        notes.push((Tone::Warn, crate::edit_text_ui::past_the_page()));
    }
    if over_text {
        notes.push((Tone::Warn, tl!("This text runs over the text below or beside it.")));
    } else if over_drawing {
        notes.push((Tone::Warn, tl!("This text runs over what is drawn below or beside it.")));
    }
    let movable = (over_text || over_drawing) && doc.info.pages.get(page).is_some_and(|page| page.rotation % 360 == 0);
    let (card, taken) = editor_notes(ui, live, geo.viewport, &notes, movable.then(|| tl!("Move what is below down")));
    session.wants_room |= taken;
    if framed && pressed_off(ui, body.rect, card) {
        (session.kept, session.chosen) = (None, None);
    }
}

/// Whether a press on the page beside `card`, or Escape, puts away what is chosen there.
fn pressed_off(ui: &egui::Ui, page: egui::Rect, card: Option<egui::Rect>) -> bool {
    let beside = |at: egui::Pos2| page.contains(at) && !card.is_some_and(|card| card.contains(at));
    ui.input(|i| i.pointer.primary_pressed() && i.pointer.interact_pos().is_some_and(beside) || i.key_pressed(egui::Key::Escape))
}

/// Makes the last change of format of view `view` again where the note's button asked for that, with room below. Where there is
/// none the page stays as it is, and the reason is given.
pub(crate) fn run(app: &mut HaloPdfApp, ctx: &egui::Context, view: usize) {
    let Some(shown) = app.views.get_mut(view).filter(|shown| shown.session.wants_room) else { return };
    shown.session.wants_room = false;
    let (id, Some(step)) = (shown.id, shown.session.format_step.take()) else { return };
    let Some(doc) = app.session.get(id).filter(|doc| doc.edit_generation() == step.generation) else { return };
    let planned = doc.with_room(step.made.iter().map(|(ed, edit)| (edit.clone(), ed.grown())).collect());
    let edit = match planned {
        Ok(edit) => edit,
        Err(why) => {
            if let Some((_, edit)) = step.made.first() {
                app.refuse_edit(&edit.label(), &why);
            }
            app.views[view].session.format_step = Some(step);
            return;
        }
    };
    let open = app.views[view].session.line_editor.is_some();
    let session = &app.views[view].session;
    let kept = chosen::keep(session).or_else(|| session.kept.clone().map(chosen::Kept::anew));
    // One step for both: the change goes, and comes again with room.
    if app.session.undo(id).is_err() {
        return;
    }
    let blocks = |page: usize| app.session.get(id).map(|doc| doc.text_blocks(page)).unwrap_or_default();
    let paragraphs: Vec<_> = step.made.into_iter().map(|(ed, _)| (ed.letters_ahead(&blocks(ed.page)), ed)).map(|(ahead, ed)| (ed, ahead)).collect();
    if !app.apply_edit(ctx, edit) {
        // It could be made a moment ago; the change is there without room then, as it was.
        let _ = app.session.redo(id);
        if let (Some(doc), Some(shown)) = (app.session.get(id), app.views.get_mut(view)) {
            shown.document_changed(ctx, &doc.info);
        }
        return;
    }
    match <[_; 1]>::try_from(paragraphs) {
        Ok([(ed, ahead)]) if open => app.show_open_text(view, ed, ahead),
        Ok(one) => app.show_formatted(view, one.into(), step.unchanged, kept, None),
        Err(all) => app.show_formatted(view, all, step.unchanged, kept, None),
    }
}
