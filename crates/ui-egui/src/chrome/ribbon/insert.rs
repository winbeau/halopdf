//! The Insert tab: pages, objects, references, comments, page marks and signatures.

use craft::menu::RibbonRow;
use craft::ui::contract::Outbox;

use super::items::{Item, choice, large, small};
use super::{RibbonAction, airy_group};

/// The tools of the Shapes button.
const SHAPES: [&str; 8] =
    ["comment.line", "comment.arrow", "comment.square", "comment.circle", "comment.polygon", "comment.polyline", "comment.cloud", "comment.ink"];

pub(super) fn insert_tab(row: &mut RibbonRow<'_>, seals: &[(usize, String)], actions: &mut Outbox<'_, RibbonAction>) {
    airy_group(row, "insert.pages", tl!("Pages"), "fluent-document-add-24", |ui| {
        large(
            ui,
            &[
                Item::run("page.insert_blank", tl!("Blank page"), ("fluent-document-add", "fluent-document-add-24")),
                Item::run("page.insert", tl!("From file"), ("fluent-document-arrow-right", "fluent-document-arrow-right-24"))
                    .full(tl!("Insert pages from a file")),
            ],
        );
    });

    airy_group(row, "insert.objects", tl!("Illustrations"), "fluent-image-24", |ui| {
        let shapes = SHAPES.map(choice).into_iter().collect();
        large(
            ui,
            &[
                Item::run("edit.image", tl!("Image"), ("fluent-image", "fluent-image-24")),
                Item::menu(shapes, tl!("Shapes"), ("fluent-shapes", "fluent-shapes-24")).about(tl!("Draws lines, arrows, boxes and other shapes.")),
                Item::run("edit.text", tl!("Text box"), ("fluent-textbox", "fluent-textbox-24")).full(tl!("Add text to the page")),
            ],
        );
    });

    airy_group(row, "insert.links", tl!("Links"), "fluent-link-24", |ui| {
        large(ui, &[Item::run("edit.link", tl!("Links"), ("fluent-link", "fluent-link-24"))]);
        small(
            ui,
            &[
                Item::run("bookmark.add", tl!("Bookmarks"), ("fluent-bookmark", "fluent-bookmark")),
                Item::run("edit.attach", tl!("Attachment"), ("fluent-attach", "fluent-attach")),
            ],
        );
    });

    airy_group(row, "insert.comments", tl!("Comments"), "fluent-comment-add-24", |ui| {
        let more = ["comment.freetext", "comment.callout", "comment.attach"].map(choice).into_iter().collect();
        large(ui, &[Item::split("comment.note", more, tl!("Comment"), ("fluent-comment-add", "fluent-comment-add-24"))]);
    });

    airy_group(row, "insert.marks", tl!("Header and footer"), "fluent-document-header-footer-24", |ui| {
        let headers = ("fluent-document-header-footer", "fluent-document-header-footer-24");
        large(ui, &[Item::run("edit.header_footer", tl!("Header and footer"), headers)]);
        small(
            ui,
            &[
                Item::run("page.number", tl!("Number pages"), ("fluent-document-page-number", "fluent-document-page-number")),
                Item::run("edit.bates", tl!("Bates numbering"), ("own-bates", "own-bates")),
            ],
        );
    });

    airy_group(row, "insert.backdrop", tl!("Appearance"), "own-watermark", |ui| {
        large(
            ui,
            &[
                Item::run("edit.watermark", tl!("Watermark"), ("own-watermark", "own-watermark")),
                Item::run("edit.background", tl!("Background"), ("fluent-color-background", "fluent-color-background-24")),
            ],
        );
    });

    airy_group(row, "insert.sign", tl!("Sign"), "fluent-signature-24", |ui| {
        let initials = vec![choice("sign.fill.initials")];
        let sign = Item::split("sign.fill.signature", initials, tl!("Signature"), ("fluent-signature", "fluent-signature-24"));
        if let Some(action) = large(ui, &[sign, super::forms::seal_button(seals)]) {
            actions.send(action);
        }
        small(
            ui,
            &[
                Item::run("comment.stamp", tl!("Stamp"), ("own-stamp", "own-stamp")),
                Item::run("sign.fill.date", tl!("Date"), ("fluent-calendar-date", "fluent-calendar-date")),
            ],
        );
    });
}
