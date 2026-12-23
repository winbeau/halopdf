//! PDF object layer (`craft-pdf::cos`), and what the updates of a rebuilt file say of its objects.
pub use craft_pdf::cos::*;

mod rebuilt;

pub use rebuilt::{Settled, settle};
