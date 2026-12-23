//! Format painter, as Word's: the brush takes the format of the selected text, or at a caret of the letter before it, and gives
//! it to the text dragged over, or to a word that is clicked. All of a paragraph gives its alignment and line spacing too, and
//! a click then paints a whole paragraph. A press of the button paints once, two quick ones until Escape or another press.
//! The keys copy a format and paste it without a brush.
//!
//! The brush works in the page's own editor: a press on closed text opens it, and the letters under the pointer are the
//! editor's selection. The page holds what the pointer does ([`Brush`]) and the app what is painted ([`Painter`]).

use std::ops::Range;

use craft::text::ui::editor::{TextSelection, click_selection};
use egui::Pos2;
use halopdf_engine::{DocId, Edit, FormatNote, TextPaint, TextPlace};

use super::{Current, Target, current};
use crate::HaloPdfApp;
use crate::canvas::PageSession;
use crate::edit_text_ui::{LineEditor, char_range, selected_bytes};

/// How soon after the first press of the button another one keeps the brush, in seconds: as long as egui takes two clicks for
/// a double one, and a little more for the way to the button and back.
const AGAIN: f64 = 0.45;

/// A format to give, and the document it is from: its fonts are that document's.
#[derive(Clone, Debug)]
pub(crate) struct Copied {
    paint: TextPaint,
    doc: DocId,
}

/// The brush in hand.
#[derive(Clone, Debug)]
pub(crate) struct Painter {
    copied: Copied,
    /// It stays in hand after painting.
    pub(crate) stays: bool,
    /// When it was taken.
    taken: f64,
}

/// What the brush does on a page.
#[derive(Debug, Default)]
pub(crate) struct Brush {
    /// It is in hand: text is painted, not moved or opened to type in.
    pub(crate) on: bool,
    /// The press on closed text, whose paragraph opened with it.
    pub(crate) stroke: Option<Stroke>,
    /// A press that began in the open text.
    pub(crate) in_editor: bool,
    /// What was painted over, to be done once the pass has shown the page.
    pub(crate) done: Option<Painted>,
    /// Escape was pressed in the text.
    pub(crate) stop: bool,
}

/// A press on closed text while the brush is in hand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stroke {
    pub(crate) page: usize,
    pub(crate) block: usize,
    /// On screen.
    pub(crate) from: Pos2,
    pub(crate) to: Pos2,
    pub(crate) released: bool,
}

/// What the brush was put on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Painted {
    /// The selection of the open paragraph.
    Text,
    /// Added text, by its page and place there.
    Added(usize, usize),
}

/// The format of what Format text formats now, to give to other text.
fn copy(app: &HaloPdfApp) -> Option<Copied> {
    let Current { target, .. } = current(app)?;
    let (_, id) = app.active_ids()?;
    let doc = app.session.get(id)?;
    let paint = match &target {
        Target::Paragraph(ed) => doc.text_paint(&place(ed, ed.selection.map_or(ed.text.len()..ed.text.len(), |s| selected_bytes(&ed.text, &s)))),
        Target::Draft(draft) => doc.added_paint(draft.page, &draft.style),
        Target::Added { page, text, .. } => doc.added_paint(*page, text),
        Target::Armed(_) => None,
    };
    paint.filter(|paint| *paint != TextPaint::default()).map(|paint| Copied { paint, doc: id })
}

/// Whether there is text whose format can be taken.
pub(crate) fn can_copy(target: Option<&Target>) -> bool {
    target.is_some_and(|target| !matches!(target, Target::Armed(_)))
}

pub(super) fn place(ed: &LineEditor, range: Range<usize>) -> TextPlace {
    TextPlace { page: ed.page, block: ed.block, text: ed.text.clone(), range }
}

/// The bytes of the open text to paint: the selected ones; at a caret the word it is in, or all of it for the format of a
/// whole paragraph.
pub(super) fn stretch(ed: &LineEditor, whole: bool) -> Range<usize> {
    let selection = ed.selection.unwrap_or_else(|| TextSelection::caret_at(ed.text.chars().count()));
    if !selection.is_empty() {
        return selected_bytes(&ed.text, &selection);
    }
    if whole {
        return 0..ed.text.len();
    }
    let word = click_selection(&ed.text, selection.caret, false, 0..0, 2);
    selected_bytes(&ed.text, &TextSelection::new(word.start, word.end))
}

/// A press of the brush's button.
pub(crate) fn press(app: &mut HaloPdfApp, ctx: &egui::Context) {
    let now = ctx.input(|i| i.time);
    match app.painter.as_mut() {
        Some(painter) if !painter.stays && now - painter.taken < AGAIN => painter.stays = true,
        Some(_) => stop(app),
        None => take(app, ctx, now),
    }
}

