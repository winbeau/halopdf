//! The grey cards a dialog groups its rows on: for dialogs written out row by row the look the parameter dialogs have
//! (`ParamLayout::Document`), with the captions of all cards in one column and their controls lined up after it.

use craft::ui::contract::{Bind, Gap, Props as _, Show as _, ShowContainer as _};
use craft::ui::dialog::dialog_card;
use craft::ui::display::{Shade, Text};
use craft::ui::form::{Field, FieldGroup};
use craft::ui::runtime::env::Label;
use craft::ui::sections::Section;
use craft::ui::style::TypeRole;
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

/// A small muted line in the column of the controls, about the control above it.
pub(crate) fn note(ui: &mut Ui, text: impl Into<Label>) {
    let text = text.into();
    Field::new(Label::Empty).id_salt(text.as_str().to_owned()).show(ui, |ui, _| {
        Text::new(text.clone()).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
    });
}
