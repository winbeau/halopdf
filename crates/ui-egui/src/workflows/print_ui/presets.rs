//! Presets of the Print dialog: the settings of a job kept under a name, across restarts. Copies, the printer and the
//! pages to print are each job's own and no preset keeps them.

use craft_ui::patterns::form_dialogs::DialogFields;

use super::body;
use super::draft::{CUSTOM_SCALE, Handling, PrintDraft};
use halopdf_engine::print;

/// At most this many presets are kept: a settings file is untrusted, and the list has to be read by a person.
pub const MAX_PRESETS: usize = 64;
/// The most characters of a preset's name.
pub const MAX_NAME_CHARS: usize = 64;

/// The fields of the dialog a preset keeps, by the keys of [`body::fields_from_draft`].
const KEYS: [&str; 24] = [
    "as_image",
    "auto_rotate",
    "binding",
    "booklet_subset",
    "border",
    "color_mode",
    "cols",
    "content",
    "creep",
    "custom_scale",
    "cut_marks",
    "dpi",
    "duplex_ui",
    "handling",
    "label_flip",
    "order",
    "orientation",
    "overlap",
    "per_sheet",
    "poster_scale",
    "reverse",
    "rows",
    "size",
    "subset",
];

/// The settings of a job under a name.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub name: String,
    pub collate: bool,
    /// The paper's name, standard or custom; a paper no longer listed leaves the draft's.
    pub paper: String,
    /// The values of [`KEYS`].
    fields: DialogFields,
}

/// The values of [`KEYS`] in `draft`.
fn kept_fields(draft: &PrintDraft) -> DialogFields {
    let all = body::fields_from_draft(draft);
    KEYS.iter().filter_map(|key| all.get(key).map(|value| (*key, value.clone()))).collect()
}

/// `name` as a preset can have it: trimmed, neither empty nor too long, without control characters.
fn checked_name(name: &str) -> Option<String> {
    let name = name.trim();
    let fits = !name.is_empty() && name.chars().count() <= MAX_NAME_CHARS && !name.chars().any(char::is_control);
    fits.then(|| name.to_owned())
}

impl Preset {
    /// The settings of `draft` under `name`; `None` for a name a preset can't have.
    fn of(draft: &PrintDraft, name: &str) -> Option<Preset> {
        Some(Preset { name: checked_name(name)?, collate: draft.collate, paper: draft.paper_name(), fields: kept_fields(draft) })
    }

    /// Puts the preset's settings in `draft`. A number outside its field's range goes to the nearest one inside.
    fn apply(&self, draft: &mut PrintDraft) {
        let edited: Vec<String> = KEYS.iter().filter(|key| self.fields.contains(key)).map(|key| (*key).to_owned()).collect();
        body::draft_from_fields(draft, &self.fields, &edited);
        draft.custom_scale = draft.custom_scale.clamp(*CUSTOM_SCALE.start(), *CUSTOM_SCALE.end());
        draft.poster_scale = draft.poster_scale.clamp(10.0, 1000.0);
        draft.overlap = draft.overlap.clamp(0.0, 144.0);
        draft.creep = draft.creep.clamp(0.0, print::MAX_CREEP);
        if !body::PER_SHEET.contains(&draft.per_sheet) {
            draft.per_sheet = PrintDraft::default().per_sheet;
        }
        draft.collate = self.collate;
        if let Some(paper) = draft.paper_index(&self.paper) {
            draft.paper = paper;
            draft.paper_overridden = true;
            // The paper is the preset's own: leaving Label gives back nothing older.
            if draft.handling != Handling::Label {
                draft.paper_before_label = None;
            }
        }
        draft.sheet = 0;
    }
}

impl PrintDraft {
    /// Whether everything a preset keeps, but for the paper, is as a fresh install prints.
    pub fn is_default_setup(&self) -> bool {
        let fresh = PrintDraft::default();
        self.collate == fresh.collate && kept_fields(self) == kept_fields(&fresh)
    }

