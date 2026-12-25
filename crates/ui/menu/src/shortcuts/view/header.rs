//! The header: Show (a select, or tabs with `Options::area_tabs`), Filter, Search with Search by key, and the
//! keyboard pane's toggle.

use egui::Ui;
use halopdf_ui::buttons::{IconButton, ToggleButton};
use halopdf_ui::contract::{Bind, BodyCx, Entry, Props as _, Show as _, ShowContainer as _, Sizing, clicked};
use halopdf_ui::form::Field;
use halopdf_ui::layout_components::Row;
use halopdf_ui::pickers::Select;
use halopdf_ui::primitives::IconSpec;
use halopdf_ui::text::TextField;

use crate::shortcuts::recorder::ChordRecorder;
use crate::shortcuts::rows::{AreaId, Filter};
use crate::shortcuts::state::{DialogState, Env, Target};
use crate::shortcuts::view::{recording_text, tab_strip};

/// The header for one pass.
pub(super) fn show(ui: &mut Ui, _cx: &mut BodyCx<'_>, now: f64, env: &mut Env<'_>, state: &mut DialogState) {
    if env.options.area_tabs {
        area_tabs(ui, state);
    }
    if !env.options.editable {
        // A list that is only looked at: what is looked for comes first, on one line with what the list shows.
        Row::new().show(ui, |ui, _| {
            search(ui, now, env, state);
            keyboard_toggle(ui, env, state);
            if !env.options.area_tabs {
                area_select(ui, env, state);
            }
            filter_select(ui, env, state);
        });
        return;
    }
    Row::new().show(ui, |ui, _| {
        if !env.options.area_tabs {
            area_select(ui, env, state);
        }
        filter_select(ui, env, state);
    });
    Row::new().show(ui, |ui, _| {
        search(ui, now, env, state);
        keyboard_toggle(ui, env, state);
    });
}

/// Show as tabs.
fn area_tabs(ui: &mut Ui, state: &mut DialogState) {
    let titles: Vec<String> = state.areas.iter().map(|area| area.label.clone()).collect();
    let shown = state.areas.iter().position(|area| area.id == state.area).unwrap_or(0);
    if let Some(i) = tab_strip(ui, "shortcuts.area", &titles, shown)
        && let Some(area) = state.areas.get(i)
    {
        let id = area.id.clone();
        state.set_area(id);
    }
}

/// A select as wide as its choices in a read-only dialog, where the search stands on the same line.
fn compact<'a, T: halopdf_behavior::Value>(env: &Env<'_>, select: Select<'a, T>) -> Select<'a, T> {
    if env.options.editable { select } else { select.sizing(Sizing::Content) }
}

fn area_select(ui: &mut Ui, env: &Env<'_>, state: &mut DialogState) {
    let label = env.text.words().show.clone();
    let entries: Vec<Entry<AreaId>> = state.areas.iter().map(|area| Entry::new(area.id.clone(), area.label.clone())).collect();
    let mut area = state.area.clone();
    Field::new(label.clone()).id_salt("shortcuts.area").sizing(Sizing::Content).show(ui, |ui, _| {
        compact(env, Select::new(label.clone(), Bind::bound(&mut area), &entries)).id_salt("area").show(ui);
    });
    if area != state.area {
        state.set_area(area);
    }
}

fn filter_select(ui: &mut Ui, env: &Env<'_>, state: &mut DialogState) {
    let label = env.text.words().filter.clone();
    let entries: Vec<Entry<Filter>> = Filter::ALL.iter().map(|filter| Entry::new(*filter, filter.label(env.text))).collect();
    let mut filter = state.filter;
    Field::new(label.clone()).id_salt("shortcuts.filter").sizing(Sizing::Content).show(ui, |ui, _| {
        compact(env, Select::new(label.clone(), Bind::bound(&mut filter), &entries)).id_salt("filter").show(ui);
    });
    if filter != state.filter {
        state.set_filter(filter);
    }
}

/// Search, and Search by key: while it is on, the chord pressed becomes the query.
fn search(ui: &mut Ui, now: f64, env: &mut Env<'_>, state: &mut DialogState) {
    let words = env.text.words();
    let label = words.search.clone();
    let mut query = state.query.clone();
    Field::new(label.clone()).id_salt("shortcuts.search").sizing(Sizing::Content).show(ui, |ui, _| {
        TextField::search(label.clone(), Bind::bound(&mut query)).id_salt("search").show(ui);
    });
    if query != state.query {
        state.set_query(query);
    }
    let searching = matches!(state.recording.as_ref().map(|recording| &recording.target), Some(Target::Search));
    let name = words.search_by_key.clone();
    let toggle = IconButton::new(IconSpec::svg(halopdf_behavior::IconId::new("keyboard")))
        .id_salt("searchKey")
        .label(name.clone())
        .tooltip(name.clone())
        .selected(searching)
        .show(ui);
    if clicked(&toggle) {
        if searching {
            state.stop_recording();
        } else {
            state.record(env, Target::Search);
        }
    }
    if matches!(state.recording.as_ref().map(|recording| &recording.target), Some(Target::Search)) {
        let shown = recording_text(env, state);
        let out = ChordRecorder::new(name, true, shown).id_salt("searchRecorder").show(ui);
        if let Some(recording) = state.recording.as_mut() {
            recording.started = true;
        }
        if !out.chords.is_empty() {
            state.feed(env, &out.chords, now);
        } else if out.response.lost_focus() {
            state.stop_recording();
        }
    }
}

/// The toggle that shows and hides the keyboard pane.
fn keyboard_toggle(ui: &mut Ui, env: &Env<'_>, state: &mut DialogState) {
    if !env.options.keyboard {
        return;
    }
    let mut shown = !state.keyboard.hidden;
    ToggleButton::new(env.text.words().keyboard.clone(), Bind::bound(&mut shown)).id_salt("keyboard").show(ui);
    state.keyboard.hidden = !shown;
}
