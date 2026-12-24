#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
//! The Craft design system's theme model: primitives (sRGB and OKLCH colour, WCAG contrast,
//! 12-step colour ramps, fixed scales), the semantic layer built on them (themes as seeds and
//! pins, derivation with a contrast pass, Size presets, type roles and [`resolve`]), the user's selection with its resolution
//! ([`resolve_selection`]), and
//! [`explain`], which reports how each colour got its value and every contrast pair measured.
//!
//! Pure data and functions: no egui, no I/O, no threads. `craft_ui::theme` turns tokens into egui
//! ones.
//!
//! ```
//! use craft_theme::{Appearance, Contrast, Mode, Size, TextSize, format, resolve};
//!
//! let file = br##"{"schema": "craft-design-theme", "schema_version": 1, "id": "example",
//!     "seeds": {"neutral": "#8b8d98", "accent": "#3e63dd",
//!               "status": {"good": "#30a46c", "warn": "#ffc53d", "bad": "#e5484d", "info": "#0090ff"}}}"##;
//! let theme = format::parse(file).unwrap().theme;
//! let appearance = Appearance { mode: Mode::Dark, contrast: Contrast::Standard, size: Size::Compact, text_size: TextSize::Small, reduced_motion: false };
//! let resolved = resolve(&theme, appearance, None);
//! assert!(resolved.warnings.is_empty());
//! ```
#![warn(missing_docs)]

mod app_sizes;
mod builtins;
pub mod color;
mod color_model;
pub mod contrast;
mod derive;
pub mod dump;
mod explain;
pub mod format;
mod id;
mod identify;
mod parts;
pub mod ramp;
pub mod report;
mod resolve;
pub mod scale;
pub mod selection;
pub mod sizes;
mod stateful;
mod theme;
mod token_group;
mod tokens;
mod values;
pub mod variant;

#[cfg(test)]
mod app_sizes_tests;
#[cfg(test)]
mod color_model_tests;
#[cfg(test)]
mod explain_tests;
#[cfg(test)]
mod format_tests;
#[cfg(test)]
mod semantic_tests;
#[cfg(test)]
mod sizes_tests;
#[cfg(test)]
mod stateful_tests;
#[cfg(test)]
mod tests;

pub use app_sizes::AppSizes;
pub use builtins::builtins;
pub use color::{Hsb, Rgba, Srgba};
pub use color_model::{Channel, ColorModel, DefaultOn, HsbModel, LabModel, MAX_CHANNELS, ModelValues, OklchModel, RgbModel, builtin_models};
pub use contrast::{contrast_ratio, ensure_contrast, text_contrast_min};
pub use derive::{ContrastCheck, PassMove, over};
pub use explain::{ColorOrigin, Explained, PairReport, SizeLayer, SizeOrigin, explain, explain_sized};
pub use id::{AppId, IconPackId, IdError, RESERVED_PREFIX, SUITE_DEFAULT, ThemeId};
pub use identify::identifiable_outline;
pub use parts::{BySize, ControlSize, LabelColor, MenuTint, State, States};
pub use ramp::Mode;
pub use resolve::{Resolved, resolve, resolve_sized};
pub use scale::{Duration, Easing, Elevation, Opacity, Stroke};
pub use selection::{ComponentSet, ContrastChoice, ModeChoice, MotionChoice, SystemAppearance};
pub use stateful::{FlagMask, Flags, Mix, Resolve, StateMix, Stateful};
pub use theme::{
    Appearance, Contrast, ContrastIntent, EdgeSeed, GripSeed, InterfaceFont, ModePins, ModeSeeds, Pins, Seeds, ShapeSeed, Size, TextSize, ThemeDef,
    Variants,
};
pub use token_group::{GroupValues, TokenGroup};
pub use tokens::{
    BarSizes, ColorToken, ColorTokens, ControlSizes, DialogSizes, DockColumnSizes, Edge, ElevationTokens, FloatSizes, FontSlot, Gaps, GripMark,
    GripShape, HandleSizes, HitSizes, IconSizes, Insets, KnobShape, LengthSizes, LetterCase, Motion, MotionTokens, Pads, PaneSizes, PlotSizes,
    RadiusSet, RailSizes, RampSizes, RowSizes, ShapeTokens, SizeTokens, SpaceTokens, Status, StrokeTokens, ThumbSamples, ThumbSizes, Tokens,
    TypeRole, TypeStyle, TypeTokens, WellShape, WindowSizes,
};
pub use values::ColorSource;
pub use variant::{CustomVariant, Emphasis, RadiusStep, Variant, VariantLook};

#[cfg(test)]
extern crate self as craft_theme;

#[cfg(test)]
#[path = "../tests/main.rs"]
mod integration;
