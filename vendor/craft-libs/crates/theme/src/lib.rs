#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
//! The Craft design system's theme model: primitives (sRGB and OKLCH colour, WCAG contrast,
//! 12-step colour ramps, fixed scales), the semantic layer built on them (themes as seeds and
//! pins, derivation with a contrast pass, Size presets, type roles and [`resolve`]), the user's selection with its resolution
//! ([`resolve_selection`]), and
//! [`explain`], which reports how each colour got its value and every contrast pair measured.
//!
//! Pure data and functions: no egui, no I/O, no threads. Theme files on disk, the suite folder
//! and change watching belong to `craft-theme-store`; `craft_ui::theme` turns tokens into egui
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
pub(in crate) mod color;
mod color_model;
pub(in crate) mod contrast;
mod derive;
pub(in crate) mod dump;
pub(in crate) mod edit;
mod explain;
pub(in crate) mod format;
mod id;
mod identify;
mod parts;
pub(in crate) mod ramp;
pub(in crate) mod report;
mod resolve;
pub(in crate) mod scale;
pub(in crate) mod selection;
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
 /*G0*/
 /*G0*/
pub use builtins::builtins;
pub use color::Hsb; /*G1*/
pub(in crate) use color::Lab; /*G1*/
pub(in crate) use color::Oklab; /*G1*/
 /*G1*/
pub use color::Rgba; /*G1*/
pub use color::Srgba; /*G1*/
pub(in crate) use color_model::Channel; /*G2*/
pub(in crate) use color_model::ColorModel; /*G2*/
pub(in crate) use color_model::DefaultOn; /*G2*/
pub(in crate) use color_model::HsbModel; /*G2*/
pub(in crate) use color_model::LabModel; /*G2*/
pub(in crate) use color_model::MAX_CHANNELS; /*G2*/
pub(in crate) use color_model::ModelValues; /*G2*/
pub(in crate) use color_model::OklchModel; /*G2*/
pub(in crate) use color_model::RgbModel; /*G2*/
pub(in crate) use color_model::builtin_models; /*G2*/
 /*G2*/
pub use contrast::contrast_ratio; /*G3*/
pub use contrast::ensure_contrast; /*G3*/
 /*G3*/
pub use contrast::text_contrast_min; /*G3*/
 /*G4*/
pub(in crate) use derive::ContrastCheck; /*G4*/
 /*G4*/
 /*G4*/
pub use derive::over; /*G4*/
 /*G5*/
 /*G5*/
 /*G5*/
 /*G5*/
 /*G5*/
pub(in crate) use explain::explain; /*G5*/
 /*G5*/
 /*G6*/
pub use id::AppId; /*G6*/
pub use id::IconPackId; /*G6*/
pub(in crate) use id::IdError; /*G6*/
pub use id::RESERVED_PREFIX; /*G6*/
pub use id::SUITE_DEFAULT; /*G6*/
pub use id::ThemeId; /*G6*/
 /*G7*/
pub use identify::identifiable_outline; /*G7*/
 /*G7*/
 /*G8*/
pub(in crate) use parts::BadgeStyle; /*G8*/
pub(in crate) use parts::BadgeTone; /*G8*/
 /*G8*/
 /*G8*/
 /*G8*/
pub use parts::BySize; /*G8*/
 /*G8*/
 /*G8*/
 /*G8*/
pub use parts::ControlSize; /*G8*/
pub(in crate) use parts::Dimmed; /*G8*/
 /*G8*/
 /*G8*/
pub use parts::LabelColor; /*G8*/
pub use parts::MenuTint; /*G8*/
pub use parts::State; /*G8*/
pub use parts::States; /*G8*/
 /*G8*/
pub use ramp::Mode; /*G9*/
 /*G9*/
 /*G9*/
pub(in crate) use resolve::Resolved; /*G10*/
pub use resolve::resolve; /*G10*/
pub use resolve::resolve_sized; /*G10*/
#[allow(dead_code, unused_imports)]/*K*/ pub(in crate) use scale::Duration; /*G11*/
 /*G11*/
pub use scale::Elevation; /*G11*/
pub use scale::Opacity; /*G11*/
pub(in crate) use scale::Radius; /*G11*/
pub(in crate) use scale::Space; /*G11*/
pub use scale::Stroke; /*G11*/
 /*G12*/
 /*G12*/
pub use selection::ComponentSet; /*G12*/
pub use selection::ContrastChoice; /*G12*/
pub(in crate) use selection::Fallback; /*G12*/
pub use selection::ModeChoice; /*G12*/
pub use selection::MotionChoice; /*G12*/
pub(in crate) use selection::Selection; /*G12*/
pub(in crate) use selection::Shown; /*G12*/
 /*G12*/
pub use selection::SystemAppearance; /*G12*/
 /*G12*/
 /*G12*/
pub use stateful::FlagMask; /*G13*/
pub use stateful::Flags; /*G13*/
pub use stateful::Mix; /*G13*/
pub use stateful::Resolve; /*G13*/
pub use stateful::StateMix; /*G13*/
pub use stateful::Stateful; /*G13*/
 /*G14*/
pub use theme::Appearance; /*G14*/
pub use theme::Contrast; /*G14*/
 /*G14*/
 /*G14*/
 /*G14*/
pub use theme::InterfaceFont; /*G14*/
 /*G14*/
 /*G14*/
 /*G14*/
 /*G14*/
 /*G14*/
 /*G14*/
 /*G14*/
 /*G14*/
pub use theme::Size; /*G14*/
pub use theme::TextSize; /*G14*/
 /*G14*/
pub use theme::ThemeDef; /*G14*/
pub use theme::Variants; /*G14*/
pub use token_group::GroupValues; /*G15*/
pub use token_group::TokenGroup; /*G15*/
 /*G16*/
 /*G16*/
 /*G16*/
pub(in crate) use tokens::ColorToken; /*G16*/
pub use tokens::ColorTokens; /*G16*/
 /*G16*/
 /*G16*/
 /*G16*/
 /*G16*/
 /*G16*/
pub use tokens::Edge; /*G16*/
 /*G16*/
 /*G16*/
 /*G16*/
pub use tokens::FontSlot; /*G16*/
 /*G16*/
pub use tokens::GripMark; /*G16*/
pub use tokens::GripShape; /*G16*/
 /*G16*/
pub use tokens::HitSizes; /*G16*/
 /*G16*/
 /*G16*/
pub(in crate) use tokens::Insets; /*G16*/
pub use tokens::KnobShape; /*G16*/
 /*G16*/
pub use tokens::LetterCase; /*G16*/
 /*G16*/
pub use tokens::Motion; /*G16*/
pub use tokens::MotionTokens; /*G16*/
 /*G16*/
 /*G16*/
 /*G16*/
 /*G16*/
 /*G16*/
 /*G16*/
 /*G16*/
 /*G16*/
 /*G16*/
 /*G16*/
 /*G16*/
 /*G16*/
pub(in crate) use tokens::Status; /*G16*/
 /*G16*/
 /*G16*/
 /*G16*/
 /*G16*/
 /*G16*/
 /*G16*/
 /*G16*/
pub use tokens::Tokens; /*G16*/
pub use tokens::TypeRole; /*G16*/
 /*G16*/
 /*G16*/
 /*G16*/
 /*G16*/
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
