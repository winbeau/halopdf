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

pub use bar::{MenuBar, MenuHelp, MenuTitle};
pub use edit::EditMenu;
pub(crate) use edit::text_menu;
pub use icon_row::{MenuIcon, MenuIconRow};
pub use item::{MenuItem, MenuItemOutput};
pub use panel::{GroupItem, PanelMenu, PanelRow};
#[doc(hidden)]
pub use popup::entry_rows;
#[doc(hidden)]
pub use popup::layer;
pub(crate) use popup::pick_values_from;
pub use popup::{Menu, MenuStep};
pub use search::HelpEntry;
pub use words::MenuWords;
