//! `ToolRail`, `FlyoutButton` and `ToolbarDrawer`.

mod words;

// The Edit Toolbar drawer.
pub(crate) mod drawer;

// The tool rail and its flyout button.
pub(crate) mod flyout;
pub(crate) mod tool;

pub use drawer::DrawerGroup; /*G50*/
pub use drawer::DrawerKind; /*G50*/
pub use drawer::ToolbarDrawer; /*G50*/
pub(in crate) use drawer::ToolbarDrawerOutput; /*G50*/
pub use drawer::ToolbarEdit; /*G50*/
pub use drawer::apply_toolbar_edit; /*G50*/
pub(in crate) use drawer::drop_edit; /*G50*/
pub use flyout::FlyoutButton; /*G51*/
pub(in crate) use flyout::FlyoutButtonStyle; /*G51*/
pub(in crate) use flyout::FlyoutOutput; /*G51*/
pub(in crate) use flyout::SlotEdit; /*G51*/
pub use tool::DropAt; /*G52*/
pub use tool::LastUsed; /*G52*/
pub(in crate) use tool::RailFooter; /*G52*/
pub use tool::RailTool; /*G52*/
pub use tool::SlotId; /*G52*/
pub(in crate) use tool::ToolDrag; /*G52*/
pub(in crate) use tool::ToolDropped; /*G52*/
pub use tool::ToolRail; /*G52*/
pub(in crate) use tool::ToolRailOutput; /*G52*/
pub(in crate) use tool::ToolRailStyle; /*G52*/
pub use tool::ToolSlot; /*G52*/
pub(in crate) use tool::drop_in_slot; /*G52*/
pub(in crate) use tool::remembered; /*G52*/
pub use tool::shown_tool; /*G52*/
pub(in crate) use tool::visible_slots; /*G52*/
pub(in crate) use words::RailWords;
