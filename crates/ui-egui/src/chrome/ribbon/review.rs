//! The Review tab: comments and marks on the text, comparing, redacting, protecting, and checking the document.

use halopdf_ui::contract::Outbox;

use super::items::{Item, choice, large, named, small};
use super::{Groups, RibbonAction, RibbonState, airy_group};

/// The marks on text of the Markup button.
const MARKS: [&str; 6] = ["comment.highlight", "comment.underline", "comment.strikeout", "comment.squiggly", "comment.caret", "comment.replace"];

pub(super) fn review_tab(row: &mut Groups<'_, '_>, state: &RibbonState, actions: &mut Outbox<'_, RibbonAction>) {
    airy_group(row, "review.comments", tl!("Comments"), "fluent-comment-add-24", |ui| {
        let more = ["comment.freetext", "comment.callout", "comment.attach"].map(choice).into();
        large(
            ui,
            &[
                Item::split("comment.note", more, tl!("New comment"), ("fluent-comment-add", "fluent-comment-add-24")).full(tl!("Add a sticky note")),
                Item::menu(MARKS.map(choice).into(), tl!("Markup"), ("fluent-highlight", "fluent-highlight-24")).full(tl!("Mark up text")),
            ],
        );
        small(
            ui,
            &[
                Item::run("comment.previous", tl!("Previous comment"), ("fluent-comment-arrow-left", "fluent-comment-arrow-left")),
                Item::run("comment.next", tl!("Next comment"), ("fluent-comment-arrow-right", "fluent-comment-arrow-right")),
            ],
        );
        large(
            ui,
            &[Item::run("comment.list", tl!("Comments"), ("fluent-comment-multiple", "fluent-comment-multiple-24")).full(tl!("Comments panel"))],
        );
        let pin = Item::act(RibbonAction::ToggleCommentPin, tl!("Pin"), ("fluent-pin", "fluent-pin")).on(state.comment_pinned);
        let files = vec![choice("comment.import"), named("comment.export", tl!("Export")), choice("comment.summarize"), choice("comment.flatten")];
        let pressed = small(
            ui,
            &[
                pin.full(tl!("Keep tool selected")).about(tl!("The tool in hand stays in hand after each comment.")),
                Item::menu(files, tl!("More"), ("fluent-document-arrow-up", "fluent-document-arrow-up"))
                    .full(tl!("More for comments"))
                    .about(tl!("Imports, exports, summarizes or flattens the comments.")),
            ],
        );
        pressed.into_iter().for_each(|action| actions.send(action));
    });

    airy_group(row, "review.compare", tl!("Compare"), "fluent-document-split-hint-24", |ui| {
        let compare = ("fluent-document-split-hint", "fluent-document-split-hint-24");
        large(ui, &[Item::run("doc.compare", tl!("Compare"), compare).full(tl!("Compare files…"))]);
    });

    airy_group(row, "review.redact", tl!("Redact"), "own-redact", |ui| {
        large(
            ui,
            &[
                Item::tool("redact.mark", state.redact, tl!("Redact"), ("own-redact", "own-redact")).full(tl!("Redact text and images")),
                Item::run("redact.apply", tl!("Apply"), ("fluent-checkmark-circle", "fluent-checkmark-circle-24")).full(tl!("Apply redactions…")),
            ],
        );
        let more = ["redact.pages", "redact.properties"].map(choice).into();
        small(
            ui,
            &[
                Item::run("redact.search", tl!("Find text"), ("fluent-document-search", "fluent-document-search")).full(tl!("Find text and redact…")),
                Item::run("redact.clear", tl!("Clear all"), ("fluent-eraser", "fluent-eraser")).full(tl!("Clear redaction marks")),
                Item::run("redact.sanitize", tl!("Sanitize"), ("fluent-broom", "fluent-broom")).full(tl!("Sanitize document…")),
                Item::menu(more, tl!("Options"), ("fluent-options", "fluent-options"))
                    .full(tl!("Redaction options"))
                    .about(tl!("Marks whole pages, or sets how the redacted areas look.")),
            ],
        );
    });

    airy_group(row, "review.protect", tl!("Security"), "fluent-lock-closed-24", |ui| {
        large(
            ui,
            &[
                Item::run("protect.password", tl!("Password"), ("fluent-lock-closed", "fluent-lock-closed-24")).full(tl!("Protect using password…")),
                Item::run("protect.properties", tl!("Security"), ("fluent-shield-lock", "fluent-shield-lock-24")).full(tl!("Security properties…")),
            ],
        );
    });

    airy_group(row, "review.check", tl!("Check document"), "fluent-accessibility-checkmark-24", |ui| {
        let check = ("fluent-accessibility-checkmark", "fluent-accessibility-checkmark-24");
        large(
            ui,
            &[
                Item::run("a11y.check", tl!("Accessibility"), check).full(tl!("Check for accessibility…")),
                Item::run("file.word_count", tl!("Word count"), ("fluent-text-word-count", "fluent-text-word-count-24")),
            ],
        );
    });
}
