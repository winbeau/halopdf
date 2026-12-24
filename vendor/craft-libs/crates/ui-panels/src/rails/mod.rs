//! `ToolRail`, `FlyoutButton` and `ToolbarDrawer`.

mod words;

// The Edit Toolbar drawer.
pub(crate) mod drawer;

// The tool rail and its flyout button.
pub(crate) mod flyout;
pub(crate) mod tool;

pub(in crate) use drawer::DrawerGroup; /*G50*/
pub(in crate) use drawer::DrawerKind; /*G50*/
pub(in crate) use drawer::ToolbarDrawer; /*G50*/
 /*G50*/
 /*G50*/
pub(in crate) use drawer::apply_toolbar_edit; /*G50*/
 /*G50*/
pub use flyout::FlyoutButton; /*G51*/
 /*G51*/
 /*G51*/
 /*G51*/
pub(in crate) use tool::DropAt; /*G52*/
pub(in crate) use tool::LastUsed; /*G52*/
 /*G52*/
pub use tool::RailTool; /*G52*/
pub(in crate) use tool::SlotId; /*G52*/
 /*G52*/
 /*G52*/
pub(in crate) use tool::ToolRail; /*G52*/
 /*G52*/
 /*G52*/
pub(in crate) use tool::ToolSlot; /*G52*/
 /*G52*/
pub(in crate) use tool::remembered; /*G52*/
 /*G52*/
 /*G52*/
