#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

//! The panels of HaloPDF's interface library: sections, dialogs, docking and rails (layer 5), and the canvas data that
//! patterns read without the canvas.
//!
//! The root re-exports halopdf-ui-widgets' modules and the ones it re-exports.
#![warn(missing_docs)]

// The derives' output names the crate as `halopdf_ui`, here as in every other crate.
extern crate self as halopdf_ui;

#[cfg(feature = "testing")]
pub use halopdf_ui_widgets::registry;
#[cfg(feature = "suite")]
#[doc(hidden)]
pub use halopdf_ui_widgets::story_kit;
#[doc(hidden)]
pub use halopdf_ui_widgets::{__private, __register_command_set, __register_contract, __register_pattern};
pub use halopdf_ui_widgets::{InstallError, InstallSpec, contract, fonts, install, layout, primitives, runtime, style, words};
pub use halopdf_ui_widgets::{
    bars, buttons, choice, controls, display, edit, form, layout_components, list, menu, notices, pickers, popover, table, tabs, text, tile_grid,
    value_drag,
};

#[doc(hidden)]
pub mod canvas_data;
mod collapse;
pub mod dialog;
pub mod docking;
pub mod rails;
pub mod sections;
#[cfg(feature = "testing")]
mod testing_internals;

/// The fixture, the suite runner and the story helpers, with `internals`: crate-private logic the trials check
/// without a frame.
#[cfg(feature = "testing")]
pub mod testing {
    pub use halopdf_ui_widgets::testing::*;

    pub mod internals {
        //! Crate-private logic the trials check without a frame.
        pub use crate::testing_internals::*;
    }

    #[cfg(feature = "suite")]
    crate::registry!();
}
