//! `NamedPresetRow`: a preset picker with a name prompt and the commands New, Rename, Delete and the file entries, as
//! buttons or one menu.
//!
//! The host keeps the library and performs every event the row reports. New and Rename open the prompt: Enter or OK
//! commits the name, Escape or Cancel closes it, and a name the host refuses shows its message under the field and
//! keeps the prompt open.

use super::files::PresetFiles;
use super::model::PresetError;
use super::picker::PresetPicker;
use crate::contract::{MemoKey, MemoProps, Props as _, Remember as _};
use crate::list::RowTest;
use crate::runtime::commands::CommandSet as _;
use crate::runtime::env::Label;
use craft_behavior::Value;
use std::hash::Hash;

/// How a [`NamedPresetRow`] lays out its commands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum NamedPresetStyle {
    /// Buttons after the picker: the file entries, then New…. Rename… and Delete are the picker's context menu
    /// (Photoshop's Contour Editor).
    #[default]
    Buttons,
    /// One "Manage presets" button with a menu: Save as New Preset…, Rename…, Delete, then the file entries
    /// (Illustrator's Image Trace).
    Menu,
}

/// Whether a name may be used: the host's answer for a typed name.
pub struct NameCheck<'a>(Box<dyn NameChecker + 'a>);

/// By its inputs and its `fn`, walked only when a memoized view takes the key.
impl MemoProps for NameCheck<'_> {
    fn key(&self, key: &mut MemoKey) {
        self.0.key(key);
    }
}

/// A name check: its answer, and the key of its inputs and `fn`.
trait NameChecker {
    fn refuses(&self, name: &str) -> Option<PresetError>;
    fn key(&self, key: &mut MemoKey);
}

/// A preset picker with the commands that make, rename and delete presets.
///
/// - **Picker.** The host builds the `PresetPicker` and its bindings; a pick comes back as `Apply`.
/// - **Prompt.** New opens the name field, focused, with the suggestion; Rename opens it with the current name. The host's
///   `check_name` refuses a name, and the message shows through the field. A name equal to the current name, ignoring
///   case, is no clash with itself, and the same name changes nothing.
/// - **Built-in presets.** `built_in` presets show "(built-in)" after their name and cannot be renamed or deleted.
/// - **Files.** `files` adds its Load, Replace and Save entries.
/// - **Style.** `Buttons` (the default) puts the file entries and New… as buttons after the picker, with Rename… and
///   Delete as the picker's context menu; `Menu` puts them all in one "Manage presets" menu.
/// - **Keys.** F2 on the picker renames a user preset ([`NamedPresetCommands`] has the keys).
#[must_use = "show the row with `show`"]
#[derive(crate::contract::Pattern, crate::contract::Props)]
#[pattern(probe(NamedPresetRow<'static, u32>))]
pub struct NamedPresetRow<'a, K: Value + Eq + Hash + crate::contract::MemoProps + 'static> {
    label: Label,
    picker: PresetPicker<'a, K>,
    /// The name the New prompt starts with, and the name an empty field stands for.
    #[prop(into)]
    suggest_name: Option<String>,
    /// Whether a typed name may be used.
    #[prop]
    check_name: Option<NameCheck<'a>>,
    /// Which presets are built in.
    #[prop(func = "Fn(&K) -> bool")]
    built_in: Option<RowTest<'a, K>>,
    /// The file entries of the menu.
    #[prop]
    files: Option<&'a PresetFiles<'a, K>>,
    /// How the commands are laid out.
    #[prop]
    style: NamedPresetStyle,
}
