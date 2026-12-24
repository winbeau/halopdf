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
pub(in crate) mod contrast;
mod derive;
pub(in crate) mod dump;
pub(in crate) mod edit;
mod explain;
pub mod format;
mod id;
mod identify;
mod parts;
pub(in crate) mod ramp;
pub(in crate) mod report;
mod resolve;
pub(in crate) mod scale;
pub mod selection;
pub(in crate) mod sizes;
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
mod edit_tests;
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

pub use app_sizes::AppSizes; /*G0*/
pub(in crate) use app_sizes::SizeMap; /*G0*/
pub(in crate) use app_sizes::SizeValue; /*G0*/
pub use builtins::builtins;
pub use color::Hsb; /*G1*/
pub(in crate) use color::Lab; /*G1*/
pub(in crate) use color::Oklab; /*G1*/
pub(in crate) use color::Oklch; /*G1*/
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
pub(in crate) use color_model::kept_or_converted; /*G2*/
pub use contrast::contrast_ratio; /*G3*/
pub use contrast::ensure_contrast; /*G3*/
pub(in crate) use contrast::relative_luminance; /*G3*/
pub use contrast::text_contrast_min; /*G3*/
pub(in crate) use derive::Anchoring; /*G4*/
pub(in crate) use derive::ContrastCheck; /*G4*/
pub(in crate) use derive::PassMove; /*G4*/
pub(in crate) use derive::Ramps; /*G4*/
pub use derive::over; /*G4*/
pub(in crate) use explain::ColorOrigin; /*G5*/
pub(in crate) use explain::Explained; /*G5*/
pub(in crate) use explain::PairReport; /*G5*/
pub(in crate) use explain::SizeLayer; /*G5*/
pub(in crate) use explain::SizeOrigin; /*G5*/
pub use explain::explain; /*G5*/
pub(in crate) use explain::explain_sized; /*G5*/
pub(in crate) use id::APP_DEFAULT; /*G6*/
pub use id::AppId; /*G6*/
pub use id::IconPackId; /*G6*/
pub(in crate) use id::IdError; /*G6*/
pub use id::RESERVED_PREFIX; /*G6*/
pub use id::SUITE_DEFAULT; /*G6*/
pub use id::ThemeId; /*G6*/
pub(in crate) use identify::Identify; /*G7*/
pub use identify::identifiable_outline; /*G7*/
pub(in crate) use identify::visible_hover; /*G7*/
pub(in crate) use parts::BadgeColors; /*G8*/
pub(in crate) use parts::BadgeStyle; /*G8*/
pub(in crate) use parts::BadgeTone; /*G8*/
pub(in crate) use parts::BorderColors; /*G8*/
pub(in crate) use parts::ButtonColors; /*G8*/
pub(in crate) use parts::ButtonVariant; /*G8*/
pub use parts::BySize; /*G8*/
pub(in crate) use parts::CheckOffColors; /*G8*/
pub(in crate) use parts::CheckOnColors; /*G8*/
pub(in crate) use parts::CheckSwitchColors; /*G8*/
pub use parts::ControlSize; /*G8*/
pub(in crate) use parts::Dimmed; /*G8*/
pub(in crate) use parts::FieldPart; /*G8*/
pub(in crate) use parts::ItemColors; /*G8*/
pub use parts::LabelColor; /*G8*/
pub use parts::MenuTint; /*G8*/
pub use parts::State; /*G8*/
pub use parts::States; /*G8*/
pub(in crate) use parts::ThumbColors; /*G8*/
pub use ramp::Mode; /*G9*/
pub(in crate) use ramp::Ramp; /*G9*/
pub(in crate) use ramp::RampKind; /*G9*/
pub use resolve::Resolved; /*G10*/
pub use resolve::resolve; /*G10*/
pub use resolve::resolve_sized; /*G10*/
#[allow(dead_code, unused_imports)]/*K*/ pub(in crate) use scale::Duration; /*G11*/
pub(in crate) use scale::Easing; /*G11*/
pub use scale::Elevation; /*G11*/
pub use scale::Opacity; /*G11*/
pub(in crate) use scale::Radius; /*G11*/
pub(in crate) use scale::Space; /*G11*/
pub use scale::Stroke; /*G11*/
pub(in crate) use selection::AppChoice; /*G12*/
pub(in crate) use selection::AppDefaults; /*G12*/
pub use selection::ComponentSet; /*G12*/
pub use selection::ContrastChoice; /*G12*/
pub(in crate) use selection::Fallback; /*G12*/
pub use selection::ModeChoice; /*G12*/
pub use selection::MotionChoice; /*G12*/
pub(in crate) use selection::Selection; /*G12*/
pub(in crate) use selection::Shown; /*G12*/
pub(in crate) use selection::SuiteChoice; /*G12*/
pub use selection::SystemAppearance; /*G12*/
pub(in crate) use selection::ThemePair; /*G12*/
pub(in crate) use selection::resolve_selection; /*G12*/
pub use stateful::FlagMask; /*G13*/
pub use stateful::Flags; /*G13*/
pub use stateful::Mix; /*G13*/
pub use stateful::Resolve; /*G13*/
pub use stateful::StateMix; /*G13*/
pub use stateful::Stateful; /*G13*/
pub(in crate) use theme::AppOverrides; /*G14*/
pub use theme::Appearance; /*G14*/
pub use theme::Contrast; /*G14*/
pub(in crate) use theme::ContrastIntent; /*G14*/
pub(in crate) use theme::EdgeSeed; /*G14*/
pub use theme::GripSeed; /*G14*/
pub use theme::InterfaceFont; /*G14*/
pub(in crate) use theme::ModePins; /*G14*/
pub(in crate) use theme::ModeSeeds; /*G14*/
pub(in crate) use theme::PinLayer; /*G14*/
pub(in crate) use theme::Pins; /*G14*/
pub(in crate) use theme::RadiusOffset; /*G14*/
pub(in crate) use theme::SeedOverrides; /*G14*/
pub(in crate) use theme::Seeds; /*G14*/
pub use theme::ShapeSeed; /*G14*/
pub use theme::Size; /*G14*/
pub use theme::TextSize; /*G14*/
pub(in crate) use theme::TextSizeSteps; /*G14*/
pub use theme::ThemeDef; /*G14*/
pub use theme::Variants; /*G14*/
pub use token_group::GroupValues; /*G15*/
pub use token_group::TokenGroup; /*G15*/
pub(in crate) use tokens::AccentColors; /*G16*/
pub(in crate) use tokens::BarSizes; /*G16*/
pub(in crate) use tokens::CaptionColors; /*G16*/
pub use tokens::ColorToken; /*G16*/
pub use tokens::ColorTokens; /*G16*/
pub(in crate) use tokens::ControlColors; /*G16*/
pub(in crate) use tokens::ControlSizes; /*G16*/
pub(in crate) use tokens::DataColors; /*G16*/
pub(in crate) use tokens::DialogSizes; /*G16*/
pub(in crate) use tokens::DockColumnSizes; /*G16*/
pub use tokens::Edge; /*G16*/
pub(in crate) use tokens::EdgeColors; /*G16*/
pub(in crate) use tokens::ElevationTokens; /*G16*/
pub(in crate) use tokens::FloatSizes; /*G16*/
pub use tokens::FontSlot; /*G16*/
pub(in crate) use tokens::Gaps; /*G16*/
pub use tokens::GripMark; /*G16*/
pub use tokens::GripShape; /*G16*/
pub(in crate) use tokens::HandleSizes; /*G16*/
pub use tokens::HitSizes; /*G16*/
pub(in crate) use tokens::IconColors; /*G16*/
pub(in crate) use tokens::IconSizes; /*G16*/
pub(in crate) use tokens::Insets; /*G16*/
pub use tokens::KnobShape; /*G16*/
pub(in crate) use tokens::LengthSizes; /*G16*/
pub use tokens::LetterCase; /*G16*/
pub(in crate) use tokens::LineColors; /*G16*/
pub use tokens::Motion; /*G16*/
pub use tokens::MotionTokens; /*G16*/
pub(in crate) use tokens::OverlayColors; /*G16*/
pub(in crate) use tokens::Pads; /*G16*/
pub(in crate) use tokens::PaneSizes; /*G16*/
pub(in crate) use tokens::PlotSizes; /*G16*/
pub(in crate) use tokens::RadiusSet; /*G16*/
pub(in crate) use tokens::RailSizes; /*G16*/
pub(in crate) use tokens::RampSizes; /*G16*/
pub(in crate) use tokens::RowSizes; /*G16*/
pub(in crate) use tokens::ShapeTokens; /*G16*/
pub(in crate) use tokens::SizeTokens; /*G16*/
pub(in crate) use tokens::SpaceTokens; /*G16*/
pub(in crate) use tokens::StateColors; /*G16*/
pub(in crate) use tokens::Status; /*G16*/
pub(in crate) use tokens::StatusColors; /*G16*/
pub(in crate) use tokens::StatusKind; /*G16*/
pub(in crate) use tokens::StrokeTokens; /*G16*/
pub(in crate) use tokens::SurfaceColors; /*G16*/
pub(in crate) use tokens::TextColors; /*G16*/
pub(in crate) use tokens::ThumbSamples; /*G16*/
pub(in crate) use tokens::ThumbSizes; /*G16*/
pub use tokens::Tokens; /*G16*/
pub use tokens::TypeRole; /*G16*/
pub(in crate) use tokens::TypeStyle; /*G16*/
pub(in crate) use tokens::TypeTokens; /*G16*/
pub(in crate) use tokens::WellShape; /*G16*/
pub(in crate) use tokens::WindowSizes; /*G16*/
pub(in crate) use values::ColorSource;
pub use variant::CustomVariant; /*G17*/
pub use variant::Emphasis; /*G17*/
pub use variant::RadiusStep; /*G17*/
pub use variant::Variant; /*G17*/
pub use variant::VariantLook; /*G17*/

#[cfg(test)]
extern crate self as craft_theme;

#[cfg(test)]
#[path = "../tests/main.rs"]
mod integration;
