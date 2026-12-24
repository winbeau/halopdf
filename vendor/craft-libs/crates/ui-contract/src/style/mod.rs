//! The style layer: the state set and its resolver, style parts and `ComponentStyle`, tokens (`UiTokens`,
//! `StyleCx`), the token-group cache and the style cache.

pub(crate) mod cache;
pub(crate) mod cx;
mod key;
mod look;
mod paint;
mod replacements;
mod span;
mod state;
mod surface;
mod surround;
pub(crate) mod text_measure;
mod tokens;

pub use cache::accepted_variant;
pub use craft_behavior::ControlMetrics; /*G98*/
pub use craft_behavior::Insets; /*G98*/
pub use craft_behavior::Metrics; /*G98*/
#[doc(hidden)]
pub use craft_theme::GroupValues;
pub use craft_theme::LetterCase;
pub use craft_theme::FlagMask; /*G99*/
pub use craft_theme::Flags; /*G99*/
pub use craft_theme::Mix; /*G99*/
pub use craft_theme::Resolve; /*G99*/
pub use craft_theme::State; /*G99*/
pub use craft_theme::StateMix; /*G99*/
pub use craft_theme::Stateful; /*G99*/
pub use craft_theme::States; /*G99*/
pub use craft_theme::TokenGroup; /*G99*/
pub use craft_theme::Tokens; /*G99*/
pub use craft_theme::TypeRole; /*G99*/
pub use craft_theme::Variant; /*G99*/
pub use craft_ui_macros::ComponentStyle;
pub(crate) use cx::control_metrics;
pub use cx::GlyphRole; /*G100*/
pub use cx::StyleCx; /*G100*/
pub use cx::VariantParts; /*G100*/
pub use key::EnvKey; /*G101*/
pub use key::Ink; /*G101*/
pub use key::StyleKey; /*G101*/
pub(crate) use look::StyleView;
pub use look::ComponentStyle; /*G102*/
pub use look::Corners; /*G102*/
pub use look::DataColor; /*G102*/
pub use look::FocusLook; /*G102*/
pub use look::IconLook; /*G102*/
pub use look::StyleColor; /*G102*/
pub use look::SurfaceKind; /*G102*/
pub use look::SurfaceLook; /*G102*/
pub use look::TextLook; /*G102*/
pub use look::TrackLook; /*G102*/
pub use paint::AutoScrollMarkLook; /*G103*/
pub use paint::HandleLook; /*G103*/
pub use paint::MarkerLook; /*G103*/
pub use paint::ResetMarkLook; /*G103*/
pub use paint::ResizeLineLook; /*G103*/
pub use paint::RuleKind; /*G103*/
pub use paint::RuleLook; /*G103*/
pub use paint::RuleWidth; /*G103*/
pub use paint::ScrollBarKind; /*G103*/
pub use paint::ScrollBarLook; /*G103*/
pub use paint::resize_line_look; /*G103*/
pub(crate) use paint::{auto_scroll_mark_look, min_thumb, scroll_bar_look};
pub use replacements::DuplicateStyle; /*G104*/
pub use replacements::StyleReplacements; /*G104*/
pub use span::Span;
pub use state::StateSet;
pub use surface::BandFill; /*G105*/
pub use surface::SurfaceEdge; /*G105*/
pub use surface::SurfaceStyle; /*G105*/
pub use surround::SurroundLook;
#[allow(dead_code, unused_imports)]/*K*/ pub use tokens::UiTokens;
pub(crate) use tokens::log_once;

#[doc(hidden)]
pub use cache::resolve_style;
#[doc(hidden)]
pub use paint::color as rgba_color;
#[doc(hidden)]
pub use paint::ink_color;
pub(crate) use paint::{rule_look, scrim_color, state_layer_look};
pub(crate) use surface::{band_color, surface_style};
