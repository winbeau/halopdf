//! The Layout tab: the pages themselves, in order, upright, cut to size, and in and out of the document.

use craft::menu::RibbonRow;
use craft::ui::contract::Outbox;

use super::items::{Item, choice, large, small};
use super::{RibbonAction, airy_group};

pub(super) fn layout_tab(row: &mut RibbonRow<'_>, actions: &mut Outbox<'_, RibbonAction>) {
    airy_group(row, "layout.organize", tl!("Organize"), "fluent-grid-24", |ui| {
        large(ui, &[Item::run("page.organize", tl!("Organize"), ("fluent-grid", "fluent-grid-24")).full(tl!("Organize pages"))]);
    });

    airy_group(row, "layout.page", tl!("Page setup"), "fluent-crop-24", |ui| {
        let turns = ["page.rotate_ccw", "page.rotate_dialog"].map(choice).into();
        let clockwise = ("fluent-arrow-rotate-clockwise", "fluent-arrow-rotate-clockwise-24");
        large(
            ui,
            &[
                Item::split("page.rotate", turns, tl!("Rotate"), clockwise).full(tl!("Rotate pages clockwise")),
                Item::run("page.crop", tl!("Crop"), ("fluent-crop", "fluent-crop-24")).full(tl!("Crop pages")),
            ],
        );
        small(
            ui,
            &[
                Item::run("page.boxes", tl!("Size and margins"), ("fluent-document-margins", "fluent-document-margins")).full(tl!("Set page boxes…")),
                Item::run("page.properties", tl!("Page properties"), ("fluent-document-landscape", "fluent-document-landscape")),
            ],
        );
    });

    airy_group(row, "layout.pages", tl!("Pages"), "fluent-document-arrow-up-24", |ui| {
        large(
            ui,
            &[
                Item::run("page.extract", tl!("Extract"), ("fluent-document-arrow-up", "fluent-document-arrow-up-24")).full(tl!("Extract pages…")),
                Item::run("page.replace", tl!("Replace"), ("fluent-document-sync", "fluent-document-sync-24")).full(tl!("Replace pages…")),
                Item::run("page.delete", tl!("Delete"), ("fluent-delete", "fluent-delete-24")).full(tl!("Delete pages")),
            ],
        );
        small(
            ui,
            &[
                Item::run("page.duplicate", tl!("Duplicate"), ("fluent-document-copy", "fluent-document-copy")).full(tl!("Duplicate pages")),
                Item::run("page.reverse", tl!("Reverse"), ("fluent-arrow-sort", "fluent-arrow-sort")).full(tl!("Reverse pages")),
            ],
        );
    });

    airy_group(row, "layout.files", tl!("Files"), "fluent-merge-24", |ui| {
        let pressed = large(
            ui,
            &[
                Item::act(RibbonAction::OpenMergeDialog, tl!("Merge"), ("fluent-merge", "fluent-merge-24"))
                    .full(tl!("Merge files"))
                    .about(tl!("Puts several files together as one PDF.")),
                Item::run("page.split", tl!("Split"), ("fluent-split-vertical", "fluent-split-vertical-24")).full(tl!("Split document…")),
            ],
        );
        pressed.into_iter().for_each(|action| actions.send(action));
    });
}
