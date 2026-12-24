//! `ModifierKeysPanel`: on-screen toggles for the modifier keys, for a touch screen without a keyboard.

use crate::contract::{Bind, Pattern};
use craft_keymap::Mods;

/// A panel of latching modifier-key toggles: a press on one holds that modifier for the next click or key.
///
/// - Three toggle buttons, Shift, the command key and Alt, over one binding of the latched modifiers.
/// - Each face is the modifier as chord text writes it on the OS (`⇧ ⌘ ⌥` on macOS, `Shift Ctrl Alt` elsewhere), and
///   its accessible name the modifier's spoken name (`Shift`, `Cmd`, `Option` on macOS).
/// - The app hands the binding's value to the runtime as the frame's latched modifiers (`FrameInput::latched`): every
///   press and drag then reads them as held. Key chords read the keyboard's own modifiers.
/// - The panel adds no words: its title is the dock panel's.
#[must_use = "show the panel with `show`"]
#[derive(Pattern)]
pub struct ModifierKeysPanel<'a> {
    latched: Bind<'a, Mods>,
}
