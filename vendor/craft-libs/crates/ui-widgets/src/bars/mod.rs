//! `Bar` and `BarItems`: the bar container and its strip of command items, and the members of a status bar.

pub(crate) mod align;
pub(crate) mod bar;
pub(crate) mod breadcrumb;
pub(crate) mod constraint_fields;
pub(crate) mod items;
pub(crate) mod lead;
pub(crate) mod status;
pub(crate) mod status_readout;
#[cfg(feature = "suite")]
pub(crate) mod stories;
mod words;

pub use bar::{Bar, BarKind};
pub use breadcrumb::{BreadcrumbBar, path_crumbs};
pub use constraint_fields::ConstraintFields;
pub use items::{BarItem, BarItems, ItemDisplay, MoreMenu};
pub use lead::{BarHome, BarTool};
pub use status::{StatusMessage, StatusProgress};
pub use status_readout::{StatusItem, StatusReadout, StatusValues};
pub use words::BarWords;
