//! The Navigator panel (Photoshop's Window, Navigator): the pure geometry of the preview and its proxy rectangle, the
//! zoom row and Panel Options as data.
//!
//! | Part | Names |
//! |---|---|
//! | Geometry, for tests and for apps with their own preview | [`preview_rect`], [`proxy_quad`], [`zoom_to_document_rect`], [`view_center_for`] |
//! | The preview box | [`Navigator`], [`NavigatorPreview`], [`NavigatorOutput`], [`NavigatorStyle`] |
//! | The zoom row | [`NavigatorZoomRow`], [`NavigatorZoomRowOutput`] |
//! | Panel Options | [`NavigatorOptions`], [`ProxyColor`] |

pub(crate) mod preview;
mod proxy;
#[cfg(feature = "suite")]
pub(crate) mod stories;
pub(crate) mod zoom_row;

pub use preview::{Navigator, NavigatorPreview};
pub use zoom_row::NavigatorZoomRow;
