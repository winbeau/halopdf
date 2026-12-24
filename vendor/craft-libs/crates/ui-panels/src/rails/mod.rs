//! `ToolRail`, `FlyoutButton` and `ToolbarDrawer`.

mod words;

// The Edit Toolbar drawer.
pub(crate) mod drawer;

// The tool rail and its flyout button.
pub(crate) mod flyout;
pub(crate) mod tool;

pub use drawer::DrawerGroup; /*G30*/
pub use drawer::DrawerKind; /*G30*/
pub use drawer::ToolbarDrawer; /*G30*/
pub(in crate) use drawer::ToolbarEdit; /*G30*/
pub use drawer::apply_toolbar_edit; /*G30*/
pub use flyout::FlyoutButton;
pub(in crate) use tool::DropAt; /*G31*/
pub use tool::LastUsed; /*G31*/
pub use tool::RailTool; /*G31*/
pub use tool::SlotId; /*G31*/
pub use tool::ToolRail; /*G31*/
pub use tool::ToolSlot; /*G31*/
pub(in crate) use tool::shown_tool; /*G31*/
