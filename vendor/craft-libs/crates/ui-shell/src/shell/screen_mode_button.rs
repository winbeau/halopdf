//! `ScreenModeButton`: the status bar's screen mode button, a flyout of the shell's screen modes.

use super::screen_mode::ScreenMode;

/// A flyout button over the screen modes of the shell's set, with `mode` marked: a click, Enter or Space cycles; a
/// hold, a drag away or a right click lists the modes without cycling. The face is the Cycle command's icon and tooltip; disabled
/// while Cycle is disabled.
#[must_use = "show the button with `show`"]
#[derive(crate::contract::Pattern)]
pub struct ScreenModeButton {
    mode: ScreenMode,
}
