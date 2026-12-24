//! What the user picked (theme per mode, mode, contrast, motion, size, text size, component set), how the suite's
//! choice, an app's own choice and the app's defaults combine, and resolution of the result
//! against what the OS reports.

use super::ramp::Mode;
use super::theme::Contrast;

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
