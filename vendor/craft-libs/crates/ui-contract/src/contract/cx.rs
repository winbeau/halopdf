//! The context types (1.5): `CxCore`, `Cx`, `BodyCx`, `ItemCx`, `MeasureCx`, `PartsCx` and `PartBuilder`, and the
//! chapter traits implemented on them.

mod access;
mod body;
mod commands;
mod context;
mod drives;
mod edit;
mod focus;
mod item;
mod measure;
mod parts;
mod pointer;
mod scroll;
mod styled;
mod words;

pub use access::Accessible;
pub use body::BodyCx;
pub(crate) use body::{BodyOwner, RegionShare};
pub use context::Activation; /*G7*/
pub use context::Cx; /*G7*/
pub use context::CxCore; /*G7*/
pub(crate) use context::{RecordedText, Under, child_env};
pub use edit::Edit;
pub(crate) use edit::gesture_key;
pub use focus::Focus;
pub use item::ItemCx; /*G8*/
pub use item::ItemOpener; /*G8*/
pub use measure::MeasureCx;
pub(crate) use parts::{Decls, PartExtras, PartKeys, Toggle};
pub use parts::PartBuilder; /*G9*/
pub use parts::PartsCx; /*G9*/
pub use pointer::Pointer;
pub(crate) use pointer::write_cursor;
#[doc(hidden)]
pub use scroll::THUMB;
pub(crate) use scroll::{ScrollDecl, scroll_moves};
pub use styled::Styled;
pub use words::WordSetCx;
