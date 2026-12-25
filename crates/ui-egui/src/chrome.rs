//! Window composition, as Word for Mac's: the title bar with its quick access buttons, the ribbon, a row of document
//! tabs when there is more than one to go to, the dock and the status bar.

use halopdf_behavior::IconId;
use halopdf_ui::buttons::{CommandSearch, IconButton};
use halopdf_ui::contract::{Bind, BodyCx, Props as _, Show as _, ShowContainer as _};
use halopdf_ui::popover::DropVeil;
use halopdf_ui::runtime::env::WindowKey;
use halopdf_ui::shell::{AppShell, Slot, SlotSize, TitleBar};

use crate::{HaloPdfApp, side_panels};

pub(crate) mod doc_tabs;
pub(crate) mod quick_access;
pub(crate) mod ribbon;
mod status_bar;
mod title;
#[allow(dead_code)]
pub(crate) mod view_rail;

pub use ribbon::RibbonTabId;
pub(crate) use status_bar::StatusFacts;

pub(crate) const HOME_ICON: &str = "fluent-home";

/// Compose the window: the title bar, the ribbon and the document tabs under it, the dock and the status bar.
///
/// The shell carries out every screen-mode change; the mode it ends the pass with goes back to the
/// app, which does the presentation work in one place.
pub(crate) fn shell(app: &mut HaloPdfApp, ui: &mut egui::Ui) {
    // Production's dialogs end with their buttons: no close x in the title row.
    halopdf_ui::dialog::set_close_button(ui.ctx(), false);
    let hidden = app.hidden_interface();
    // On Home the ribbon's place holds the menus alone, where the window shows them.
    let ribbon_visible =
        !hidden.mode_bar(app.native_menu.is_some()) && (app.active.is_some() || app.combine_showing() || ribbon::menus_in_window(app, ui.ctx()));
    let tabs_visible = doc_tabs::row_shown(app);
    let status_visible = !hidden.window_ui && !app.screen_mode.body_only() && app.active.is_some();
    let out = AppShell::new(WindowKey::main())
        .toast_alignment(egui::Align2::CENTER_BOTTOM)
        .screen_mode(Bind::given(app.screen_mode))
        // A presentation shows the page and nothing else, so no reveal brings the bars back.
        .allow_reveal(false)
        // macOS with a right-to-left system language puts the traffic lights at the right: the title bar mirrors
        // with them, Home beside the lights and the tabs reading from the right (production 4448ee940).
        .title_follows_lights(true)
        .title_bar(|ui, _, app: &mut HaloPdfApp| title_bar(app, ui))
        .top(Slot::new("ribbon").size(SlotSize::Content).visible(ribbon_visible), |ui, _, app: &mut HaloPdfApp| ribbon::show(app, ui))
        .top(Slot::new("document-tabs").size(SlotSize::Content).visible(tabs_visible), |ui, _, app: &mut HaloPdfApp| doc_tabs::row(app, ui))
        .status(status_visible, |ui, _, app: &mut HaloPdfApp| status_bar::show(app, ui))
        .body(|ui, _, app: &mut HaloPdfApp| window_body(app, ui))
        .show(ui, app);
    app.set_screen_mode(out.screen_mode);
}

/// The dock, under the veil that shows files held over the window. Files dropped on the window open as
/// documents; the Combine files tab takes its own through its veil.
fn window_body(app: &mut HaloPdfApp, ui: &mut egui::Ui) {
    let mut dropped = None;
    let organize = app.active_ids().is_some_and(|(index, id)| {
        app.session.get(id).is_some_and(|doc| doc.allows_assembly()) && app.views.get(index).is_some_and(|view| view.organize)
    });
    let veil = DropVeil::new(tl!("Open"));
    let veil = if organize { veil.positional() } else { veil };
    let _ = veil.show_with_files(ui, |ui, files| {
        if let Some(files) = files {
            dropped = Some(files.files.clone());
        }
        side_panels::dock(app, ui);
    });
    if let Some(files) = dropped
        && !app.combine_showing()
    {
        // While the page grid shows, it takes files dropped anywhere in the window: one let go off the grid goes
        // in after the last page, as there is no gap under the pointer to say where.
        let grid = app.active_ids().filter(|(_, id)| app.session.get(*id).is_some_and(|doc| doc.allows_assembly())).map(|(index, _)| index);
        match grid.and_then(|index| app.views.get_mut(index)).filter(|view| view.organize) {
            Some(view) => view.dropped_files = Some((usize::MAX, files)),
            None => {
                let ctx = ui.ctx().clone();
                // Pictures let go over a page go on it.
                if !app.drop_pictures(&ctx, &files) {
                    app.open_dropped(&ctx, files);
                }
            }
        }
    }
}

/// The title bar, as Word for Mac's: the quick access buttons, the name of what is in front in the middle, and the search
/// at the end. The window's own buttons stand before and after them where the system puts them.
fn title_bar(app: &mut HaloPdfApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let compact_search = ui.available_width() < 920.0;
    let search = move |ui: &mut egui::Ui, _: &mut BodyCx<'_>| {
        if compact_search {
            IconButton::command(IconId::new("fluent-search"), "view.palette").label(tl!("Search")).show(ui);
        } else {
            CommandSearch::new("view.palette", tl!("Search"))
                .glyph(IconId::new("fluent-search"))
                .tooltip(crate::commands::control_label("view.palette"))
                .show(ui);
        }
    };
    let front = title::of(app);
    let mut customize = None;
    let mut quick_access = |ui: &mut egui::Ui, _: &mut BodyCx<'_>| customize = Some(quick_access::show(app, ui));
    // Without a name of its own the bar would take the document's.
    let bar = TitleBar::new().label(tl!("Title Bar")).title_when_native();
    let out = match front {
        Some(front) => bar.show_titled(ui, front, &mut quick_access, search),
        None => bar.trailing(search).show(ui, &mut quick_access).output,
    };
    if out.close_requested {
        app.request_quit(&ctx);
    }
    if let Some(button) = customize {
        quick_access::customize_menu(app, ui, &button);
    }
    if let Some(button) = out.title {
        doc_tabs::title_menu(app, ui, &button);
    }
}

/// What the rail shows under the page box: the page count, or, when the current page's label is
/// not its physical number (front matter numbered i, ii, …), its position as "3/180" (#2834).
fn page_position(current: usize, count: usize, label: &str) -> String {
    let number = current.saturating_add(1).to_string();
    if label.is_empty() || label == number || current >= count { count.to_string() } else { format!("{number}/{count}") }
}

#[cfg(test)]
mod page_position_tests {
    use super::page_position;

    #[test]
    fn position_shows_only_when_the_label_is_not_the_page_number() {
        assert_eq!(page_position(0, 180, "i"), "1/180");
        assert_eq!(page_position(2, 180, "1"), "3/180");
        assert_eq!(page_position(2, 180, "3"), "180");
        assert_eq!(page_position(2, 180, ""), "180");
        assert_eq!(page_position(0, 0, "i"), "0");
        assert_eq!(page_position(usize::MAX, 3, "x"), "3");
    }
}

#[cfg(test)]
mod reach_tests;
