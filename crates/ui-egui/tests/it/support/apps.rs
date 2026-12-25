//! Apps the tests build: on a host whose pickers cancel, one whose pickers answer from a script, one
//! whose jobs wait until the test runs them.

use std::sync::Arc;

use halopdf_desktop::open::FileIntake;
use halopdf_desktop::watch::FileWatch;
use halopdf_host::{AppInfo, Host, ManualJobs, ScriptedFiles, Wake};
use halopdf_ui_egui::{AppServices, HaloPdfApp};

/// The app's identity for a test host.
pub(crate) fn info() -> AppInfo {
    AppInfo { id: "halopdf", name: "HaloPDF", version: "test" }
}

/// The services a test gives the app: no wake-ups, no autosave folder, a fresh file intake and an
/// inline watch.
pub(crate) fn services() -> AppServices {
    AppServices::new(
        Wake::none(),
        halopdf_desktop::clipboard::Clipboard::new(halopdf_desktop::clipboard::SystemClipboard::new()),
        None,
        FileIntake::new(Wake::none()).0,
        FileWatch::new(Wake::none()).inline(),
    )
}

/// An app on `host`.
pub(crate) fn app_on(host: Host) -> HaloPdfApp {
    HaloPdfApp::with_host(Arc::new(host), services())
}

/// An app on the default host: threads run its jobs and every picker answers Cancelled.
pub(crate) fn new_app() -> HaloPdfApp {
    app_on(Host::builder(info()).i18n(halopdf_ui_egui::i18n::host_catalogs()).build())
}

/// An app whose pickers answer from `files`.
pub(crate) fn app_with_files(files: Arc<ScriptedFiles>) -> HaloPdfApp {
    app_on(Host::builder(info()).files(files).build())
}

/// [`app_with_files`], saving the digital IDs it creates in `ids`.
pub(crate) fn app_with_files_and_ids(files: Arc<ScriptedFiles>, ids: std::path::PathBuf) -> HaloPdfApp {
    HaloPdfApp::with_host(Arc::new(Host::builder(info()).files(files).build()), services().with_id_dir(Some(ids)))
}

/// An app whose background jobs wait until the test runs them (`jobs.run_all()`).
pub(crate) fn app_with_manual_jobs() -> (HaloPdfApp, Arc<ManualJobs>) {
    let jobs = Arc::new(ManualJobs::new());
    (app_on(Host::builder(info()).jobs(jobs.clone()).build()), jobs)
}

/// `app` with a `pages`-page document (`fixtures::numbered_pages`) open, in a window `width` wide
/// drawn at `scale`, the interface in English.
pub(crate) fn harness_on(app: HaloPdfApp, pages: usize, width: f32, scale: f32) -> egui_kittest::Harness<'static, HaloPdfApp> {
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(width, 900.0)).with_pixels_per_point(scale).build_eframe(move |cc| {
        super::install_runtime(&cc.egui_ctx);
        {
            let mut app = app;
            app.set_option(&egui::Context::default(), "language", "en").expect("English is a language");
            app.open_bytes(&egui::Context::default(), "doc.pdf", None, super::fixtures::numbered_pages(pages)).expect("the document opens");
            app
        }
    });
    h.run_steps(4);
    h
}

/// A 1400-point window on a five-page document.
pub(crate) fn harness() -> egui_kittest::Harness<'static, HaloPdfApp> {
    harness_pages(5)
}

/// A 1400-point window on a document of `pages` pages.
pub(crate) fn harness_pages(pages: usize) -> egui_kittest::Harness<'static, HaloPdfApp> {
    harness_pages_at(pages, 1400.0, 1.0)
}

/// A window `width` wide drawn at `scale`, on a document of `pages` pages.
pub(crate) fn harness_pages_at(pages: usize, width: f32, scale: f32) -> egui_kittest::Harness<'static, HaloPdfApp> {
    harness_on(new_app(), pages, width, scale)
}

/// `harness_pages` on a file service that answers from `files`.
pub(crate) fn harness_with_files(pages: usize, files: Arc<ScriptedFiles>) -> egui_kittest::Harness<'static, HaloPdfApp> {
    harness_on(app_with_files(files), pages, 1400.0, 1.0)
}
