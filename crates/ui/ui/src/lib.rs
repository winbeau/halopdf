#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

//! HaloPDF's interface library: runtime, style, fonts, primitives, the component contract, layout, components, patterns and
//! the shell (layers 2 to 7).
//!
//! The library is built as crates along its layers: halopdf-ui-contract (runtime to contract, and the test kit),
//! halopdf-ui-widgets, halopdf-ui-panels, then halopdf-ui-canvas, halopdf-ui-patterns and halopdf-ui-shell side by side. This
//! crate re-exports all of them under one root, so every `halopdf_ui::…` path names the same item as in the crate that
//! defines it.
#![warn(missing_docs)]

extern crate self as halopdf_ui;

pub use halopdf_ui_canvas::{canvas, canvas_controls, dialog};
#[cfg(feature = "testing")]
pub use halopdf_ui_contract::registry;
#[doc(hidden)]
pub use halopdf_ui_contract::{__private, __register_command_set, __register_contract, __register_pattern};
pub use halopdf_ui_contract::{InstallError, InstallSpec, contract, fonts, install, layout, primitives, runtime, style, words};
pub use halopdf_ui_panels::{docking, rails, sections};
pub use halopdf_ui_shell::shell;
pub use halopdf_ui_widgets::{
    bars, buttons, choice, controls, display, edit, form, layout_components, list, menu, notices, pickers, popover, table, tabs, text, tile_grid,
    value_drag,
};

/// `Inspector`, `CommandPalette`, `PreferencesWindow`, `DockArea`, `DockPanels`, `PanelSpec`,
/// `NavigatorPanel` and the other patterns.
pub mod patterns {
    pub use halopdf_ui_patterns::patterns::*;

    /// Canvas panel patterns: `NavigatorPanel`.
    pub mod canvas {
        pub use halopdf_ui_canvas::canvas::navigator_panel::{NavigatorPanel, NavigatorPanelOutput};
    }
}

/// The fixture, the suite runner and the story helpers of every crate of the library.
#[cfg(feature = "testing")]
pub mod testing {
    pub use halopdf_ui_canvas::testing::*;

    #[cfg(feature = "suite")]
    crate::registry!();

    /// The framework crates whose suite items form the library.
    #[cfg(feature = "suite")]
    const LIBRARY: [fn(&mut Registry); 7] = [
        register,
        halopdf_ui_contract::testing::register,
        halopdf_ui_widgets::testing::register,
        halopdf_ui_panels::testing::register,
        halopdf_ui_canvas::testing::register,
        halopdf_ui_patterns::testing::register,
        halopdf_ui_shell::testing::register,
    ];

    /// Adds the framework library crates to a registry.
    #[cfg(feature = "suite")]
    pub fn register_library(registry: &mut Registry) {
        for register in LIBRARY {
            register(registry);
        }
    }

    /// The suite items declared by the framework library crates.
    #[cfg(feature = "suite")]
    pub fn library_registrations() -> Registry {
        Registry::of(&LIBRARY)
    }
}
