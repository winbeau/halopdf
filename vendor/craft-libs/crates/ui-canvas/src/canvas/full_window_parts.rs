//! The parts of a full-window dialog's body: the side column, the zoom bar, the title text, the status line and the
//! canvas region, with the view they share. `FullWindowDialog` is the shell they fill.

pub(crate) mod canvas;
#[cfg(feature = "suite")]
pub(crate) mod stories;
