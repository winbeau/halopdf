//! Stories of the pins, the thread popover and the composer.

use egui::{Rect, Ui, Vec2, pos2, vec2};
use halopdf_ui::buttons::Button;
use halopdf_ui::contract::{Show as _, clicked};
use halopdf_ui::testing::{Drive, StoryData, StoryOutput, story};

use super::{CommentComposer, ComposerClose, ComposerDraft, NoteDrafts, NotePopup, NotePopupMessage};

const NOW: i64 = 90_000;

#[story(CommentComposer<'static>, covers = [Default], drive = Drive::Never)]
fn comment_composer_open(ui: &mut Ui, data: &mut StoryData) -> StoryOutput {
    let opener = Button::new("Add").show(ui);
    let draft = data.value("draft", String::new());
    let _ = CommentComposer::new(Some(pos2(40.0, 60.0)), draft).show(ui);
    opener.into()
}

#[story(CommentComposer<'static>, covers = [], drive = Drive::Never)]
fn comment_composer_edit_draft(ui: &mut Ui, data: &mut StoryData) -> StoryOutput {
    let opener = Button::new("Edit").show(ui);
    let draft = data.value("draft", "Move this heading up.\n\n".to_owned());
    let _ = CommentComposer::new(Some(pos2(40.0, 60.0)), draft)
        .header("Typewriter", "Ana")
        .draft_kind(ComposerDraft::EditVerbatim)
        .close(ComposerClose::OnPostOrCancel)
        .show(ui);
    opener.into()
}

#[story(CommentComposer<'static>, covers = [], drive = Drive::Never)]
fn comment_composer_hint(ui: &mut Ui, data: &mut StoryData) -> StoryOutput {
    let opener = Button::new("Insert").show(ui);
    let draft = data.value("draft", String::new());
    let _ = CommentComposer::new(Some(pos2(40.0, 60.0)), draft).header("Inserted Text", "Ana").hint("Text to insert").show(ui);
    opener.into()
}

#[story(CommentComposer<'static>, covers = [], drive = Drive::Never)]
fn comment_composer_long_text(ui: &mut Ui, data: &mut StoryData) -> StoryOutput {
    let opener = Button::new("Add").show(ui);
    let text = "The caption under the second figure runs into the margin on the printed proof, and the figure number \
                does not match the one the text cites. Check both against the list of figures before the next round.";
    let draft = data.value("draft", text.to_owned());
    let _ = CommentComposer::new(Some(pos2(40.0, 60.0)), draft).header("Sticky Note", "Bo").draft_kind(ComposerDraft::Edit).show(ui);
    opener.into()
}

/// A note's message: the note itself at depth 0, a reply deeper.
fn note_message(id: u64, author: &'static str, text: &'static str, depth: usize) -> NotePopupMessage<'static> {
    NotePopupMessage { id, title: "Sticky Note", author, text, modified: Some(NOW - 600 * id as i64), depth, editable: depth == 0 }
}

/// Where the story's note popup first opens, from the end corner of its opener.
const POPUP_OFFSET: Vec2 = vec2(80.0, 40.0);
/// The size the story's note popup first opens at.
const POPUP_SIZE: Vec2 = vec2(260.0, 200.0);

/// A note pop-up over `messages`, opened from a button: the button's rect stands for the note's mark.
/// The drafts and the window's rect live in the story's data, as a host keeps them, so a reply box, typed text, a move
/// and a resize last across frames.
fn note_popup(ui: &mut Ui, data: &mut StoryData, messages: &[NotePopupMessage<'_>], allowed: bool, drafts: NoteDrafts) -> StoryOutput {
    let opener = Button::new("Open note").show(ui);
    let open = data.value("open", false);
    *open |= clicked(&opener);
    if *open {
        let mark = opener.rect;
        let at = *data.value("rect", None::<Rect>);
        let rect = at.unwrap_or_else(|| Rect::from_min_size(mark.right_bottom() + POPUP_OFFSET, POPUP_SIZE));
        let drafts = data.value("drafts", drafts);
        let shown = NotePopup::new(1, "Note", rect, messages, drafts)
            .color(Some([224, 48, 48]))
            .anchor(mark, opener.hovered())
            .now(NOW)
            .allowed(allowed)
            .show(ui);
        if let Some((placed, _)) = shown.placed {
            *data.value("rect", None::<Rect>) = Some(placed);
        }
        *data.value("open", false) = !shown.closed;
    }
    opener.into()
}

#[story(NotePopup<'static>, covers = [Default], drive = Drive::Never)]
fn note_popup_open(ui: &mut Ui, data: &mut StoryData) -> StoryOutput {
    let messages = [note_message(1, "Ana", "Tighten the leading in this paragraph.", 0)];
    note_popup(ui, data, &messages, true, NoteDrafts::default())
}

#[story(NotePopup<'static>, covers = [], drive = Drive::Never)]
fn note_popup_replies(ui: &mut Ui, data: &mut StoryData) -> StoryOutput {
    let messages = [
        note_message(1, "Ana", "Tighten the leading in this paragraph.", 0),
        note_message(2, "Bo", "How tight? 12 on 14?", 1),
        note_message(3, "Ana", "12 on 13.5.", 2),
    ];
    note_popup(ui, data, &messages, true, NoteDrafts::default())
}

#[story(NotePopup<'static>, covers = [], drive = Drive::Never)]
fn note_popup_reply_box(ui: &mut Ui, data: &mut StoryData) -> StoryOutput {
    let messages = [note_message(1, "Ana", "Tighten the leading in this paragraph.", 0)];
    note_popup(ui, data, &messages, true, NoteDrafts::default().with_reply(1, 1, "Done in the next proof."))
}

#[story(NotePopup<'static>, covers = [], drive = Drive::Never)]
fn note_popup_locked(ui: &mut Ui, data: &mut StoryData) -> StoryOutput {
    let messages = [note_message(1, "Ana", "Signed off; no more changes.", 0), note_message(2, "Bo", "Agreed.", 1)];
    note_popup(ui, data, &messages, false, NoteDrafts::default())
}

#[story(NotePopup<'static>, covers = [], drive = Drive::Never)]
fn note_popup_long_thread(ui: &mut Ui, data: &mut StoryData) -> StoryOutput {
    let text = "The running head on the left pages still shows the old chapter title, and the folio drops below the \
                trim on pages 40 to 52. Both need fixing before the files go to the printer.";
    let mut messages = vec![note_message(1, "Ana", text, 0)];
    // Deeper than the indent goes, so the last replies stop nesting.
    for depth in 1..=10 {
        let author = if depth % 2 == 0 { "Ana" } else { "Bo" };
        messages.push(note_message(depth as u64 + 1, author, "Checked; see the next reply.", depth));
    }
    note_popup(ui, data, &messages, true, NoteDrafts::default())
}
