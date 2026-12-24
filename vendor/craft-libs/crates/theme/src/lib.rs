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
mod explain_tests;
#[cfg(test)]
mod app_sizes_tests;
#[cfg(test)]
mod color_model_tests;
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
pub use color::Hsb; /*G1*/
pub use color::Rgba; /*G1*/
pub use color::Srgba; /*G1*/
pub use color_model::Channel; /*G2*/
pub use color_model::ColorModel; /*G2*/
pub use color_model::DefaultOn; /*G2*/
pub use color_model::HsbModel; /*G2*/
pub use color_model::LabModel; /*G2*/
pub use color_model::MAX_CHANNELS; /*G2*/
pub use color_model::ModelValues; /*G2*/
pub use color_model::OklchModel; /*G2*/
pub use color_model::RgbModel; /*G2*/
pub use color_model::builtin_models; /*G2*/
pub use contrast::contrast_ratio; /*G3*/
pub use contrast::ensure_contrast; /*G3*/
pub use contrast::text_contrast_min; /*G3*/
pub use derive::ContrastCheck; /*G4*/
pub(in crate) use derive::PassMove; /*G4*/
pub use derive::over; /*G4*/
pub use explain::{ColorOrigin, Explained, PairReport, SizeLayer, SizeOrigin, explain, explain_sized};
pub use id::AppId; /*G5*/
pub use id::IconPackId; /*G5*/
pub use id::IdError; /*G5*/
pub use id::RESERVED_PREFIX; /*G5*/
pub use id::SUITE_DEFAULT; /*G5*/
pub use id::ThemeId; /*G5*/
pub use identify::identifiable_outline;
pub use parts::BySize; /*G6*/
pub use parts::ControlSize; /*G6*/
pub use parts::LabelColor; /*G6*/
pub use parts::MenuTint; /*G6*/
pub use parts::State; /*G6*/
pub use parts::States; /*G6*/
pub use ramp::Mode;
pub use resolve::Resolved; /*G7*/
pub use resolve::resolve; /*G7*/
pub use resolve::resolve_sized; /*G7*/
#[allow(dead_code, unused_imports)]/*K*/ pub use scale::Duration; /*G8*/
pub(in crate) use scale::Easing; /*G8*/
pub use scale::Elevation; /*G8*/
pub use scale::Opacity; /*G8*/
pub use scale::Stroke; /*G8*/
pub use selection::ComponentSet; /*G9*/
pub use selection::ContrastChoice; /*G9*/
pub use selection::ModeChoice; /*G9*/
pub use selection::MotionChoice; /*G9*/
pub use selection::SystemAppearance; /*G9*/
pub use stateful::FlagMask; /*G10*/
pub use stateful::Flags; /*G10*/
pub use stateful::Mix; /*G10*/
pub use stateful::Resolve; /*G10*/
pub use stateful::StateMix; /*G10*/
pub use stateful::Stateful; /*G10*/
pub use theme::Appearance; /*G11*/
pub use theme::Contrast; /*G11*/
pub(in crate) use theme::ContrastIntent; /*G11*/
pub(in crate) use theme::EdgeSeed; /*G11*/
pub use theme::GripSeed; /*G11*/
pub use theme::InterfaceFont; /*G11*/
pub(in crate) use theme::ModePins; /*G11*/
pub(in crate) use theme::ModeSeeds; /*G11*/
pub(in crate) use theme::Pins; /*G11*/
pub(in crate) use theme::Seeds; /*G11*/
pub use theme::ShapeSeed; /*G11*/
pub use theme::Size; /*G11*/
pub use theme::TextSize; /*G11*/
pub use theme::ThemeDef; /*G11*/
pub use theme::Variants; /*G11*/
pub use token_group::GroupValues; /*G12*/
pub use token_group::TokenGroup; /*G12*/
pub(in crate) use tokens::BarSizes; /*G13*/
pub use tokens::ColorToken; /*G13*/
pub use tokens::ColorTokens; /*G13*/
pub(in crate) use tokens::ControlSizes; /*G13*/
pub(in crate) use tokens::DialogSizes; /*G13*/
pub(in crate) use tokens::DockColumnSizes; /*G13*/
pub use tokens::Edge; /*G13*/
pub(in crate) use tokens::ElevationTokens; /*G13*/
pub(in crate) use tokens::FloatSizes; /*G13*/
pub use tokens::FontSlot; /*G13*/
pub(in crate) use tokens::Gaps; /*G13*/
pub use tokens::GripMark; /*G13*/
pub use tokens::GripShape; /*G13*/
pub(in crate) use tokens::HandleSizes; /*G13*/
pub use tokens::HitSizes; /*G13*/
pub(in crate) use tokens::IconSizes; /*G13*/
pub(in crate) use tokens::Insets; /*G13*/
pub use tokens::KnobShape; /*G13*/
pub(in crate) use tokens::LengthSizes; /*G13*/
pub use tokens::LetterCase; /*G13*/
pub use tokens::Motion; /*G13*/
pub use tokens::MotionTokens; /*G13*/
pub(in crate) use tokens::Pads; /*G13*/
pub(in crate) use tokens::PaneSizes; /*G13*/
pub(in crate) use tokens::PlotSizes; /*G13*/
pub(in crate) use tokens::RadiusSet; /*G13*/
pub(in crate) use tokens::RailSizes; /*G13*/
pub(in crate) use tokens::RampSizes; /*G13*/
pub(in crate) use tokens::RowSizes; /*G13*/
pub(in crate) use tokens::ShapeTokens; /*G13*/
pub(in crate) use tokens::SizeTokens; /*G13*/
pub(in crate) use tokens::SpaceTokens; /*G13*/
pub(in crate) use tokens::Status; /*G13*/
pub(in crate) use tokens::StrokeTokens; /*G13*/
pub(in crate) use tokens::ThumbSamples; /*G13*/
pub(in crate) use tokens::ThumbSizes; /*G13*/
pub use tokens::Tokens; /*G13*/
pub use tokens::TypeRole; /*G13*/
pub(in crate) use tokens::TypeStyle; /*G13*/
pub(in crate) use tokens::TypeTokens; /*G13*/
pub(in crate) use tokens::WellShape; /*G13*/
pub(in crate) use tokens::WindowSizes; /*G13*/
pub use variant::CustomVariant; /*G14*/
pub use variant::Emphasis; /*G14*/
pub use variant::RadiusStep; /*G14*/
pub use variant::Variant; /*G14*/
pub use variant::VariantLook; /*G14*/

#[cfg(test)]
extern crate self as craft_theme;

#[cfg(test)]
#[path = "../tests/main.rs"]
mod integration;
