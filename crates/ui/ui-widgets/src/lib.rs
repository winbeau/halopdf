#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

//! The components of HaloPDF's interface library: buttons, choices, display, forms, lists, menus, notices, text fields, value
//! drags, pickers, tabs, tables, graphs and bars (layer 5).
//!
//! The root re-exports halopdf-ui-contract's modules, so components name them as `crate::runtime::…` and derive output
//! as `halopdf_ui::…`.
#![warn(missing_docs)]

// The derives' output names the crate as `halopdf_ui`, here as in every other crate.
extern crate self as halopdf_ui;

#[cfg(feature = "testing")]
pub use halopdf_ui_contract::registry;
#[doc(hidden)]
pub use halopdf_ui_contract::{__private, __register_command_set, __register_contract, __register_pattern};
pub use halopdf_ui_contract::{InstallError, InstallSpec, contract, fonts, install, layout, primitives, runtime, style, words};

pub mod bars;
pub mod buttons;
pub mod choice;
pub mod controls;
pub mod display;
pub mod edit;
pub mod form;
pub mod layout_components;
pub mod list;
pub mod menu;
pub mod notices;
pub mod pickers;
pub mod popover;
#[cfg(feature = "suite")]
#[doc(hidden)]
pub mod story_kit;
pub mod table;
pub mod tabs;
pub mod text;
pub mod tile_grid;
pub mod value_drag;

/// The fixture, the suite runner and the story helpers.
#[cfg(feature = "testing")]
pub mod testing {
    pub use halopdf_ui_contract::testing::*;

    #[cfg(feature = "suite")]
    crate::registry!();
}