/// Takes the brush in hand with the format of the text there is.
fn take(app: &mut HaloPdfApp, ctx: &egui::Context, now: f64) {
    let Some(copied) = copy(app) else { return };
    let Some((view, id)) = app.active_ids() else { return };
    // What was typed goes on the page first: painting is a step of its own.
    let session = &app.views[view].session;
    if let Some(ed) = session.line_editor.clone() {
        if ed.has_changes() {
            app.apply_line_format(ctx, view, ed);
        }
    } else if session.content.draft.is_some() && !app.close_text_editors(ctx, view, id) {
        return;
    }
    app.quick_tool = crate::QuickTool::EditText;
    app.painter = Some(Painter { copied, stays: false, taken: now });
    let session = &mut app.views[view].session;
    session.brush = Brush { on: true, ..Brush::default() };
    if let Some(ed) = session.line_editor.as_mut() {
        ed.focus = true;
    }
    let how = tl!("Format painter is on. Drag over text or click a word to give it the format. Escape stops.");
    craft::ui::runtime::access::announce(ctx, how, craft::ui::runtime::access::Politeness::Polite);
}

/// Puts the brush down.
pub(crate) fn stop(app: &mut HaloPdfApp) {
    if app.painter.take().is_none() {
        return;
    }
    for view in &mut app.views {
        view.session.brush = Brush::default();
        if let Some(ed) = view.session.line_editor.as_mut() {
            ed.focus = true;
        }
    }
}

/// Paints what the brush was put on in view `view`, once the pass has shown its page.
pub(crate) fn run(app: &mut HaloPdfApp, ctx: &egui::Context, view: usize) {
    let Some(painter) = app.painter.clone() else { return };
    let Some(shown) = app.views.get_mut(view) else { return };
    let (id, brush) = (shown.id, &mut shown.session.brush);
    let (painted, stopped) = (brush.done.take(), std::mem::take(&mut brush.stop));
    // Another tool, or another document, whose text can't have this one's fonts.
    if stopped || app.quick_tool != crate::QuickTool::EditText || id != painter.copied.doc {
        stop(app);
        return;
    }
    brush.on = true;
    let Some(painted) = painted else { return };
    let applied = match painted {
        Painted::Text => paint_open(app, ctx, view, &painter.copied),
        Painted::Added(page, index) => paint_added(app, ctx, (page, index), &painter.copied.paint),
    };
    if applied && !painter.stays {
        stop(app);
    }
}

/// Gives the open text of view `view` the format `copied`. Whether it has it.
fn paint_open(app: &mut HaloPdfApp, ctx: &egui::Context, view: usize, copied: &Copied) -> bool {
    let Some(ed) = app.views.get(view).and_then(|v| v.session.line_editor.clone()) else { return false };
    let mut ed = app.with_letters_down(ctx, view, ed);
    let range = stretch(&ed, copied.paint.paragraph.is_some());
    if range.is_empty() {
        return false;
    }
    ed.selection = Some(char_range(&ed.text, &range));
    let place = place(&ed, range);
    app.change_open_text(ctx, view, ed, Edit::PaintText { place, paint: Box::new(copied.paint.clone()) })
}

/// Gives added text `index` of `page` the format `paint`. Whether it has as much of it as it can.
fn paint_added(app: &mut HaloPdfApp, ctx: &egui::Context, (page, index): (usize, usize), paint: &TextPaint) -> bool {
    let Some((view, id)) = app.active_ids() else { return false };
    let Some(doc) = app.session.get(id) else { return false };
    let text = match doc.added().iter().filter(|a| a.page == page).nth(index).map(|a| &a.content) {
        Some(halopdf_engine::AddedContent::Text(text)) => text.clone(),
        _ => return false,
    };
    let Some((painted, notes)) = doc.painted_added(page, &text, paint) else { return false };
    if painted != text && !app.apply_edit(ctx, Edit::UpdateContent { page, index, content: halopdf_engine::AddedContent::Text(painted) }) {
        return false;
    }
    app.views[view].session.content.selected = Some((page, index));
    if let Some(note) = notes.first() {
        app.notify(note_text(*note).to_owned());
    }
    true
}

/// ⇧⌘C: copies the format of the text being edited.
pub(super) fn copy_key(app: &mut HaloPdfApp) {
    app.copied_format = copy(app).or(app.copied_format.take());
}

