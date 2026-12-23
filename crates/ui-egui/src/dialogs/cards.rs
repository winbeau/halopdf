//! The grey cards a dialog groups its rows on: for dialogs written out row by row the look the parameter dialogs have
//! (`ParamLayout::Document`), with the captions of all cards in one column and their controls lined up after it.

use craft::ui::contract::{Bind, Gap, ShowContainer as _};
use craft::ui::dialog::dialog_card;
use craft::ui::form::FieldGroup;
use craft::ui::sections::Section;
use egui::Ui;

/// The body of a dialog named `name`: `add` shows its cards one under another.
pub(crate) fn cards(ui: &mut Ui, name: &str, mut add: impl FnMut(&mut Ui)) {
    FieldGroup::new(name.to_owned()).gap(Gap::Stack).show(ui, |ui, _| add(ui));
}

/// A card of rows, named `name` for assistive technology.
pub(crate) fn card(ui: &mut Ui, name: &str, mut rows: impl FnMut(&mut Ui)) {
    dialog_card(ui, |ui, _| FieldGroup::new(name.to_owned()).joined().show(ui, |ui, _| rows(ui)));
}

/// A card under a heading that folds it.
pub(crate) fn folding(ui: &mut Ui, title: &str, open: &mut bool, mut rows: impl FnMut(&mut Ui)) {
    dialog_card(ui, |ui, _| {
        Section::new(title.to_owned()).quiet_header().header_gap(Gap::Stack).open(Bind::bound(&mut *open)).show(ui, |ui, _| {
            FieldGroup::new(title.to_owned()).joined().show(ui, |ui, _| rows(ui));
        });
    });
}

/// `label` as a field's caption: without the colon it is written with, since the field puts its own after every caption.
pub(crate) fn caption(label: &str) -> String {
    label.trim_end_matches([':', '：']).to_owned()
}
