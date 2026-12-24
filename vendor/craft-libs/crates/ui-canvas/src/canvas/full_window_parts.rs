//! The parts of a full-window dialog's body: the side column, the zoom bar, the title text, the status line and the
//! canvas region, with the view they share. `FullWindowDialog` is the shell they fill.

pub(crate) mod canvas;
pub(crate) mod side;
pub(crate) mod status;
#[cfg(feature = "suite")]
pub(crate) mod stories;
pub(crate) mod title;
mod view;
pub(crate) mod zoom_bar;

 /*G22*/
 /*G22*/
 /*G22*/
 /*G23*/
 /*G23*/
 /*G23*/
 /*G23*/
pub(in crate) use status::FullWindowStatus; /*G24*/
 /*G24*/
pub(in crate) use title::FullWindowTitle; /*G25*/
 /*G25*/
pub(in crate) use zoom_bar::FullWindowZoomBar; /*G26*/
 /*G26*/