    /// Puts back what a fresh install prints with, but for the paper, which is the printer's.
    pub fn apply_default_setup(&mut self) {
        let fresh = PrintDraft::default();
        let paper = if self.handling == Handling::Label { self.paper_before_label.unwrap_or(self.paper) } else { self.paper };
        let paper = self.paper_name_at(paper);
        Preset { name: String::new(), collate: fresh.collate, paper, fields: kept_fields(&fresh) }.apply(self);
    }

    /// The preset the settings are those of, by its name.
    pub fn matching_preset(&self) -> Option<&Preset> {
        self.presets.iter().find(|preset| {
            let mut with = self.clone();
            preset.apply(&mut with);
            with.collate == self.collate && with.paper_name() == self.paper_name() && kept_fields(&with) == kept_fields(self)
        })
    }

    /// Puts the settings of the preset `name` in place.
    pub fn apply_preset(&mut self, name: &str) {
        if let Some(preset) = self.presets.iter().find(|preset| preset.name == name).cloned() {
            preset.apply(self);
        }
    }

    /// Keeps the settings as the preset `name`, replacing one of that name. `false` for a name a preset can't have, or
    /// when the list is full.
    pub fn save_preset(&mut self, name: &str) -> bool {
        let Some(preset) = Preset::of(self, name) else { return false };
        self.presets.retain(|kept| kept.name != preset.name);
        if self.presets.len() >= MAX_PRESETS {
            return false;
        }
        let at = self.presets.partition_point(|kept| kept.name < preset.name);
        self.presets.insert(at, preset);
        true
    }

    /// Whether [`save_preset`](PrintDraft::save_preset) would take the name.
    pub fn can_save_preset(&self, name: &str) -> bool {
        checked_name(name).is_some_and(|name| self.presets.len() < MAX_PRESETS || self.presets.iter().any(|kept| kept.name == name))
    }

    pub fn remove_preset(&mut self, name: &str) {
        self.presets.retain(|preset| preset.name != name);
    }
}

/// The presets for the settings file.
pub fn to_json(presets: &[Preset]) -> serde_json::Value {
    presets
        .iter()
        .map(|preset| serde_json::json!({ "name": preset.name, "collate": preset.collate, "paper": preset.paper, "settings": preset.fields }))
        .collect()
}

/// The presets read back from the settings file; `None` when it holds no list. An entry that is not a preset is
/// skipped, as is a second one of the same name; a value no field can hold leaves that setting as it is.
pub fn from_json(value: &serde_json::Value) -> Option<Vec<Preset>> {
    let mut presets: Vec<Preset> = Vec::new();
    for entry in value.as_array()? {
        let Some(preset) = read_entry(entry) else { continue };
        if presets.len() < MAX_PRESETS && presets.iter().all(|kept| kept.name != preset.name) {
            presets.push(preset);
        }
    }
    presets.sort_by(|a, b| a.name.cmp(&b.name));
    Some(presets)
}

fn read_entry(entry: &serde_json::Value) -> Option<Preset> {
    let name = checked_name(entry.get("name")?.as_str()?)?;
    let collate = entry.get("collate")?.as_bool()?;
    let paper = entry.get("paper")?.as_str().filter(|name| crate::print_paper::is_paper_name(name))?.to_owned();
    let mut fields: DialogFields = serde_json::from_value(entry.get("settings")?.clone()).ok()?;
    fields.retain_fitting(&KEYS, |_, _| true);
    Some(Preset { name, collate, paper, fields })
}

#[cfg(test)]
mod tests {
    use super::*;
    use halopdf_engine::print::{Content, Orientation, SizeMode, spool::Duplex};

    /// A draft with every kind of setting a preset keeps away from its start.
    fn booklet() -> PrintDraft {
        let mut draft = PrintDraft {
            collate: false,
            grayscale: true,
            duplex: Some(Duplex::ShortEdge),
            size: SizeMode::Custom(85.0),
            custom_scale: 85.0,
            orientation: Orientation::Landscape,
            content: Content::DocumentAndStamps,
            creep: 0.5,
            as_image: true,
            dpi: 600.0,
            ..PrintDraft::default()
        };
        draft.set_handling(Handling::Booklet);
        draft.paper = draft.paper_index("A4").unwrap();
        draft
    }

