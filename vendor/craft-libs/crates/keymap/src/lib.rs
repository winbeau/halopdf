#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

//! Keyboard bindings for the Craft suite.
//!
//! [`chord`] holds the key and modifier types, the canonical text form that settings and control
//! protocols store, display text per platform, and a reader for other applications' key text.
//! [`command`] names what a binding runs, [`scope`] where it works, and [`keymap`] holds an app's
//! catalog with default bindings, the user's [`Overrides`], dispatch ([`Keymap::lookup`]),
//! editing and conflicts. [`profiles`] keeps named sets of overrides; [`reserved`] lists the
//! chords each operating system takes, and a keymap reserves no chord unless the app opts in with
//! [`Keymap::with_reserved`], e.g. `with_reserved(reserved::system(platform))`. [`import`] brings
//! in other applications' shortcut sets. [`layout`] decides which chord a key press means on the
//! user's keyboard layout, for matching, recording and labels. [`editor`] is the model of a
//! shortcut editor: undo, a chord recorder, conflict queries and search. With the `egui` feature,
//! the `egui` module
//! converts to and from egui keys and matches key presses against bindings.
//!
//! ```
//! use craft_keymap::{Chord, Platform};
//!
//! let chord = Chord::parse("⇧⌘Z").unwrap();
//! assert_eq!(chord.to_string(), "Cmd+Shift+Z");
//! assert_eq!(chord.display(Platform::Mac), "⇧⌘Z");
//! assert_eq!(chord.display(Platform::Windows), "Ctrl+Shift+Z");
//! ```
//!
//! # A catalog and dispatch
//!
//! The app lists every command it can bind. A command with parameters has the key
//! `window.panel {"panel":"layers"}` in settings and reports. Tools of one group share a key and
//! cycle. A binding can name a scope other than the command's home scope.
//!
//! ```
//! use craft_keymap::{Active, CommandDef, Binding, Chord, CommandRef, Keymap, CommandKind, Lookup, Platform, Scope, Scopes};
//! use serde_json::json;
//!
//! let key = |text: &str| Binding::parse(text).unwrap();
//! let layers = CommandRef::with_params("window.panel", json!({"panel": "layers"}));
//! let select = CommandKind::Tool { group: Some("select".into()) };
//! let catalog = vec![
//!     CommandDef::new("file.save", "Save", Scope::app()).with_path(vec!["File".into(), "Save".into()]).with_default(key("Cmd+S")),
//!     CommandDef::new(layers.clone(), "Layers", Scope::app()).with_path(vec!["Window".into(), "Layers".into()]).with_default(key("F7")),
//!     CommandDef::new("tool.marquee", "Marquee Tool", Scope::app()).with_kind(select.clone()).with_default(key("M")),
//!     CommandDef::new("tool.ellipse", "Elliptical Marquee Tool", Scope::app()).with_kind(select).with_default(key("M")),
//!     // Home scope: the Timeline panel, where it wins over the app's L.
//!     CommandDef::new("timeline.loop", "Loop", Scope::new("Timeline").unwrap()).with_default(key("L")),
//!     CommandDef::new("layer.lock", "Lock Layer", Scope::app()).with_default(key("L")),
//!     // An app command whose binding works only in the Text context.
//!     CommandDef::new("type.bold", "Bold", Scope::app()).with_default(key("Text: Cmd+B")),
//! ];
//! let keymap = Keymap::new(catalog, Scopes::new().with_panel("Timeline").with_context("Text"), Platform::Mac);
//! assert_eq!(layers.key(), r#"window.panel {"panel":"layers"}"#);
//!
//! // Dispatch: the chord pressed, whether it is a double press, and what has the keyboard.
//! let press = |text: &str, active: &Active| keymap.lookup(&Chord::parse(text).unwrap(), false, active);
//! assert_eq!(press("F7", &Active::NONE), Lookup::Run(layers));
//! assert_eq!(press("L", &Active::panel("Timeline")), Lookup::Run("timeline.loop".into()));
//! assert_eq!(press("L", &Active::NONE), Lookup::Run("layer.lock".into()));
//! assert_eq!(press("M", &Active::NONE), Lookup::Cycle(vec!["tool.marquee".into(), "tool.ellipse".into()]));
//! let editing = Active { contexts: &["Text"], typing: true, ..Active::NONE };
//! assert_eq!(press("Cmd+B", &editing), Lookup::Run("type.bold".into()));
//! assert_eq!(press("M", &editing), Lookup::None, "plain keys go to the text field");
//! ```
//!
//! # Storing overrides
//!
//! [`Overrides`] is a field of the app's craft-settings type, marked
//! `#[serde(with = "craft_keymap::keymap::overrides_list")]` so that it is stored as an array of
//! `{ command, keys }` tables. craft-settings merges tables key by key with what the file holds,
//! but replaces an array whole, so a reset command (an entry removed) stays removed after saving.
//! Without the attribute, overrides with at most one text per command are written as a table.
//!
//! ```no_run
//! use craft_keymap::{Binding, Keymap, Overrides, Platform, Policy, Scopes};
//! use craft_settings::{Location, Settings, SettingsStore};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Serialize, Deserialize, Default, Clone, PartialEq)]
//! #[serde(default)]
//! struct Prefs {
//!     #[serde(with = "craft_keymap::keymap::overrides_list")]
//!     shortcuts: Overrides,
//! }
//!
//! impl Settings for Prefs {
//!     const APP_ID: &'static str = "acmecraft";
//!     const SCHEMA_VERSION: u32 = 1;
//! }
//!
//! # let catalog = Vec::new();
//! let (mut store, _report) = SettingsStore::<Prefs>::open(Location::Auto);
//! let mut keymap = Keymap::new(catalog, Scopes::new(), Platform::current()).with_overrides(store.get().shortcuts.clone());
//! // Entries for unknown commands and texts that do not parse are kept and listed here.
//! let _problems = keymap.problems();
//!
//! // After each change in the shortcut editor:
//! keymap.assign(&"file.save".into(), Binding::parse("Cmd+Alt+S").unwrap(), Policy::Steal).ok();
//! store.update(|p| p.shortcuts = keymap.overrides().clone());
//! ```
//!
//! An app with named sets stores only [`Profiles`] in place of the `Overrides` field and builds
//! the keymap from the active set:
//! `with_overrides(prefs.shortcut_sets.active_overrides(&builtins).clone())`.
//!
//! # Importing a shortcut set
//!
//! The app's reader builds a [`ForeignSet`]; [`plan`] matches it without changing anything, so a
//! review UI can show [`ImportPlan::commands`] and the report first.
//!
//! ```
//! use craft_keymap::{CommandDef, Binding, ContextRule, Flavor, ForeignEntry, ForeignKey, ForeignSet, ImportOptions, Keymap, Platform};
//! use craft_keymap::{Scope, Scopes, plan};
//!
//! let save = CommandDef::new("file.save", "Save", Scope::app())
//!     .with_path(vec!["File".into(), "Save".into()])
//!     .with_default(Binding::parse("Cmd+S").unwrap());
//! let mut keymap = Keymap::new(vec![save], Scopes::new(), Platform::Windows);
//!
//! let read = |text: &str| ForeignKey::read(Some("Default"), text, Flavor::Windows);
//! let set = ForeignSet::new(vec![
//!     ForeignEntry::new(Some("File"), ["Save"]).with_key(read("Ctrl+Alt+S")).at_line(12),
//!     ForeignEntry::new(Some("File"), ["Frobnicate"]).with_key(read("Ctrl+F")).at_line(13),
//! ])
//! .with_name("My Set");
//! let options = ImportOptions { contexts: vec![("Default".into(), ContextRule::Home)], ..ImportOptions::default() };
//! let planned = plan(&set, &keymap, &options);
//! assert_eq!(planned.commands.len(), 1);
//!
//! let report = planned.apply(&mut keymap);
//! assert_eq!(report.changed[0].to, ["Cmd+Alt+S"]);
//! assert_eq!((report.unmatched[0].item.as_str(), report.unmatched[0].line), ("File > Frobnicate", Some(13)));
//! assert_eq!(keymap.bindings(&"file.save".into()), [Binding::parse("Cmd+Alt+S").unwrap()]);
//! ```
#![warn(missing_docs)]

