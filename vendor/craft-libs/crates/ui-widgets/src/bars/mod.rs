//! `Bar` and `BarItems`: the bar container and its strip of command items, and the members of a status bar.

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

pub use bar::Bar; /*G0*/
pub use bar::BarKind; /*G0*/
pub use breadcrumb::BreadcrumbBar; /*G1*/
pub use breadcrumb::path_crumbs; /*G1*/
pub(in crate) use constraint_fields::ConstraintFields;
pub use items::BarItem; /*G2*/
pub use items::BarItems; /*G2*/
pub use items::ItemDisplay; /*G2*/
pub use items::MoreMenu; /*G2*/
pub use lead::BarHome; /*G3*/
pub(in crate) use lead::BarTool; /*G3*/
pub use status::StatusMessage; /*G4*/
pub use status::StatusProgress; /*G4*/
pub use status_readout::StatusItem; /*G5*/
pub use status_readout::StatusReadout; /*G5*/
pub use status_readout::StatusValues; /*G5*/
pub use words::BarWords;
