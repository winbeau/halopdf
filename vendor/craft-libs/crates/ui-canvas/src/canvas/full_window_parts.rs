//! The parts of a full-window dialog's body: the side column, the zoom bar, the title text, the status line and the
//! canvas region, with the view they share. `FullWindowDialog` is the shell they fill.

pub(crate) mod canvas;
pub(crate) mod side;
mod view;

pub(in crate) use canvas::FullWindowCanvas; /*G1*/
pub(in crate) use canvas::RasterOverlay; /*G1*/
pub(in crate) use side::SideFooter;
pub(in crate) use view::FullWindowView;
