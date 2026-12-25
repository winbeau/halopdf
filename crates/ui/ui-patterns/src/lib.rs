#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

//! The patterns of HaloPDF's interface library: ready-made dialogs, presets, preferences, dock areas and panels (layer 6).
//!
//! The root re-exports halopdf-ui-panels' modules and the ones it re-exports.
#![warn(missing_docs)]

// The derives' output names the crate as `halopdf_ui`, here as in every other crate.
extern crate self as halopdf_ui;

#[doc(hidden)]
pub use halopdf_ui_panels::canvas_data;
#[cfg(feature = "testing")]
pub use halopdf_ui_panels::registry;
#[cfg(feature = "suite")]
#[doc(hidden)]
pub use halopdf_ui_panels::story_kit;
#[doc(hidden)]
pub use halopdf_ui_panels::{__private, __register_command_set, __register_contract, __register_pattern};
pub use halopdf_ui_panels::{InstallError, InstallSpec, contract, fonts, install, layout, primitives, runtime, style, words};
pub use halopdf_ui_panels::{
    bars, buttons, choice, display, form, layout_components, list, menu, notices, pickers, popover, table, tabs, text, tile_grid, value_drag,
};
pub use halopdf_ui_panels::{dialog, docking, rails, sections};

pub mod patterns;

/// The fixture, the suite runner and the story helpers.
#[cfg(feature = "testing")]
pub mod testing {
    pub use halopdf_ui_panels::testing::*;

    #[cfg(feature = "suite")]
    crate::registry!();
}
