//! The Forms & Sign tab: making a form, filling one in, and signing.

use craft::menu::RibbonRow;
use craft::ui::contract::Outbox;

use super::items::{Item, act, choice, large, named, small};
use super::{RibbonAction, airy_group};

/// The button that stamps the seal used first, with the others and what can be done with them under its arrow.
pub(super) fn seal_button(seals: &[(usize, String)]) -> Item {
    let mut menu: Vec<_> = seals.iter().map(|(at, name)| act(RibbonAction::TakeSeal(*at), name.clone())).collect();
    menu.extend(["sign.seal.add", "sign.seal.pages", "sign.seal.edges", "sign.kept"].map(choice));
    Item::split("sign.seal", menu, tl!("Seal"), ("own-seal", "own-seal")).full(tl!("Stamp with a seal"))
}

pub(super) fn forms_tab(row: &mut RibbonRow<'_>, seals: &[(usize, String)], actions: &mut Outbox<'_, RibbonAction>) {
    airy_group(row, "forms.fields", tl!("Forms"), "fluent-form-24", |ui| {
        large(
            ui,
            &[
                Item::run("form.prepare", tl!("Prepare form"), ("fluent-form", "fluent-form-24")).full(tl!("Prepare a form")),
                Item::run("form.detect", tl!("Auto-detect"), ("fluent-scan-dash", "fluent-scan-dash-24")).full(tl!("Detect form fields")),
            ],
        );
        let more = [
            ("form.add.list", tl!("List box")),
            ("form.add.button", tl!("Button")),
            ("form.add.image", tl!("Image field")),
            ("form.add.date", tl!("Date field")),
            ("form.add.text_table", tl!("Text field table")),
        ];
        small(
            ui,
            &[
                Item::run("form.add.text", tl!("Text field"), ("fluent-text-field", "fluent-text-field")),
                Item::run("form.add.checkbox", tl!("Checkbox"), ("fluent-checkbox-checked", "fluent-checkbox-checked")),
                Item::run("form.add.radio", tl!("Radio button"), ("fluent-radio-button", "fluent-radio-button")),
                Item::run("form.add.combo", tl!("Drop-down list"), ("own-dropdown", "own-dropdown")),
                Item::run("form.add.signature", tl!("Signature field"), ("fluent-signature", "fluent-signature")),
                Item::menu(more.map(|(command, label)| named(command, label)).into(), tl!("More fields"), ("fluent-button", "fluent-button"))
                    .about(tl!("Adds a list, a button, a picture, a date or a table of fields.")),
            ],
        );
    });

    airy_group(row, "forms.fill", tl!("Fill & Sign"), "fluent-edit-24", |ui| {
        let initials = vec![
            named("sign.fill.initials", tl!("Initials")),
            choice("sign.fill.signature.change"),
            choice("sign.fill.initials.change"),
            choice("sign.kept"),
        ];
        let done = large(
            ui,
            &[
                Item::run("sign.fill.text", tl!("Add text"), ("fluent-textbox", "fluent-textbox-24")).full(tl!("Fill & Sign: add text")),
                Item::split("sign.fill.signature", initials, tl!("Signature"), ("fluent-signature", "fluent-signature-24"))
                    .full(tl!("Fill & Sign: sign")),
                seal_button(seals),
            ],
        );
        if let Some(action) = done {
            actions.send(action);
        }
        small(
            ui,
            &[
                Item::run("sign.fill.check", tl!("Checkmark"), ("fluent-checkmark", "fluent-checkmark")),
                Item::run("sign.fill.cross", tl!("Cross"), ("fluent-dismiss", "fluent-dismiss")),
                Item::run("sign.fill.dot", tl!("Dot"), ("fluent-circle-small", "fluent-circle-small")),
                Item::run("sign.fill.date", tl!("Date"), ("fluent-calendar-date", "fluent-calendar-date")),
            ],
        );
    });

    airy_group(row, "forms.certificates", tl!("Certificates"), "fluent-certificate-24", |ui| {
        let certify = vec![choice("sign.certify_invisible")];
        large(
            ui,
            &[
                Item::run("sign.digital", tl!("Digitally sign"), ("fluent-certificate", "fluent-certificate-24")),
                Item::split("sign.certify", certify, tl!("Certify"), ("fluent-ribbon-star", "fluent-ribbon-star-24"))
                    .full(tl!("Certify (visible signature)")),
                Item::run("sign.validate", tl!("Validate"), ("fluent-shield-checkmark", "fluent-shield-checkmark-24"))
                    .full(tl!("Validate all signatures")),
            ],
        );
        small(ui, &[Item::run("sign.panel", tl!("Signatures panel"), ("fluent-panel-right", "fluent-panel-right"))]);
    });
}
