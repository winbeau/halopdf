#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

//! The panels of the craft UI library: sections, dialogs, docking and rails (layer 5), and the canvas data that
//! patterns read without the canvas.
//!
//! The root re-exports craft-ui-widgets' modules and the ones it re-exports.
#![warn(missing_docs)]

// The derives' output names the crate as `craft_ui`, here as in every other crate.
extern crate self as craft_ui;

#[cfg(feature = "testing")]
pub use craft_ui_widgets::registry;
#[cfg(feature = "suite")]
#[doc(hidden)]
pub use craft_ui_widgets::story_kit;
#[doc(hidden)]
pub use craft_ui_widgets::__private; /*G27*/
#[doc(hidden)]
pub use craft_ui_widgets::__register_command_set; /*G27*/
#[doc(hidden)]
pub use craft_ui_widgets::__register_contract; /*G27*/
#[doc(hidden)]
pub use craft_ui_widgets::__register_pattern; /*G27*/
pub use craft_ui_widgets::InstallError; /*G28*/
pub use craft_ui_widgets::InstallSpec; /*G28*/
pub use craft_ui_widgets::contract; /*G28*/
pub use craft_ui_widgets::fonts; /*G28*/
pub use craft_ui_widgets::install; /*G28*/
pub use craft_ui_widgets::layout; /*G28*/
pub use craft_ui_widgets::primitives; /*G28*/
pub use craft_ui_widgets::runtime; /*G28*/
pub use craft_ui_widgets::style; /*G28*/
pub use craft_ui_widgets::words; /*G28*/
pub use craft_ui_widgets::bars; /*G29*/
pub use craft_ui_widgets::buttons; /*G29*/
pub use craft_ui_widgets::choice; /*G29*/
pub use craft_ui_widgets::controls; /*G29*/
pub use craft_ui_widgets::display; /*G29*/
pub use craft_ui_widgets::edit; /*G29*/
pub use craft_ui_widgets::form; /*G29*/
pub use craft_ui_widgets::graph; /*G29*/
pub use craft_ui_widgets::layout_components; /*G29*/
pub use craft_ui_widgets::list; /*G29*/
pub use craft_ui_widgets::menu; /*G29*/
pub use craft_ui_widgets::notices; /*G29*/
pub use craft_ui_widgets::pickers; /*G29*/
pub use craft_ui_widgets::popover; /*G29*/
pub use craft_ui_widgets::table; /*G29*/
pub use craft_ui_widgets::tabs; /*G29*/
pub use craft_ui_widgets::text; /*G29*/
pub use craft_ui_widgets::tile_grid; /*G29*/
pub use craft_ui_widgets::value_drag; /*G29*/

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
    pub use craft_ui_widgets::testing::*;

    pub mod internals {
        //! Crate-private logic the trials check without a frame.
        pub use crate::testing_internals::*;
    }

    #[cfg(feature = "suite")]
    crate::registry!();
}
