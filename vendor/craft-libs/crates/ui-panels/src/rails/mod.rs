//! `ToolRail`, `FlyoutButton` and `ToolbarDrawer`.

mod words;

// The Edit Toolbar drawer.
pub(crate) mod drawer;

// The tool rail and its flyout button.
pub(crate) mod flyout;
pub(crate) mod tool;

pub use drawer::{DrawerGroup, DrawerKind, ToolbarDrawer, ToolbarEdit, apply_toolbar_edit};
pub use flyout::FlyoutButton;
pub use tool::{DropAt, LastUsed, RailTool, SlotId, ToolRail, ToolSlot, shown_tool};
