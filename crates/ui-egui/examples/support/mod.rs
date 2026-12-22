//! The app the examples draw.

use std::sync::Arc;

use craft::host::{Host, Wake};
use craft::platform::clipboard::{Clipboard, SystemClipboard};
use craft::platform::open::FileIntake;
use craft::platform::watch::FileWatch;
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