    #[test]
    fn a_preset_brings_back_every_setting_after_a_restart() {
        let mut draft = booklet();
        assert!(draft.save_preset("  Booklet A4 "));
        let read = from_json(&serde_json::from_str(&to_json(&draft.presets).to_string()).unwrap()).unwrap();
        assert_eq!(read, draft.presets, "the file gives back the same presets");
        assert_eq!(read[0].name, "Booklet A4");

        let mut fresh = PrintDraft { presets: read, copies: 3, range: "2-4".into(), ..PrintDraft::default() };
        assert!(fresh.matching_preset().is_none());
        fresh.apply_preset("Booklet A4");
        assert_eq!(fresh.matching_preset().map(|preset| preset.name.as_str()), Some("Booklet A4"));
        assert_eq!(kept_fields(&fresh), kept_fields(&draft));
        assert_eq!((fresh.collate, fresh.paper_name()), (false, "A4".to_owned()));
        assert_eq!((fresh.copies, fresh.range.as_str()), (3, "2-4"), "the job's own choices stay");

        fresh.reverse = true;
        assert!(fresh.matching_preset().is_none(), "a changed setting is no longer the preset's");
        fresh.apply_default_setup();
        assert!(fresh.is_default_setup());
        assert_eq!(fresh.paper_name(), "A4", "the paper is the printer's, not the defaults'");
    }

    #[test]
    fn a_name_is_kept_once_and_an_unusable_one_is_refused() {
        let mut draft = PrintDraft::default();
        for name in ["", "   ", "a\nb", &"x".repeat(MAX_NAME_CHARS + 1)] {
            assert!(!draft.can_save_preset(name) && !draft.save_preset(name), "{name:?}");
        }
        assert!(draft.save_preset("Draft"));
        draft.grayscale = true;
        assert!(draft.save_preset("Draft"), "the same name replaces the preset");
        assert_eq!(draft.presets.len(), 1);
        assert!(draft.matching_preset().is_some());
        draft.remove_preset("Draft");
        assert!(draft.presets.is_empty());
        for at in 0..MAX_PRESETS {
            assert!(draft.save_preset(&format!("{at}")));
        }
        assert!(!draft.can_save_preset("one more"));
        assert!(draft.can_save_preset("7"), "replacing one needs no room");
    }

    /// A settings file written by hand can hold anything: what is no preset is left out, and a wild number ends inside
    /// its field's range.
    #[test]
    fn a_damaged_settings_file_gives_no_broken_job() {
        let good = |settings: serde_json::Value| serde_json::json!({ "name": "P", "collate": true, "paper": "A4", "settings": settings });
        for bad in [
            serde_json::json!(3),
            serde_json::json!({ "name": "P" }),
            serde_json::json!({ "name": "", "collate": true, "paper": "A4", "settings": {} }),
            serde_json::json!({ "name": "P", "collate": "yes", "paper": "A4", "settings": {} }),
            serde_json::json!({ "name": "P", "collate": true, "paper": 4, "settings": {} }),
            good(serde_json::json!("none")),
        ] {
            assert_eq!(from_json(&serde_json::json!([bad])), Some(Vec::new()), "{bad}");
        }
        assert_eq!(from_json(&serde_json::json!({})), None);
        let wild = good(serde_json::json!({ "custom_scale": 1e9, "poster_scale": -4.0, "overlap": 1e6, "per_sheet": "5000", "cols": 1e12,
            "size": "no such size", "handling": 7, "printer": "someone else's" }));
        let mut draft = PrintDraft { presets: from_json(&serde_json::json!([wild])).unwrap(), ..PrintDraft::default() };
        draft.apply_preset("P");
        assert_eq!((draft.custom_scale, draft.poster_scale, draft.overlap), (1000.0, 10.0, 144.0));
        assert_eq!((draft.size, draft.handling), (SizeMode::Fit, Handling::Size));
        assert_eq!((draft.per_sheet, draft.cols, draft.printer), (2, print::MAX_GRID, None));
        assert!(draft.settings(3, &[]).is_ok());
    }
}
