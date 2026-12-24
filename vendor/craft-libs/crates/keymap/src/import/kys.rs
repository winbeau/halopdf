//! Photoshop keyboard shortcut sets (`.kys`, Edit › Keyboard Shortcuts › Save Set, and the live
//! `Keyboard Shortcuts.psp`, the same XML): read into a [`ForeignSet`] for [`crate::plan`], and
//! written from a keymap for the dialog's Set row export.
//!
//! A `.kys` is `<command kind="static|dynamic" name="Gaussian Blur...">` rows, each with one or
//! more `<shortcut>Control+Opt+Cmd+G</shortcut>`, then `<tool>` keys. Photoshop names a command by
//! its menu label alone, so [`crate::plan`] matches by label. A set saved on Windows spells the
//! command modifier `Ctrl` ([`crate::Flavor::Windows`]); a Mac set's `Control` is the Control key.
//! Sets the suite writes carry each command's id (`craft-id`, which Photoshop ignores), so they
//! read back exactly.


