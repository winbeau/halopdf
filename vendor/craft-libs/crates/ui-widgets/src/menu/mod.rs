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

pub use bar::MenuBar; /*G28*/
pub use bar::MenuHelp; /*G28*/
pub use bar::MenuTitle; /*G28*/
pub(in crate) use edit::EditMenu;
pub(crate) use edit::text_menu;
pub use icon_row::MenuIcon; /*G29*/
pub use icon_row::MenuIconRow; /*G29*/
pub use item::MenuItem; /*G30*/
pub use item::MenuItemOutput; /*G30*/
pub use panel::GroupItem; /*G31*/
pub use panel::PanelMenu; /*G31*/
pub use panel::PanelRow; /*G31*/
#[doc(hidden)]
pub use popup::entry_rows;
#[doc(hidden)]
pub use popup::layer;
pub(crate) use popup::pick_values_from;
pub use popup::Menu; /*G32*/
pub use popup::MenuStep; /*G32*/
pub use search::HelpEntry;
pub use words::MenuWords;
