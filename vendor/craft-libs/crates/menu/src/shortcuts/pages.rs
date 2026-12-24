//! What the Keyboard Shortcuts dialog adds for Photoshop's "Keyboard Shortcuts and Menus": the
//! Shortcuts For areas, the app's own tabs beside the shortcuts, and the dialog's state as
//! automation reads it.
//!
//! Undo, Accept and Go to Conflict, the Set row and Summarize… are the dialog's already; the Set
//! row's `.kys` export is an [`super::Options::export_formats`] entry the app writes with
//! [`craft_keymap::import::kys::write`].

use serde::Serialize;

use craft_keymap::{CommandRef, Keymap};

use super::DialogState;
use super::state::Target;
use super::view::area_key;

/// The dialog's view of [`DialogTab`]s, whose lifetime parameter is invariant behind `&mut`.
pub(crate) trait TabSet {
    fn len(&self) -> usize;
    /// The tab's automation id and label.
    fn describe(&self, index: usize) -> Option<(&'static str, &str)>;
    /// Draws the tab's body; true when it changed something.
    fn draw(&mut self, index: usize, ui: &mut egui::Ui) -> bool;
}

/// `tabs` with the trait object's lifetime cut to the borrow: `Env` is invariant in its lifetime.
pub(crate) fn shorten<'s, 'a: 's>(tabs: &'s mut (dyn TabSet + 'a)) -> &'s mut (dyn TabSet + 's) {
    tabs
}

/// The dialog's state as automation and tests read it: what a control channel reports for
/// `ui.shortcuts.state` without reading pixels.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct DialogSnapshot {
    /// The tab shown: `shortcuts` or an app tab's id.
    pub tab: String,
    /// The Show entry or Shortcuts For area.
    pub area: String,
    /// The search text.
    pub query: String,
    /// The command selected in the table, if any.
    pub selected: Option<CommandRef>,
    /// Commands whose bindings differ from the defaults, with their binding texts.
    pub overrides: Vec<(CommandRef, Vec<String>)>,
    /// The conflict bar's chord and the commands holding it, while it shows.
    pub conflict: Option<(String, Vec<CommandRef>)>,
    /// Whether a chord is being recorded, and the command it is for.
    pub recording: Option<CommandRef>,
    /// The active set's name, with sets.
    pub set: Option<String>,
    /// Whether there is an edit to undo.
    pub can_undo: bool,
    /// The chord in the New Shortcut field, as canonical text, while there is one.
    pub pressed: Option<String>,
    /// The commands that hold the pressed chord now.
    pub holders: Vec<CommandRef>,
    /// The selected command's keys as canonical text, as `remove` names them.
    pub keys: Vec<String>,
}

impl DialogState {
    /// The state as [`DialogSnapshot`]; `None` before the dialog's first frame.
    pub fn snapshot(&self, keymap: &Keymap) -> Option<DialogSnapshot> {
        if !self.begun() {
            return None;
        }
        let command =
            |key: &str| keymap.catalog().iter().find(|b| b.command.key() == key).map(|b| b.command.clone()).or_else(|| CommandRef::parse_key(key));
        Some(DialogSnapshot {
            tab: self.tab.unwrap_or("shortcuts").to_string(),
            area: area_key(&self.area),
            query: self.query.clone(),
            selected: self.selected.clone(),
            overrides: keymap.overrides().iter().filter_map(|(key, texts)| Some((command(key)?, texts.to_vec()))).collect(),
            conflict: self.conflict.as_ref().map(|c| (c.binding.to_string(), c.holders.iter().map(|h| h.command.clone()).collect())),
            recording: self.recording.as_ref().and_then(|r| match &r.target {
                Target::Cell { command, .. } | Target::Field { command } => Some(command.clone()),
                Target::Search => None,
            }),
            set: self.set.clone(),
            can_undo: self.can_undo(),
            pressed: self.field.as_ref().map(|f| f.binding.to_string()),
            holders: self.field.as_ref().map(|f| f.holders.iter().map(|h| h.command.clone()).collect()).unwrap_or_default(),
            keys: self.selected.as_ref().map(|c| keymap.bindings(c).iter().map(ToString::to_string).collect()).unwrap_or_default(),
        })
    }
}
