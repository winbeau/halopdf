//! Window composition: Microsoft Office Fluent title bar with Quick Access Toolbar, Ribbon,
//! dock body, and bottom Status Bar.

use craft::behavior::IconId;
use craft::keymap::CommandRef;
use craft::menu::ThemeChoice;
use craft::theme::ModeChoice;
use craft::ui::buttons::{CommandSearch, IconButton};
use craft::ui::contract::{Bind, Outcome as _, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::Divider;
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::popover::DropVeil;
use craft::ui::runtime::env::WindowKey;
use craft::ui::shell::{AppShell, Slot, SlotSize, TitleBar};

use crate::panes::Place;
use crate::{HaloPdfApp, side_panels};

pub(crate) mod doc_tabs;
pub(crate) mod ribbon;
mod status_bar;
#[allow(dead_code)]
pub(crate) mod view_rail;

pub use ribbon::RibbonTabId;

pub(crate) const HOME_ICON: &str = "home";

/// Compose the window: Office title bar + QAT, Fluent Ribbon top slot, dock body, and bottom Status Bar.
///
/// The shell carries out every screen-mode change; the mode it ends the pass with goes back to the
/// app, which does the presentation work in one place.
pub(crate) fn shell(app: &mut HaloPdfApp, ui: &mut egui::Ui) {
    // Production's dialogs end with their buttons: no close x in the title row.
    craft::ui::dialog::set_close_button(ui.ctx(), false);
    let hidden = app.hidden_interface();
    let ribbon_visible = !hidden.mode_bar(app.native_menu.is_some()) && (app.active.is_some() || app.combine_showing() || app.native_menu.is_none());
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
                app.open_dropped(&ctx, files);
            }
        }
    }
}

/// Microsoft Office-style Title Bar: Quick Access Toolbar (Home, Open, Save, Undo, Redo, Print),
/// document tabs, Fluent Command Search, Display Theme toggle, Preferences, and Shortcuts.
fn title_bar(app: &mut HaloPdfApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let (theme_icon, theme_label) = match app.theme_preference {
        ModeChoice::System => ("monitor", tl!("Use system setting")),
        ModeChoice::Light => ("sun", tl!("Light gray")),
        ModeChoice::Dark => ("moon", tl!("Dark gray")),
    };
    let theme_label = format!("{}: {theme_label}", tl!("Theme"));
    let compact_search = ui.available_width() < 920.0;
    let out = TitleBar::new()
        .trailing(|ui, _| {
            if compact_search {
                IconButton::command(IconId::new("search"), "view.palette").label(tl!("Search")).show(ui);
            } else {
                CommandSearch::new("view.palette", tl!("Search")).show(ui);
            }
            let theme_button = IconButton::command(IconId::new(theme_icon), ThemeChoice::NextMode.command()).label(theme_label.clone()).show(ui);
            let opener = theme_button.response().clone();
            Menu::context(tl!("Appearance"), &opener).show(ui, |ui, _| {
                let appearance = CommandRef::with_params("app.preferences", serde_json::json!({ "tab": "appearance" }));
                MenuItem::command(appearance).label(tl!("Appearance settings…")).show(ui);
            });
            IconButton::command(IconId::new("settings"), "app.preferences").show(ui);
            IconButton::command(IconId::new("circle-help"), "help.shortcuts").show(ui);
        })
        .show(ui, |ui, _| {
            // Contextual Quick Access Toolbar: keep Home serene, reveal document actions once open.
            let home = app.active.is_none() && !app.combine_showing();
            let has_doc = app.active.is_some();
            if IconButton::new(IconId::new(HOME_ICON)).label(tl!("Home")).selected(home).show(ui).clicked() {
                app.active = None;
                app.combine_tab.focused = false;
            }
            IconButton::command(IconId::new("folder_open"), "file.open").label(tl!("Open")).show(ui);
            if has_doc {
                IconButton::command(IconId::new("save"), "file.save").label(tl!("Save")).show(ui);
                IconButton::command(IconId::new("undo"), "edit.undo").label(tl!("Undo")).show(ui);
                IconButton::command(IconId::new("redo"), "edit.redo").label(tl!("Redo")).show(ui);
                IconButton::command(IconId::new("printer"), "print.dialog").label(tl!("Print…")).show(ui);
            }
            if has_doc || app.combine_showing() {
                Divider::vertical().show(ui);
                doc_tabs::strip(app, ui, Place::Main);
            }
        })
        .output;
    if out.close_requested {
        app.request_quit(&ctx);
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