/// ⇧⌘V: gives the copied format to the selected text, or to the word the caret is in. One from another document leaves its
/// fonts behind.
pub(super) fn paste_key(app: &mut HaloPdfApp, ctx: &egui::Context) {
    let Some(mut copied) = app.copied_format.clone() else {
        app.notify_tr("Copy the format of some text first.");
        return;
    };
    let Some(Current { view, target, .. }) = current(app) else { return };
    if app.views.get(view).map(|v| v.id) != Some(copied.doc) {
        copied.paint.fonts = Default::default();
    }
    match target {
        Target::Paragraph(_) => {
            paint_open(app, ctx, view, &copied);
        }
        Target::Draft(draft) => {
            let page = draft.page;
            let painted = app.active_ids().and_then(|(_, id)| app.session.get(id)?.painted_added(page, &draft.style, &copied.paint));
            let Some((style, notes)) = painted else { return };
            app.restyle_draft(ctx, view, style);
            if let Some(note) = notes.first() {
                app.notify(note_text(*note).to_owned());
            }
        }
        Target::Added { page, index, .. } => {
            paint_added(app, ctx, (page, index), &copied.paint);
        }
        Target::Armed(_) => {}
    }
}

/// Clear formatting, for what Format text formats now. Text that has none says so.
pub(super) fn clear(app: &mut HaloPdfApp, ctx: &egui::Context) {
    let Some(Current { view, target, .. }) = current(app) else { return };
    let depth = |app: &HaloPdfApp| app.active_ids().and_then(|(_, id)| app.session.get(id)).map_or(0, |doc| doc.undo_depth());
    let before = depth(app);
    let mut changed = true;
    match target {
        Target::Paragraph(ed) => {
            let mut ed = Box::new(app.with_letters_down(ctx, view, *ed));
            let range = ed.selection.filter(|s| !s.is_empty()).map_or(0..ed.text.len(), |s| selected_bytes(&ed.text, &s));
            let edit = Edit::clear_text_format(&place(&ed, range));
            let own = ed.clone();
            if let Edit::ClearTextFormat { place } = &edit {
                ed.text.clone_from(&place.text);
            }
            let refused = !app.change_open_text(ctx, view, *ed, edit);
            if refused && let Some(shown) = app.views.get_mut(view) {
                // The page has its superscripts still.
                shown.session.line_editor = Some(*own);
            }
            let said = app.active_ids().and_then(|(_, id)| app.session.get(id)).is_some_and(|doc| !doc.edit_notices.is_empty());
            changed = refused || said || depth(app) != before;
        }
        Target::Draft(draft) => {
            let style = plain_added(&draft.style);
            changed = style != draft.style;
            app.restyle_draft(ctx, view, style);
        }
        Target::Added { page, index, text } => {
            let style = plain_added(&text);
            changed = style != text;
            if changed {
                app.apply_edit(ctx, Edit::UpdateContent { page, index, content: halopdf_engine::AddedContent::Text(style) });
            }
        }
        Target::Armed(style) => app.text_style = plain_added(&style),
    }
    if !changed {
        app.notify_tr("This text has no formatting to clear.");
    }
}

/// Added text without a weight, a slant, a colour or a spacing of its own. Its font and size are those of all of it.
fn plain_added(text: &halopdf_engine::AddedText) -> halopdf_engine::AddedText {
    let mut plain = halopdf_engine::AddedText { bold: false, italic: false, char_spacing: 0.0, ..text.clone() };
    plain.set_color([0.0; 3]);
    plain
}

/// What a change of format left out, in the interface language.
pub(crate) fn note_text(note: FormatNote) -> &'static str {
    match note {
        FormatNote::StyleKept => {
            tl!(
                "Some letters stay bold or italic: their font has no plain version in this document or on this computer, and another font wasn't used instead."
            )
        }
        FormatNote::FontGone => tl!("The copied font is no longer in the document, so the text kept its own."),
        FormatNote::FontKept => tl!("This text kept its font: text that is turned or runs from right to left can't take another one yet."),
        FormatNote::ParagraphKept => tl!("The letters have the format, but the paragraph couldn't take the alignment and line spacing."),
        FormatNote::NoLinesOnScan => tl!("Text on a scan can't be underlined or struck through yet"),
        FormatNote::NoLinesOnAdded => tl!("Added text can't be underlined or struck through yet"),
        FormatNote::NearestFont => tl!("Added text can't use this font, so it has the standard font that is most like it."),
    }
}

/// A press on closed text while the brush is in hand: its paragraph opens at once, and the letters under the pointer are
/// selected in it until the release ([`Brush::stroke`]).
pub(crate) fn stroke_on(session: &mut PageSession, page: usize, block: usize, phase: &craft::behavior::PressPhase) -> bool {
    use craft::behavior::PressPhase;
    let (from, to, released) = match phase {
        PressPhase::Down { start, .. } => (start.origin, start.origin, false),
        PressPhase::Held { start, pos, .. } | PressPhase::DragStart { start, pos, .. } | PressPhase::Drag { start, pos, .. } => {
            (start.origin, *pos, false)
        }
        PressPhase::Release { start, pos, .. } => (start.origin, *pos, true),
        PressPhase::Cancel { .. } => {
            session.brush.stroke = None;
            return false;
        }
        _ => return false,
    };
    session.brush.stroke = Some(Stroke { page, block, from, to, released });
    true
}
