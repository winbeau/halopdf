//! The Document JavaScripts dialog, held in `HaloPdfApp::js_dialog`: it shows and edits the scripts a file
//! holds. HaloPDF runs none of them.

use craft::behavior::{DisplayOrder, ItemSource, Selection};
use craft::ui::contract::{Bind, CollectionEvent, Pad, RowAlign, SelectMode, Show as _, ShowCollection as _, ShowContainer as _};
use craft::ui::dialog::{Dialog, dialog_card};
use craft::ui::display::{Shade, Text};
use craft::ui::form::Field;
use craft::ui::layout_components::{Row, Stack};
use craft::ui::list::{List, ListRow};
use craft::ui::sections::{DialogRole, FooterButton};
use craft::ui::style::{SurfaceKind, TypeRole};
use craft::ui::text::TextField;
use halopdf_engine::Edit;

use crate::HaloPdfApp;
use crate::dialogs::cards::{caption, card, cards};

/// Document JavaScripts: the script being edited.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DocJsDraft {
    pub name: String,
    pub script: String,
}

/// Opens Document JavaScripts with an empty draft.
pub(crate) fn open_document_scripts(app: &mut HaloPdfApp) {
    app.js_dialog = Some(DocJsDraft::default());
}

/// Shows Document JavaScripts while it is open, and carries out the button it was closed or answered with.
pub(crate) fn show(app: &mut HaloPdfApp, ui: &mut egui::Ui) {
    // Taken out so the body may borrow the app; put back below unless the dialog closed.
    let Some(mut draft) = app.js_dialog.take() else { return };
    let mut open = true;
    document_scripts(app, ui, &mut open, &mut draft);
    if open {
        app.js_dialog = Some(draft);
    }
}

/// How long the dialog's text fields are, in characters.
const FIELD_CHARS: u16 = 44;

#[derive(Clone, Copy)]
enum Action {
    Save,
    Delete,
    Close,
}

/// The scripts as the list's item source, keyed by position.
struct ScriptRows(usize);

impl DisplayOrder<usize> for ScriptRows {
    fn len(&self) -> usize {
        self.0
    }

    fn key(&self, at: usize) -> usize {
        at
    }
}

impl ItemSource<usize> for ScriptRows {}

fn document_scripts(app: &mut HaloPdfApp, ui: &mut egui::Ui, open: &mut bool, draft: &mut DocJsDraft) {
    let scripts = app.active_ids().and_then(|(_, id)| app.session.get(id)).map(|d| d.document_scripts()).unwrap_or_default();
    let known = scripts.iter().any(|(name, _)| *name == draft.name.trim());
    let save = FooterButton::new(tl!("Save"), DialogRole::Accept).stays_open(true);
    let save = if draft.name.trim().is_empty() { save.enabled(false).disabled_reason(tl!("Type the script's name.")) } else { save };
    let actions = [
        (Action::Save, save),
        (Action::Delete, FooterButton::new(tl!("Delete"), DialogRole::Other).stays_open(true).enabled(known)),
        (Action::Close, FooterButton::new(tl!("Close"), DialogRole::Cancel)),
    ];
    let buttons: Vec<FooterButton> = actions.iter().map(|(_, b)| b.clone()).collect();
    let shown = Dialog::new(tl!("Document JavaScripts")).opened(Bind::bound(&mut *open)).buttons(buttons).show(ui, |ui, _cx| {
        cards(ui, tl!("Document JavaScripts"), |ui| {
            // The scripts there are, on a well of their own, which says so while there are none.
            dialog_card(ui, |ui, _| {
                Stack::new().fill_width().surface(SurfaceKind::Well).pad(Pad::Tight).show(ui, |ui, _| {
                    if scripts.is_empty() {
                        Row::new().fill_width().align(RowAlign::Center).show(ui, |ui, _| {
                            Text::new(tl!("This document has no document-level scripts.")).shade(Shade::Muted).show(ui);
                        });
                        return;
                    }
                    let before = scripts.iter().position(|(n, _)| *n == draft.name);
                    let mut selection = before.map_or_else(Selection::default, Selection::single);
                    let source = ScriptRows(scripts.len());
                    // A short list that scrolls its own rows, above the script.
                    let out = List::new(tl!("Document JavaScripts"))
                        .select(SelectMode::Single)
                        .selection(Bind::bound(&mut selection))
                        .max_rows(5)
                        .show_items(ui, &source, &mut |&at, icx| {
                            let name = scripts.get(at).map(|(n, _)| n.clone()).unwrap_or_default();
                            ListRow::new(name).striped(icx.at % 2 == 1)
                        });
                    // Only the pass's own pick copies; a drained event list is empty on a second pass.
                    if out.events.iter().any(|e| !matches!(e, CollectionEvent::Column(_)))
                        && selection.lead != before
                        && let Some((name, script)) = selection.lead.and_then(|at| scripts.get(at))
                    {
                        *draft = DocJsDraft { name: name.clone(), script: script.clone() };
                    }
                });
            });
            card(ui, tl!("Script"), |ui| {
                Field::new(caption(tl!("Script Name:"))).show(ui, |ui, _| {
                    TextField::new(tl!("Script Name:"), Bind::bound(&mut draft.name)).width_chars(FIELD_CHARS).show(ui);
                });
                Field::new(tl!("Script")).show(ui, |ui, _| {
                    TextField::new(tl!("Script"), Bind::bound(&mut draft.script)).width_chars(FIELD_CHARS).lines(8).mono().tab_inserts(true).show(ui);
                });
            });
        });
        Text::new(tl!("HaloPDF keeps these scripts in the file but doesn't run them.")).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
    });
    let name = draft.name.trim().to_string();
    let picked = shown.output.picked.and_then(|at| actions.get(at)).map(|(a, _)| *a);
    match picked {
        Some(Action::Save) if !name.is_empty() => {
            app.apply_edit(ui.ctx(), Edit::SetDocumentScript { name, script: Some(draft.script.clone()) });
        }
        Some(Action::Delete) if scripts.iter().any(|(n, _)| *n == name) => {
            app.apply_edit(ui.ctx(), Edit::SetDocumentScript { name, script: None });
            *draft = DocJsDraft::default();
        }
        _ => {}
    }
}
