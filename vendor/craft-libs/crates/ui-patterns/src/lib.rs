#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

//! The patterns of the craft UI library: ready-made dialogs, presets, preferences, dock areas and panels (layer 6).
//!
//! The root re-exports craft-ui-panels' modules and the ones it re-exports.
#![warn(missing_docs)]

// The derives' output names the crate as `craft_ui`, here as in every other crate.
extern crate self as craft_ui;

#[doc(hidden)]
pub use craft_ui_panels::canvas_data;
#[cfg(feature = "testing")]
pub use craft_ui_panels::registry;
#[cfg(feature = "suite")]
#[doc(hidden)]
pub use craft_ui_panels::story_kit;
#[doc(hidden)]
pub use craft_ui_panels::__private; /*G62*/
#[doc(hidden)]
pub(in crate) use craft_ui_panels::__register_command_set; /*G62*/
#[doc(hidden)]
pub(in crate) use craft_ui_panels::__register_contract; /*G62*/
#[doc(hidden)]
pub(in crate) use craft_ui_panels::__register_pattern; /*G62*/
pub use craft_ui_panels::InstallError; /*G63*/
pub use craft_ui_panels::InstallSpec; /*G63*/
pub use craft_ui_panels::contract; /*G63*/
pub use craft_ui_panels::fonts; /*G63*/
pub use craft_ui_panels::install; /*G63*/
pub use craft_ui_panels::layout; /*G63*/
pub use craft_ui_panels::primitives; /*G63*/
pub use craft_ui_panels::runtime; /*G63*/
pub use craft_ui_panels::style; /*G63*/
pub use craft_ui_panels::words; /*G63*/
pub(in crate) use craft_ui_panels::bars; /*G64*/
pub(in crate) use craft_ui_panels::buttons; /*G64*/
pub(in crate) use craft_ui_panels::choice; /*G64*/
pub(in crate) use craft_ui_panels::controls; /*G64*/
pub(in crate) use craft_ui_panels::display; /*G64*/
pub(in crate) use craft_ui_panels::edit; /*G64*/
pub(in crate) use craft_ui_panels::form; /*G64*/
pub(in crate) use craft_ui_panels::graph; /*G64*/
pub(in crate) use craft_ui_panels::layout_components; /*G64*/
pub(in crate) use craft_ui_panels::list; /*G64*/
pub(in crate) use craft_ui_panels::menu; /*G64*/
pub(in crate) use craft_ui_panels::notices; /*G64*/
pub(in crate) use craft_ui_panels::pickers; /*G64*/
pub(in crate) use craft_ui_panels::popover; /*G64*/
pub(in crate) use craft_ui_panels::table; /*G64*/
pub(in crate) use craft_ui_panels::tabs; /*G64*/
pub(in crate) use craft_ui_panels::text; /*G64*/
pub(in crate) use craft_ui_panels::tile_grid; /*G64*/
pub(in crate) use craft_ui_panels::value_drag; /*G64*/
pub use craft_ui_panels::dialog; /*G65*/
pub use craft_ui_panels::docking; /*G65*/
pub use craft_ui_panels::rails; /*G65*/
pub use craft_ui_panels::sections; /*G65*/

pub(in crate) mod patterns;

/// The fixture, the suite runner and the story helpers.
#[cfg(feature = "testing")]
pub mod testing {
    pub use craft_ui_panels::testing::*;

    #[cfg(feature = "suite")]
    crate::registry!();
}
