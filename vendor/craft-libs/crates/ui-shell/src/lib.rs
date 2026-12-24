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
pub use craft_ui_panels::__private; /*G0*/
#[doc(hidden)]
pub use craft_ui_panels::__register_command_set; /*G0*/
#[doc(hidden)]
pub(in crate) use craft_ui_panels::__register_contract; /*G0*/
#[doc(hidden)]
pub(in crate) use craft_ui_panels::__register_pattern; /*G0*/
pub use craft_ui_panels::InstallError; /*G1*/
pub use craft_ui_panels::InstallSpec; /*G1*/
pub use craft_ui_panels::contract; /*G1*/
pub use craft_ui_panels::fonts; /*G1*/
pub use craft_ui_panels::install; /*G1*/
pub use craft_ui_panels::layout; /*G1*/
pub use craft_ui_panels::primitives; /*G1*/
pub use craft_ui_panels::runtime; /*G1*/
pub use craft_ui_panels::style; /*G1*/
pub use craft_ui_panels::words; /*G1*/
pub(in crate) use craft_ui_panels::bars; /*G2*/
pub use craft_ui_panels::buttons; /*G2*/
pub(in crate) use craft_ui_panels::choice; /*G2*/
pub use craft_ui_panels::display; /*G2*/
pub use craft_ui_panels::layout_components; /*G2*/
pub(in crate) use craft_ui_panels::menu; /*G2*/
pub use craft_ui_panels::notices; /*G2*/
pub(in crate) use craft_ui_panels::tabs; /*G2*/
pub(in crate) use craft_ui_panels::text; /*G2*/
pub use craft_ui_panels::dialog; /*G3*/
pub use craft_ui_panels::docking; /*G3*/
pub use craft_ui_panels::rails; /*G3*/
pub use craft_ui_panels::sections; /*G3*/

pub mod shell;

/// The fixture, the suite runner and the story helpers.
#[cfg(feature = "testing")]
pub mod testing {
    pub use craft_ui_panels::testing::*;

    #[cfg(feature = "suite")]
    crate::registry!();
}
