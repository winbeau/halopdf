//! The app the examples draw.

use std::sync::Arc;

use halopdf_desktop::clipboard::{Clipboard, SystemClipboard};
use halopdf_desktop::open::FileIntake;
use halopdf_desktop::watch::FileWatch;
use halopdf_host::{Host, Wake};
use halopdf_ui_egui::{APP_INFO, AppServices, HaloPdfApp};

/// An app on `ctx` that never reads or writes the user's own folders, unlike `HaloPdfApp::new`: it keeps no recovery
/// copies, so none a crash left can come up in a picture, and its file pickers answer Cancelled.
pub fn app(ctx: &egui::Context) -> HaloPdfApp {
    let frame = ctx.clone();
    let services = AppServices::new(
        Wake::new(move || frame.request_repaint()),
        Clipboard::new(SystemClipboard::new()),
        None,
        FileIntake::new(Wake::none()).0,
        FileWatch::new(Wake::none()).inline(),
    );
    HaloPdfApp::with_host(Arc::new(Host::builder(APP_INFO).i18n(halopdf_ui_egui::i18n::host_catalogs()).build()), services)
}
