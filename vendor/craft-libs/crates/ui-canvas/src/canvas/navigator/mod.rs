//! The Navigator panel (Photoshop's Window, Navigator): the pure geometry of the preview and its proxy rectangle, the
//! zoom row, Panel Options as data, and the panel menu as commands.
//!
//! | Part | Names |
//! |---|---|
//! | Geometry, for tests and for apps with their own preview | [`preview_rect`], [`proxy_quad`], [`zoom_to_document_rect`], [`view_center_for`] |
//! | The preview box | [`Navigator`], [`NavigatorPreview`], [`NavigatorOutput`], [`NavigatorStyle`] |
//! | The zoom row | [`NavigatorZoomRow`], [`NavigatorZoomRowOutput`] |
//! | Panel Options | [`NavigatorSettings`], [`NavigatorOptions`], [`ProxyColor`]; the dialog is `patterns::form_dialogs::NavigatorOptionsDialog` |
//! | The panel menu | [`NavigatorCommands`] |

mod menu;
pub(crate) mod preview;
mod proxy;
#[cfg(feature = "suite")]
pub(crate) mod stories;
pub(crate) mod zoom_row;

pub(in crate) use menu::NavigatorCommands;
pub use preview::Navigator; /*G55*/
pub(in crate) use preview::NavigatorOutput; /*G55*/
pub use preview::NavigatorPreview; /*G55*/
pub(in crate) use preview::NavigatorStyle; /*G55*/
pub(in crate) use proxy::preview_rect; /*G56*/
pub(in crate) use proxy::proxy_quad; /*G56*/
pub(in crate) use proxy::view_center_for; /*G56*/
pub(in crate) use proxy::zoom_to_document_rect; /*G56*/
pub use zoom_row::NavigatorZoomRow; /*G57*/
pub(in crate) use zoom_row::NavigatorZoomRowOutput; /*G57*/
