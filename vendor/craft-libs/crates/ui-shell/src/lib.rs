#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

//! The shell of the craft UI library: `AppShell`, the title bar and the eframe entry point (layer 7).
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
pub use craft_ui_panels::__private; /*G16*/
#[doc(hidden)]
pub(in crate) use craft_ui_panels::__register_command_set; /*G16*/
#[doc(hidden)]
pub(in crate) use craft_ui_panels::__register_contract; /*G16*/
#[doc(hidden)]
pub(in crate) use craft_ui_panels::__register_pattern; /*G16*/
pub use craft_ui_panels::InstallError; /*G17*/
pub use craft_ui_panels::InstallSpec; /*G17*/
pub use craft_ui_panels::contract; /*G17*/
pub use craft_ui_panels::fonts; /*G17*/
pub use craft_ui_panels::install; /*G17*/
pub use craft_ui_panels::layout; /*G17*/
pub use craft_ui_panels::primitives; /*G17*/
pub use craft_ui_panels::runtime; /*G17*/
pub use craft_ui_panels::style; /*G17*/
pub use craft_ui_panels::words; /*G17*/
pub(in crate) use craft_ui_panels::bars; /*G18*/
pub(in crate) use craft_ui_panels::buttons; /*G18*/
pub(in crate) use craft_ui_panels::choice; /*G18*/
pub(in crate) use craft_ui_panels::controls; /*G18*/
pub(in crate) use craft_ui_panels::display; /*G18*/
pub(in crate) use craft_ui_panels::edit; /*G18*/
pub(in crate) use craft_ui_panels::form; /*G18*/
pub(in crate) use craft_ui_panels::graph; /*G18*/
pub(in crate) use craft_ui_panels::layout_components; /*G18*/
pub(in crate) use craft_ui_panels::list; /*G18*/
pub(in crate) use craft_ui_panels::menu; /*G18*/
pub(in crate) use craft_ui_panels::notices; /*G18*/
pub(in crate) use craft_ui_panels::pickers; /*G18*/
pub(in crate) use craft_ui_panels::popover; /*G18*/
pub(in crate) use craft_ui_panels::table; /*G18*/
pub(in crate) use craft_ui_panels::tabs; /*G18*/
pub(in crate) use craft_ui_panels::text; /*G18*/
pub(in crate) use craft_ui_panels::tile_grid; /*G18*/
pub(in crate) use craft_ui_panels::value_drag; /*G18*/
pub use craft_ui_panels::dialog; /*G19*/
pub use craft_ui_panels::docking; /*G19*/
pub use craft_ui_panels::rails; /*G19*/
pub use craft_ui_panels::sections; /*G19*/

pub(in crate) mod shell;

/// The fixture, the suite runner and the story helpers.
#[cfg(feature = "testing")]
pub mod testing {
    pub use craft_ui_panels::testing::*;

    #[cfg(feature = "suite")]
    crate::registry!();
}
