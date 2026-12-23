//! The View tab: how the pages lie, how large they are, what stands around them, and the window.

use craft::menu::RibbonRow;

use super::items::{Item, large, named, small};
use super::{airy_group, panel_cmd};

pub(super) fn view_tab(row: &mut RibbonRow<'_>) {
    airy_group(row, "view.display", tl!("Display"), "fluent-document-one-page-24", |ui| {
        let two = ("fluent-document-one-page-multiple", "fluent-document-one-page-multiple-24");
        let scrolling = ("fluent-dual-screen-vertical-scroll", "fluent-dual-screen-vertical-scroll-24");
        large(
            ui,
            &[
                Item::toggle("view.layout.single", tl!("One page"), ("fluent-document-one-page", "fluent-document-one-page-24"))
                    .full(tl!("Single page")),
                Item::toggle("view.layout.two_up", tl!("Two pages"), two).full(tl!("Two-page view")),
                Item::toggle("view.continuous", tl!("Scrolling"), scrolling).full(tl!("Continuous scrolling")),
            ],
        );
    });

    airy_group(row, "view.zoom", tl!("Zoom"), "fluent-zoom-in-24", |ui| {
        large(
            ui,
            &[
                Item::run("view.fit_width_scrolling", tl!("Fit width"), ("fluent-auto-fit-width", "fluent-auto-fit-width-24"))
                    .full(tl!("Fit to width")),
                Item::run("view.fit_one_page", tl!("Fit page"), ("fluent-page-fit", "fluent-page-fit-24")).full(tl!("Fit one full page")),
            ],
        );
        small(
            ui,
            &[
                Item::run("view.zoom.in", tl!("Zoom in"), ("fluent-zoom-in", "fluent-zoom-in")),
                Item::run("view.zoom.out", tl!("Zoom out"), ("fluent-zoom-out", "fluent-zoom-out")),
                Item::run("view.zoom.actual_size", tl!("Actual size"), ("fluent-ratio-one-to-one", "fluent-ratio-one-to-one")),
            ],
        );
    });

    airy_group(row, "view.panes", tl!("Show"), "fluent-panel-left-24", |ui| {
        let panes = [("bookmarks", tl!("Bookmarks")), ("layers", tl!("Layers")), ("attachments", tl!("Attachments")), ("search", tl!("Search"))];
        let panes = panes.map(|(pane, name)| named(panel_cmd(pane), name)).into_iter().collect();
        let icons = ("fluent-panel-left", "fluent-panel-left-24");
        large(ui, &[Item::split(panel_cmd("pages"), panes, tl!("Navigation"), icons).full(tl!("Navigation pane"))]);
        small(ui, &[Item::toggle("view.rulers", tl!("Rulers"), ("fluent-ruler", "fluent-ruler"))]);
    });

    airy_group(row, "view.window", tl!("Window"), "fluent-book-open-24", |ui| {
        large(
            ui,
            &[
                Item::toggle("view.read_mode", tl!("Read mode"), ("fluent-book-open", "fluent-book-open-24")),
                Item::toggle("view.full_screen", tl!("Full screen"), ("fluent-full-screen-maximize", "fluent-full-screen-maximize-24")),
            ],
        );
        small(ui, &[Item::toggle("view.split", tl!("Split"), ("fluent-split-horizontal", "fluent-split-horizontal"))]);
    });
}
