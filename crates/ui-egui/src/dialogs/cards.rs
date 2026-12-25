//! The grey cards a dialog groups its rows on: for dialogs written out row by row the look the parameter dialogs have
//! (`ParamLayout::Document`), with the captions of all cards in one column and their controls lined up after it.

use std::hash::Hash;

use egui::Ui;
use halopdf_behavior::Value;
use halopdf_theme::variant::Tone;
use halopdf_ui::choice::{Checkbox, Radio, RadioGroup, Segmented};
use halopdf_ui::contract::{
    Bind, BodyCx, Entry, FieldLayout, Gap, Pad, Pages, Politeness, Props as _, RowAlign, Show as _, ShowContainer as _, SideLabel,
};
use halopdf_ui::dialog::dialog_card;
use halopdf_ui::display::{Shade, Text};
use halopdf_ui::form::{Field, FieldGroup};
use halopdf_ui::layout_components::{Row, Stack};
use halopdf_ui::notices::{Notice, NoticeLayout};
use halopdf_ui::runtime::env::Label;
use halopdf_ui::sections::Section;
use halopdf_ui::style::{SurfaceKind, TypeRole};

/// The body of a dialog named `name`: `add` shows its cards one under another.
pub(crate) fn cards(ui: &mut Ui, name: &str, mut add: impl FnMut(&mut Ui)) {
    FieldGroup::new(name.to_owned()).gap(Gap::Stack).show(ui, |ui, _| add(ui));
}

/// A card of rows, named `name` for assistive technology.
pub(crate) fn card(ui: &mut Ui, name: &str, mut rows: impl FnMut(&mut Ui)) {
    dialog_card(ui, |ui, _| FieldGroup::new(name.to_owned()).joined().show(ui, |ui, _| rows(ui)));
}

/// A card under the heading `title`.
pub(crate) fn headed(ui: &mut Ui, title: &str, mut rows: impl FnMut(&mut Ui)) {
    dialog_card(ui, |ui, _| {
        // The section is the group of that name; the rows' own group only lines them up.
        Section::fixed(title.to_owned()).quiet_header().header_gap(Gap::Stack).show(ui, |ui, _| {
            FieldGroup::new(Label::Empty).joined().show(ui, |ui, _| rows(ui));
        });
    });
}

/// A card under a heading that folds it.
pub(crate) fn folding(ui: &mut Ui, title: &str, open: &mut bool, mut rows: impl FnMut(&mut Ui)) {
    dialog_card(ui, |ui, _| {
        Section::new(title.to_owned()).quiet_header().header_gap(Gap::Stack).open(Bind::bound(&mut *open)).show(ui, |ui, _| {
            FieldGroup::new(title.to_owned()).joined().show(ui, |ui, _| rows(ui));
        });
    });
}

/// The well of a card that a list stands on, which says `empty` while there is nothing in it.
pub(crate) fn listed(ui: &mut Ui, empty: Option<&str>, mut list: impl FnMut(&mut Ui)) {
    Stack::new().fill_width().surface(SurfaceKind::Well).pad(Pad::Tight).show(ui, |ui, _| match empty {
        None => list(ui),
        Some(words) => {
            Stack::new().fill_width().pad(Pad::Control).show(ui, |ui, _| {
                Row::new().fill_width().align(RowAlign::Center).show(ui, |ui, _| {
                    Text::new(words.to_owned()).shade(Shade::Muted).show(ui);
                });
            });
        }
    });
}

/// A small muted line under what it is about.
pub(crate) fn note(ui: &mut Ui, text: impl Into<Label>) {
    Text::new(text).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
}

/// A small muted line in the column of the controls, about the control above it.
pub(crate) fn hint(ui: &mut Ui, text: impl Into<Label>) {
    let text = text.into();
    under(ui, "hint", |ui| note(ui, text.clone()));
}

/// What stands in the column of the controls without a caption: the buttons of the control above, or a line about it.
pub(crate) fn under(ui: &mut Ui, salt: impl Hash + std::fmt::Debug, mut add: impl FnMut(&mut Ui)) {
    Field::new(Label::Empty).id_salt(salt).show(ui, |ui, _| add(ui));
}

/// A check box named `name` among the controls of a captioned field, which itself names only a control that stands alone in
/// it. Whether the user changed it.
pub(crate) fn check_beside(ui: &mut Ui, cx: &mut BodyCx<'_>, name: &str, value: &mut bool) -> bool {
    let after = SideLabel::new().layout(FieldLayout::After);
    cx.labelled(ui, name, Label::from(name.to_owned()), after, Checkbox::new(Bind::bound(value))).events.committed().is_some()
}

/// What the app says to an OK it refused, or another fault, read out as it appears.
pub(crate) fn fault(ui: &mut Ui, text: impl Into<Label>) {
    Notice::new(Tone::Bad, text).layout(NoticeLayout::Inline).announce(Politeness::Polite).show(ui);
}

/// The tabs of a dialog: a centred row of segments that names them, and under it the shown one's rows on one card, which is
/// as large as the largest tab, so the dialog keeps its size. `rows` is also run for the tabs that do not show, to measure
/// them.
pub(crate) fn tabs<T: Value + Copy + Hash>(ui: &mut Ui, name: &str, shown: &mut T, tabs: &[(T, &str)], mut rows: impl FnMut(&mut Ui, T)) {
    let entries: Vec<Entry<T>> = tabs.iter().map(|(tab, name)| Entry::new(*tab, (*name).to_owned())).collect();
    let places: Vec<T> = tabs.iter().map(|(tab, _)| *tab).collect();
    Row::new().id_salt("tabs").fill_width().align(RowAlign::Center).show(ui, |ui, _| {
        Segmented::new(name.to_owned(), Bind::bound(&mut *shown), &entries).tabs().show(ui);
    });
    let current = *shown;
    dialog_card(ui, |ui, _| {
        Pages::new("tab", &places, &current).show(ui, |ui, tab| {
            Stack::new().fill_width().show(ui, |ui, _| {
                FieldGroup::new(name.to_owned()).joined().show(ui, |ui, _| rows(ui, *tab));
            });
        });
    });
}

/// A choice of a few short things: radio buttons side by side after the caption `name`.
pub(crate) fn radio_row<T: Value + Copy>(ui: &mut Ui, name: &str, value: &mut T, options: &[(T, &str)]) {
    Field::new(name.to_owned()).show(ui, |ui, _| {
        RadioGroup::new(name.to_owned(), Bind::bound(&mut *value)).show(ui, |ui, _| {
            Row::new().gap(Gap::CardColumn).show(ui, |ui, _| {
                for (option, label) in options {
                    Radio::new(*option).label((*label).to_owned()).show(ui);
                }
            });
        });
    });
}
