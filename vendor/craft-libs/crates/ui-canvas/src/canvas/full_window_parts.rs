//! The parts of a full-window dialog's body: the side column, the zoom bar, the title text, the status line and the
//! canvas region, with the view they share. `FullWindowDialog` is the shell they fill.

pub(crate) mod canvas;
pub(crate) mod side;
pub(crate) mod status;
pub(crate) mod title;
mod view;
pub(crate) mod zoom_bar;

pub use canvas::FullWindowCanvas; /*G22*/
pub(in crate) use canvas::FullWindowCanvasOutput; /*G22*/
pub use canvas::RasterOverlay; /*G22*/
pub(in crate) use side::FullWindowSide; /*G23*/
pub(in crate) use side::FullWindowSideOutput; /*G23*/
pub(in crate) use side::FullWindowSideStyle; /*G23*/
pub(in crate) use side::SideFooter; /*G23*/
pub(in crate) use status::FullWindowStatus; /*G24*/
pub(in crate) use status::FullWindowStatusOutput; /*G24*/
pub(in crate) use title::FullWindowTitle; /*G25*/
pub(in crate) use title::FullWindowTitleOutput; /*G25*/
pub use view::FullWindowView;
pub(in crate) use zoom_bar::FullWindowZoomBar; /*G26*/
pub(in crate) use zoom_bar::FullWindowZoomBarOutput; /*G26*/
