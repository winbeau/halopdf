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

pub(in crate) use cache::Accepted; /*G81*/
pub(in crate) use cache::accepted_variant; /*G81*/
pub use craft_behavior::ControlMetrics; /*G82*/
pub use craft_behavior::Insets; /*G82*/
pub use craft_behavior::Metrics; /*G82*/
#[doc(hidden)]
pub use craft_theme::GroupValues;
pub use craft_theme::LetterCase;
pub use craft_theme::FlagMask; /*G83*/
pub use craft_theme::Flags; /*G83*/
pub use craft_theme::Mix; /*G83*/
pub use craft_theme::Resolve; /*G83*/
pub use craft_theme::State; /*G83*/
pub use craft_theme::StateMix; /*G83*/
pub use craft_theme::Stateful; /*G83*/
pub use craft_theme::States; /*G83*/
pub use craft_theme::TokenGroup; /*G83*/
pub use craft_theme::Tokens; /*G83*/
pub use craft_theme::TypeRole; /*G83*/
pub use craft_theme::Variant; /*G83*/
pub use craft_ui_macros::ComponentStyle; /*G84*/
pub(in crate) use craft_ui_macros::TokenGroup; /*G84*/
pub(crate) use cx::control_metrics;
pub use cx::GlyphRole; /*G85*/
pub use cx::StyleCx; /*G85*/
pub use cx::VariantParts; /*G85*/
pub(in crate) use key::EnvKey; /*G86*/
pub use key::Ink; /*G86*/
pub use key::StyleKey; /*G86*/
pub(crate) use look::StyleView;
pub use look::ComponentStyle; /*G87*/
pub use look::Corners; /*G87*/
pub use look::DataColor; /*G87*/
pub use look::FocusLook; /*G87*/
pub use look::IconLook; /*G87*/
pub use look::StyleColor; /*G87*/
pub use look::SurfaceKind; /*G87*/
pub use look::SurfaceLook; /*G87*/
pub use look::TextLook; /*G87*/
pub use look::TrackLook; /*G87*/
pub(in crate) use paint::AutoScrollMarkLook; /*G88*/
pub use paint::HandleLook; /*G88*/
pub use paint::MarkerLook; /*G88*/
pub(in crate) use paint::ResetMarkLook; /*G88*/
pub(in crate) use paint::ResizeLineLook; /*G88*/
pub use paint::RuleKind; /*G88*/
pub use paint::RuleLook; /*G88*/
pub use paint::RuleWidth; /*G88*/
pub use paint::ScrollBarKind; /*G88*/
pub use paint::ScrollBarLook; /*G88*/
pub use paint::resize_line_look; /*G88*/
pub(crate) use paint::{auto_scroll_mark_look, min_thumb, scroll_bar_look};
pub(in crate) use replacements::DuplicateStyle; /*G89*/
pub(in crate) use replacements::StyleReplacements; /*G89*/
pub use span::Span;
pub use state::StateSet;
pub(in crate) use surface::BandFill; /*G90*/
pub use surface::SurfaceEdge; /*G90*/
pub use surface::SurfaceStyle; /*G90*/
pub use surround::SurroundLook;
#[allow(dead_code, unused_imports)]/*K*/ #[allow(dead_code, unused_imports)]/*K*/ #[allow(dead_code, unused_imports)]/*K*/ pub use tokens::UiTokens;
pub(crate) use tokens::log_once;

#[doc(hidden)]
pub use cache::resolve_style;
#[doc(hidden)]
pub use paint::color as rgba_color;
#[doc(hidden)]
pub use paint::ink_color;
pub(crate) use paint::{rule_look, scrim_color, state_layer_look};
pub(crate) use surface::{band_color, surface_style};
