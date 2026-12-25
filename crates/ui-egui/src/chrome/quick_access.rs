//! The quick access buttons at the start of the title bar: Home, then the commands the user keeps there, then the menu
//! that chooses them. Undo has a list of the steps it can take back beside it.

use egui::{Response, Ui};
use halopdf_behavior::IconId;
use halopdf_engine::commands::{self, Needs};
use halopdf_ui::buttons::{ControlPlace, GroupLevel, IconButton, SplitButton, SplitMenu};
use halopdf_ui::contract::overlay::Trigger;
use halopdf_ui::contract::{BodyCx, PopupKind, Props as _, Show as _, ShowContainer as _};
use halopdf_ui::menu::{Menu, MenuItem};
use halopdf_ui::runtime::env::{Overrides, with_env};

use crate::HaloPdfApp;

/// A command that can stand in the title bar.
struct Choice {
    id: &'static str,
    label: &'static str,
    icon: &'static str,
    /// Shown until the user chooses.
    usual: bool,
}

const fn choice(id: &'static str, label: &'static str, icon: &'static str, usual: bool) -> Choice {
    Choice { id, label, icon, usual }
}

/// The commands offered, in the order they stand in. The labels are the short ones, as the buttons' names.
const CHOICES: &[Choice] = &[
    choice("file.open", "Open", "fluent-folder-open", false),
    choice("file.save", "Save", "fluent-save", true),
    choice("file.save_as", "Save as…", "fluent-save-edit", false),
    choice(UNDO, "Undo", "fluent-undo", true),
    choice("edit.redo", "Redo", "fluent-redo", true),
    choice("print.dialog", "Print…", "fluent-print", true),
    choice("edit.find", "Find", "fluent-search", false),
    choice("file.properties", "Properties", "fluent-info", false),
];

const UNDO: &str = "edit.undo";

/// Most steps the list beside Undo shows.
const STEPS: usize = 20;

/// The commands in the title bar until the user chooses others.
pub(crate) fn usual() -> Vec<String> {
    CHOICES.iter().filter(|choice| choice.usual).map(|choice| choice.id.to_owned()).collect()
}

/// `ids` as the setting keeps them: the ones offered, each once, in their order.
pub(crate) fn known(ids: &[String]) -> Vec<String> {
    CHOICES.iter().filter(|choice| ids.iter().any(|id| id == choice.id)).map(|choice| choice.id.to_owned()).collect()
}

/// Home, the chosen commands, and the button of the menu that chooses them ([`customize_menu`]), which is returned. With
/// no document in front only what needs none shows: Combine files has buttons of its own for its list.
pub(super) fn show(app: &mut HaloPdfApp, ui: &mut Ui) -> Response {
    // Icons alone, one size on every button; the labels stay their names.
    let look = |env: &mut Overrides| {
        env.values.set(ControlPlace::Ribbon);
        env.values.set(crate::theme::QUICK_ACCESS_LOOK);
        env.values.set(GroupLevel::Compact);
    };
    with_env(ui, look, |ui| buttons(app, ui))
}

fn buttons(app: &mut HaloPdfApp, ui: &mut Ui) -> Response {
    let home = app.active.is_none() && !app.combine_showing();
    if IconButton::new(IconId::new(super::HOME_ICON)).label(tl!("Home")).selected(home).show(ui).clicked() {
        app.active = None;
        app.combine_tab.focused = false;
    }
    for choice in CHOICES {
        if !app.quick_access.iter().any(|id| id == choice.id) {
            continue;
        }
        if app.active.is_none() && commands::command(choice.id).is_none_or(|command| command.needs != Needs::Nothing) {
            continue;
        }
        if choice.id == UNDO {
            undo_button(app, ui, choice);
        } else {
            IconButton::command(IconId::new(choice.icon), choice.id).label(tl!(choice.label)).id(ui.scope_id().with(choice.id)).show(ui);
        }
    }
    // An id of its own, not its place in the row: a button that comes or goes before it would close its menu.
    let id = ui.scope_id().with("customize");
    let button = IconButton::new(IconId::new("fluent-chevron-down")).label(tl!("Customize Quick Access Toolbar"));
    button.popup(PopupKind::Menu).id(id).show(ui).response
}

/// Undo, with the list of the steps it can take back: picking one takes back every step down to it.
fn undo_button(app: &mut HaloPdfApp, ui: &mut Ui, choice: &Choice) {
    let steps = commands::undo_steps(&app.session, app.active_ids().map(|(_, id)| id));
    let depth = steps.len();
    let rows: Vec<String> = steps.into_iter().take(STEPS).map(crate::i18n::edit_label).collect();
    let mut picked = None;
    let menu = |ui: &mut Ui, _: &mut BodyCx<'_>| {
        if rows.is_empty() {
            MenuItem::new(tl!("Nothing to undo")).enabled(false).show(ui);
        }
        for (at, row) in rows.iter().enumerate() {
            if MenuItem::new(row.clone()).show(ui).ran {
                picked = Some(at);
            }
        }
    };
    SplitButton::<u8>::command(choice.id, SplitMenu::Body(Box::new(menu)))
        .label(tl!(choice.label))
        .arrow_label(tl!("Steps to undo"))
        .icon(IconId::new(choice.icon))
        .id(ui.scope_id().with(choice.id))
        .show(ui);
    if let Some(at) = picked {
        let ctx = ui.ctx().clone();
        app.undo_down_to(&ctx, depth.saturating_sub(at + 1));
    }
}

/// The menu of `button` that chooses the commands: one check row each, which leaves the menu open.
pub(super) fn customize_menu(app: &mut HaloPdfApp, ui: &mut Ui, button: &Response) {
    let mut switched = None;
    Menu::new(tl!("Customize Quick Access Toolbar")).opened_by(button, Trigger::Click).show(ui, |ui, _| {
        for choice in CHOICES {
            let on = app.quick_access.iter().any(|id| id == choice.id);
            if MenuItem::new(tl!(choice.label)).check(on).keep_open(true).show(ui).ran {
                switched = Some((choice.id, on));
            }
        }
    });
    if let Some((id, on)) = switched {
        app.quick_access.retain(|kept| kept != id);
        if !on {
            app.quick_access.push(id.to_owned());
        }
        app.quick_access = known(&app.quick_access);
    }
}
