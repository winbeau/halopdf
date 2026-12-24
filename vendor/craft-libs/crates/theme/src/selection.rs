//! What the user picked (theme per mode, mode, contrast, motion, size, text size, component set), how the suite's
//! choice, an app's own choice and the app's defaults combine, and resolution of the result
//! against what the OS reports.

use super::ramp::Mode;
use super::resolve::Resolved;
use super::theme::{Appearance, Contrast, Size, TextSize, ThemeDef, Variants};
use crate::ThemeId;

/// Light, dark, or whatever the OS reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModeChoice {
    #[allow(missing_docs)]
    Light,
    #[allow(missing_docs)]
    Dark,
    /// The OS's mode, else the app's fallback mode.
    System,
}

impl From<Mode> for ModeChoice {
    fn from(mode: Mode) -> Self {
        match mode {
            Mode::Light => ModeChoice::Light,
            Mode::Dark => ModeChoice::Dark,
        }
    }
}

/// Standard, high, or whatever the OS reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContrastChoice {
    #[allow(missing_docs)]
    Standard,
    #[allow(missing_docs)]
    High,
    /// The OS's contrast, else standard.
    #[default]
    System,
}

impl From<Contrast> for ContrastChoice {
    fn from(contrast: Contrast) -> Self {
        match contrast {
            Contrast::Standard => ContrastChoice::Standard,
            Contrast::High => ContrastChoice::High,
        }
    }
}

/// Motion as designed, reduced, or whatever the OS reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionChoice {
    /// Motion as the theme designs it.
    Full,
    /// Reduced motion: every duration is zero.
    Reduced,
    /// Nothing animates: for hosts and tests that must see end states. The reduced-motion appearance applies.
    Off,
    /// The OS's reduced-motion setting, else full motion.
    #[default]
    System,
}

impl MotionChoice {
    /// Whether motion is reduced: the chosen answer, or what the OS reports (`None`: not
    /// reduced) when the choice is [`MotionChoice::System`].
    pub fn reduced(self, system: Option<bool>) -> bool {
        match self {
            MotionChoice::Full => false,
            MotionChoice::Reduced | MotionChoice::Off => true,
            MotionChoice::System => system.unwrap_or(false),
        }
    }
}

/// A theme for each mode. Either slot may hold [`crate::APP_DEFAULT`].
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub(in crate) struct ThemePair {
    /// The theme used in light mode.
    pub(in crate) light: ThemeId,
    /// The theme used in dark mode.
    pub(in crate) dark: ThemeId,
}

impl ThemePair {
    /// `id` in both slots.
    pub fn same(id: ThemeId) -> Self {
        ThemePair { light: id.clone(), dark: id }
    }

    /// The slot for `mode`.
    pub(in crate) fn slot(&self, mode: Mode) -> &ThemeId {
        match mode {
            Mode::Light => &self.light,
            Mode::Dark => &self.dark,
        }
    }

    /// Puts `theme` in both slots if it has both variants, else in its own mode's slot.
    pub fn pick(&mut self, theme: &ThemeDef) {
        match theme.variants {
            Variants::Both => *self = ThemePair::same(theme.id.clone()),
            Variants::LightOnly => self.light = theme.id.clone(),
            Variants::DarkOnly => self.dark = theme.id.clone(),
        }
    }
}

/// The set of component looks an app shows: each component that has variants maps the set to one of them (a ruler's
/// face, for one), and every other component looks the same in each set. A component stays functionally identical
/// across sets. The app states its set ([`AppDefaults::set`]); the suite's choice never carries one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComponentSet {
    /// The look the creative apps' users expect.
    #[default]
    Creative,
    /// The look the productivity apps' users expect.
    Productivity,
}

/// What the user picked, every field concrete (after defaults are filled in).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub(in crate) struct Selection {
    /// The theme for each mode.
    pub(in crate) theme: ThemePair,
    /// Light, dark or the OS's mode.
    pub(in crate) mode: ModeChoice,
    /// Standard, high or the OS's contrast.
    pub(in crate) contrast: ContrastChoice,
    /// Full, reduced or the OS's motion.
    pub(in crate) motion: MotionChoice,
    /// The size set.
    pub(in crate) size: Size,
    /// The text size.
    pub(in crate) text_size: TextSize,
    /// The component set: the app's own, never the suite's.
    #[serde(default)]
    pub(in crate) set: ComponentSet,
}

/// What the OS reports; `None` where it gives no answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SystemAppearance {
    /// The OS's mode.
    pub mode: Option<Mode>,
    /// The OS's contrast preference.
    pub contrast: Option<Contrast>,
    /// Whether the OS asks for reduced motion.
    pub reduced_motion: Option<bool>,
}

/// What an app paints for a selection.
#[derive(Clone, Debug, PartialEq)]
pub(in crate) struct Shown {
    /// The theme resolved: the selection's, the app's default or [`crate::SUITE_DEFAULT`].
    pub(in crate) theme: ThemeId,
    /// The appearance it was resolved for, "System" replaced by the OS's answer or the
    /// fallbacks. `mode` is the mode asked for; [`Resolved::variant_used`] is the one shown.
    pub(in crate) appearance: Appearance,
    /// The resolved tokens and what was used to resolve them.
    pub(in crate) resolved: Resolved,
    /// Why the result differs from what the selection asked for, in the order the steps found
    /// them: mode, theme, variant.
    pub(in crate) notices: Vec<Fallback>,
}

/// One way the result differs from the selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate) enum Fallback {
    /// No theme has this id (deleted, or from another machine). Reported for each id tried.
    UnknownTheme(ThemeId),
    /// The theme has only this variant and the other mode was asked for.
    OnlyVariant(Mode),
    /// The mode follows the system and the OS gave no answer: the app's fallback mode.
    SystemSilent,
}

