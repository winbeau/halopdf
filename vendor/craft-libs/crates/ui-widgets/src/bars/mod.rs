//! `Bar` and `BarItems`: the bar container and its strip of command items, and the members of a status bar.

pub(crate) mod bar;
pub(crate) mod breadcrumb;
pub(crate) mod items;
pub(crate) mod status;
#[cfg(feature = "suite")]
pub(crate) mod stories;
mod words;

pub use bar::{Bar, BarKind};
pub use breadcrumb::{BreadcrumbBar, path_crumbs};
pub use items::{BarItem, BarItems, ItemDisplay};
pub use status::StatusMessage;
pub use words::BarWords;
