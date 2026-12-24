#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::edit::*;
use crate::format::ErrorKind;
use crate::{ColorToken, ContrastIntent, IconPackId, Mode, ModePins, Rgba, ThemeDef, Variants, builtins};

fn builtin(id: &str) -> ThemeDef {
    builtins().iter().find(|t| t.id.as_str() == format!("craft.{id}")).unwrap().clone()
}

/// A theme with both modes and no pins of its own.
fn bare() -> ThemeDef {
    let mut t = builtin("graphite");
    t.pins = ModePins::default();
    t.high_contrast = ModePins::default();
    t.apps.clear();
    t
}

fn has(errors: &crate::format::FormatErrors, f: impl Fn(&ErrorKind) -> bool) -> bool {
    errors.0.iter().any(|e| f(&e.kind))
}

fn pin(token: ColorToken, color: Rgba) -> Edit {
    Edit::SetPin { slot: PinSlot::theme(), mode: Mode::Light, token, color }
}

