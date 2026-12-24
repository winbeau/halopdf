//! Menu presets with `MenuItem` rows, menu-bar keys and mnemonics.

pub mod bar;
pub(crate) mod edit;
pub(crate) mod icon_row;
pub(crate) mod item;
#[doc(hidden)]
pub mod level;
pub(crate) mod panel;
pub(crate) mod popup;
pub mod search;
#[cfg(feature = "suite")]
pub(crate) mod stories;
mod words;

pub use bar::MenuBar; /*G59*/
pub(in crate) use bar::MenuBarOutput; /*G59*/
pub(in crate) use bar::MenuBarStyle; /*G59*/
pub use bar::MenuHelp; /*G59*/
pub use bar::MenuTitle; /*G59*/
pub(crate) use edit::text_menu;
pub(in crate) use edit::EditMenu; /*G60*/
pub(in crate) use edit::EditMenuOutput; /*G60*/
pub use icon_row::MenuIcon; /*G61*/
pub use icon_row::MenuIconRow; /*G61*/
pub(in crate) use icon_row::MenuIconRowOutput; /*G61*/
pub use item::MenuItem; /*G62*/
pub use item::MenuItemOutput; /*G62*/
pub(in crate) use item::MenuItemStyle; /*G62*/
pub(in crate) use item::MenuSamplePaint; /*G62*/
pub(in crate) use item::MenuShortcut; /*G62*/
pub use panel::GroupItem; /*G63*/
pub use panel::PanelMenu; /*G63*/
pub(in crate) use panel::PanelMenuOutput; /*G63*/
pub use panel::PanelRow; /*G63*/
#[doc(hidden)]
pub use popup::entry_rows;
#[doc(hidden)]
pub use popup::layer;
pub(crate) use popup::pick_values_from;
pub use popup::Menu; /*G64*/
pub(in crate) use popup::MenuOutput; /*G64*/
pub(in crate) use popup::MenuPick; /*G64*/
pub(in crate) use popup::MenuStep; /*G64*/
pub(in crate) use popup::MenuStyle; /*G64*/
pub use search::HelpEntry;
pub use words::MenuWords;
