#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

//! The canvas of the craft UI library: `Canvas` with its tool host, tools, rulers and navigator, the canvas
//! controls, and the full-window dialogs that show a canvas (layers 5 and 6).
//!
//! The root re-exports craft-ui-panels' modules and the ones it re-exports; `dialog` adds the full-window family to
//! panels' dialogs.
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
pub use craft_ui_panels::__private; /*G34*/
#[doc(hidden)]
pub use craft_ui_panels::__register_command_set; /*G34*/
#[doc(hidden)]
pub(in crate) use craft_ui_panels::__register_contract; /*G34*/
#[doc(hidden)]
pub(in crate) use craft_ui_panels::__register_pattern; /*G34*/
pub use craft_ui_panels::InstallError; /*G35*/
pub use craft_ui_panels::InstallSpec; /*G35*/
pub use craft_ui_panels::contract; /*G35*/
pub use craft_ui_panels::fonts; /*G35*/
pub use craft_ui_panels::install; /*G35*/
pub use craft_ui_panels::layout; /*G35*/
pub use craft_ui_panels::primitives; /*G35*/
pub use craft_ui_panels::runtime; /*G35*/
pub use craft_ui_panels::style; /*G35*/
pub use craft_ui_panels::words; /*G35*/
pub use craft_ui_panels::bars; /*G36*/
pub use craft_ui_panels::buttons; /*G36*/
pub use craft_ui_panels::display; /*G36*/
pub(in crate) use craft_ui_panels::edit; /*G36*/
pub use craft_ui_panels::layout_components; /*G36*/
pub use craft_ui_panels::menu; /*G36*/
pub(in crate) use craft_ui_panels::popover; /*G36*/
pub(in crate) use craft_ui_panels::tabs; /*G36*/
pub use craft_ui_panels::text; /*G36*/
pub use craft_ui_panels::value_drag; /*G36*/
pub use craft_ui_panels::docking; /*G37*/
pub use craft_ui_panels::rails; /*G37*/
pub use craft_ui_panels::sections; /*G37*/

pub mod canvas;
pub mod canvas_controls;

/// Dialog shells and prompts, with the full-window dialog family that shows a canvas.
pub mod dialog {
    pub(in crate) use crate::canvas::full_window::FullWindowDialog;
    pub(in crate) use crate::canvas::full_window_parts::FullWindowCanvas; /*G38*/
pub(in crate) use crate::canvas::full_window_parts::FullWindowView; /*G38*/
pub(in crate) use crate::canvas::full_window_parts::RasterOverlay; /*G38*/
    pub use craft_ui_panels::dialog::*;
}

/// The fixture, the suite runner and the story helpers, with the canvas helpers: `ToolFixture`, the live tool story
/// host (`tool_story`) and `canvas_story`.
#[cfg(feature = "testing")]
pub mod testing {
    pub(in crate) use crate::canvas::testing::canvas_story; /*G39*/
pub(in crate) use crate::canvas::testing::tool_fixture; /*G39*/
pub use crate::canvas::testing::tool_fixture::ToolFixture; /*G39*/
pub(in crate) use crate::canvas::testing::tool_story::StoryHost; /*G39*/
pub(in crate) use crate::canvas::testing::tool_story::ToolScript; /*G39*/
pub(in crate) use crate::canvas::testing::tool_story::ToolStory; /*G39*/
pub(in crate) use crate::canvas::testing::tool_story::tool_story; /*G39*/
    pub use craft_ui_panels::testing::*;

    #[cfg(feature = "suite")]
    crate::registry!();
}