pub mod chord;
pub mod command;
mod commands;
pub mod editor;
#[cfg(feature = "egui")]
pub mod egui;
pub mod import;
pub mod keymap;
pub(in crate) mod layout;
mod matcher;
pub mod mnemonic;
mod parity;
pub mod profiles;
pub(in crate) mod reserved;
pub mod scope;

pub use chord::foreign::Flavor;
pub use chord::Chord; /*G2*/
pub use chord::Key; /*G2*/
pub(in crate) use chord::MAX_CHORD_TEXT; /*G2*/
pub use chord::Mods; /*G2*/
pub use chord::ParseError; /*G2*/
pub use chord::Platform; /*G2*/
pub use chord::Trigger; /*G2*/
pub use command::CommandRef; /*G3*/
pub(in crate) use command::MAX_KEY; /*G3*/
pub(in crate) use commands::KeymapCommands;
pub(in crate) use editor::DOUBLE_PRESS; /*G4*/
pub(in crate) use editor::EditSession; /*G4*/
pub(in crate) use editor::MAX_UNDO; /*G4*/
pub(in crate) use editor::MAX_UNDO_BYTES; /*G4*/
pub(in crate) use editor::Recorded; /*G4*/
pub(in crate) use editor::Recorder; /*G4*/
pub use import::ContextRule; /*G5*/
pub use import::ForeignEntry; /*G5*/
pub use import::ForeignKey; /*G5*/
pub use import::ForeignSet; /*G5*/
pub use import::ImportOptions; /*G5*/
pub use import::ImportPlan; /*G5*/
pub use import::ImportReport; /*G5*/
pub(in crate) use import::NoneDefined; /*G5*/
pub(in crate) use import::Start; /*G5*/
#[allow(dead_code, unused_imports)]/*K*/ pub use import::plan; /*G5*/
pub use keymap::AssignError; /*G6*/
pub use keymap::Assigned; /*G6*/
pub use keymap::Binding; /*G6*/
pub use keymap::BindingError; /*G6*/
pub use keymap::CommandDef; /*G6*/
pub use keymap::CommandKind; /*G6*/
pub(in crate) use keymap::Conflict; /*G6*/
pub(in crate) use keymap::ConflictKind; /*G6*/
pub(in crate) use keymap::DropReason; /*G6*/
pub use keymap::Holder; /*G6*/
pub use keymap::Keymap; /*G6*/
pub(in crate) use keymap::Lookup; /*G6*/
pub(in crate) use keymap::MAX_BINDING_TEXT; /*G6*/
pub use keymap::MAX_BINDINGS; /*G6*/
pub(in crate) use keymap::MAX_COMMANDS; /*G6*/
pub(in crate) use keymap::MAX_CONFLICTS; /*G6*/
pub use keymap::ModalRule; /*G6*/
pub use keymap::Overrides; /*G6*/
pub use keymap::Policy; /*G6*/
pub(in crate) use keymap::Problem; /*G6*/
pub use keymap::TypingRule; /*G6*/
pub use keymap::text_editing_chords; /*G6*/
pub(in crate) use layout::COMMON_SYMBOLS; /*G7*/
pub use layout::KeyInput; /*G7*/
pub use layout::Layout; /*G7*/
pub(in crate) use layout::SYMBOL_TABLE; /*G7*/
pub(in crate) use layout::SymbolLayout; /*G7*/
pub use matcher::Hit; /*G8*/
pub use matcher::Matcher; /*G8*/
pub use matcher::Press; /*G8*/
pub use parity::ReturnGlyph;
pub use profiles::Builtins; /*G9*/
pub(in crate) use profiles::MAX_EXPORT_BYTES; /*G9*/
pub(in crate) use profiles::MAX_SET_NAME; /*G9*/
pub(in crate) use profiles::MAX_SETS; /*G9*/
pub use profiles::ProfileError; /*G9*/
pub use profiles::Profiles; /*G9*/
pub(in crate) use profiles::SetProblem; /*G9*/
pub use scope::Active; /*G10*/
pub use scope::CommandScope; /*G10*/
pub(in crate) use scope::MAX_SCOPE_NAME; /*G10*/
pub use scope::Scope; /*G10*/
pub(in crate) use scope::ScopeKind; /*G10*/
pub use scope::Scopes; /*G10*/

#[cfg(test)]
extern crate self as craft_keymap;

#[cfg(test)]
#[path = "../tests/main.rs"]
mod integration;
