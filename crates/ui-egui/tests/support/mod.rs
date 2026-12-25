/// An app on the default host with test services: no wake-ups, no autosave folder, the GitHub update
/// source, a fresh intake and an inline watch (as `tests/it/control.rs`' `new_app`).
pub fn new_app() -> halopdf_ui_egui::HaloPdfApp {
    use halopdf_desktop::clipboard::{Clipboard, SystemClipboard};
    use halopdf_desktop::open::FileIntake;
    use halopdf_desktop::watch::FileWatch;
    use halopdf_host::{AppInfo, Host, Wake};
    let host = Host::builder(AppInfo { id: "halopdf", name: "HaloPDF", version: "test" }).build();
    let services = halopdf_ui_egui::AppServices::new(
        Wake::none(),
        Clipboard::new(SystemClipboard::new()),
        None,
        FileIntake::new(Wake::none()).0,
        FileWatch::new(Wake::none()).inline(),
    );
    halopdf_ui_egui::HaloPdfApp::with_host(std::sync::Arc::new(host), services)
}
