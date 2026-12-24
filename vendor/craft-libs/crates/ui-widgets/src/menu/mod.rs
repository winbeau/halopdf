//! Menu presets with `MenuItem` rows, menu-bar keys and mnemonics.

pub(in crate) mod bar;
pub(crate) mod edit;
pub(crate) mod icon_row;
pub(crate) mod item;
#[doc(hidden)]
pub(in crate) mod level;
pub(crate) mod panel;
pub(crate) mod popup;
pub mod search;
#[cfg(feature = "suite")]
pub(crate) mod stories;
mod words;

pub(in crate) use bar::MenuBar; /*G59*/
pub(in crate) use bar::MenuBarOutput; /*G59*/
 /*G59*/
pub(in crate) use bar::MenuHelp; /*G59*/
pub(in crate) use bar::MenuTitle; /*G59*/
pub(crate) use edit::text_menu;
 /*G60*/
 /*G60*/
pub(in crate) use icon_row::MenuIcon; /*G61*/
pub(in crate) use icon_row::MenuIconRow; /*G61*/
 /*G61*/
pub use item::MenuItem; /*G62*/
pub(in crate) use item::MenuItemOutput; /*G62*/
 /*G62*/
 /*G62*/
 /*G62*/
pub use panel::GroupItem; /*G63*/
pub use panel::PanelMenu; /*G63*/
 /*G63*/
pub use panel::PanelRow; /*G63*/
#[doc(hidden)]
pub(in crate) use popup::entry_rows;
#[doc(hidden)]
pub use popup::layer;
pub(crate) use popup::pick_values_from;
pub use popup::Menu; /*G64*/
 /*G64*/
pub(in crate) use popup::MenuPick; /*G64*/
pub(in crate) use popup::MenuStep; /*G64*/
 /*G64*/
pub(in crate) use search::HelpEntry;
pub use words::MenuWords;
