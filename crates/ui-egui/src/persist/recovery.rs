//! Autosave and crash recovery.
//!
//! While documents have unsaved changes, the framework's `Autosave` decides when each is due
//! (every `AUTOSAVE_SECS`) and its working file is written through the framework's
//! `RecoveryStore` to the recovery folder. Saving, discarding or closing a document removes its
//! entry. At startup the app offers what a crashed run left, one document at a time; entries with
//! missing or damaged metadata recover without an original path, so saving asks for a
//! destination. A recovered document's original path is only a suggestion: anyone who can write
//! the folder can name any file in a sidecar, so the first Save after recovering asks where,
//! starting at that path, and later saves write where the user chose (#3923).
//!
//! Copies are written on a thread of their own ([`writes`]), a new one in place of the last only when it
//! is whole, so a crash meanwhile leaves the last. Closing the window waits for the one under way.
//!
//! Encrypted documents are stored encrypted (the working file is), so recovery never writes
//! plaintext of a protected document to disk. The web build has no recovery store.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
#[cfg(not(target_arch = "wasm32"))]
use std::time::SystemTime;

#[cfg(not(target_arch = "wasm32"))]
use halopdf_desktop::autosave::{AutosaveDoc, RecoveryEntry, SettingsMode, adopt_legacy_recovery, recovery_dir};
#[cfg(not(target_arch = "wasm32"))]
use halopdf_settings::{Resolved, Rule};
use halopdf_ui::dialog::{DialogResult, RecoveredDocument, RecoveryAnswer, RecoveryDialog};

use crate::HaloPdfApp;

#[cfg(not(target_arch = "wasm32"))]
mod writes;
#[cfg(not(target_arch = "wasm32"))]
use writes::Written;

/// How often unsaved changes are written to the recovery folder.
pub const AUTOSAVE_SECS: f64 = 60.0;

/// The folder an earlier HaloPDF kept its recovery entries in (the portable data folder's
/// `Recovery`, else `~/Library/Application Support/HaloPDF/Recovery` on macOS,
/// `%LOCALAPPDATA%\HaloPDF\Recovery` on Windows, `$XDG_DATA_HOME/halopdf/recovery` elsewhere).
/// What a crash left there is adopted into the current folder.
pub fn default_dir() -> Option<PathBuf> {
    default_dir_in(crate::settings::portable_dir().as_deref(), |k| std::env::var_os(k))
}

/// [`default_dir`] for the portable data folder `portable` (`None`: not in portable mode) and the variables `env` reads.
fn default_dir_in(portable: Option<&Path>, env: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    if let Some(dir) = portable {
        return Some(dir.join("Recovery"));
    }
    let env = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Application Support/HaloPDF/Recovery"))
    } else if cfg!(windows) {
        env("LOCALAPPDATA").map(|d| d.join("HaloPDF").join("Recovery"))
    } else {
        env("XDG_DATA_HOME").or_else(|| env("HOME").map(|h| h.join(".local/share"))).map(|d| d.join("halopdf/recovery"))
    }
}

/// Where recovery copies go, and the older folder whose copies move there first.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, PartialEq, Eq)]
struct RecoveryFolders {
    dir: PathBuf,
    /// `None` when the older folder is `dir` itself, or belongs to another profile.
    earlier: Option<PathBuf>,
}

/// The recovery folders for the settings folder `settings` and the variables `env` reads; `None` when no file is to be
/// kept. macOS has no variable that names a folder for them: there they go into the settings folder.
#[cfg(not(target_arch = "wasm32"))]
fn recovery_folders(settings: &Resolved, env: impl Fn(&str) -> Option<OsString>) -> Option<RecoveryFolders> {
    let portable = settings.dir.as_deref().filter(|_| settings.rule == Rule::Portable);
    let mode = if portable.is_some() { SettingsMode::SelfContained } else { SettingsMode::Platform };
    let dir = recovery_dir("HaloPDF", "halopdf", settings.dir.as_deref(), mode, &env)?;
    // A settings folder named for this run (`HALOPDF_CONFIG_DIR`) is a profile of its own: what the user's other runs
    // left isn't moved into it.
    let named = matches!(settings.rule, Rule::EnvVar(_) | Rule::Override) && settings.dir.as_deref().is_some_and(|own| dir.starts_with(own));
    let earlier = default_dir_in(portable, env).filter(|earlier| !named && *earlier != dir);
    Some(RecoveryFolders { dir, earlier })
}

/// The recovery folder of this machine, after moving what the old folder ([`default_dir`]) holds
/// into it. The app's constructor takes it through its services.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn prepare_platform_recovery_dir() -> Option<PathBuf> {
    let settings = crate::settings::resolution();
    let Some(folders) = recovery_folders(settings, |k| std::env::var_os(k)) else {
        log::warn!("autosave is off: there is no folder for recovery copies (settings: {})", settings.rule);
        return None;
    };
    if let Some(earlier) = &folders.earlier {
        let _ = adopt_legacy_recovery(earlier, &folders.dir);
    }
    Some(folders.dir)
}

/// The OCR Verify screen's per-language user dictionary folder, next to the recovery store:
/// the portable data folder's `Dictionary` in portable mode, otherwise
/// `…/HaloPDF/Dictionary` in the platform's per-user data folder. `None` where files are not
/// kept (the web build).
pub fn default_dictionary_dir() -> Option<PathBuf> {
    if let Some(dir) = crate::settings::portable_dir() {
        return Some(dir.join("Dictionary"));
    }
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Application Support/HaloPDF/Dictionary"))
    } else if cfg!(windows) {
        env("LOCALAPPDATA").map(|d| d.join("HaloPDF").join("Dictionary"))
    } else {
        env("XDG_DATA_HOME").or_else(|| env("HOME").map(|h| h.join(".local/share"))).map(|d| d.join("halopdf/dictionary"))
    }
}

impl HaloPdfApp {
    /// Write snapshots of every document with unsaved changes now (a frame panicked, or a
    /// snapshot must replace an older one). They are on disk when this returns.
    pub fn autosave_now(&mut self) {
        // A document whose copy is still being written isn't due, so that one ends first.
        self.settle_copies();
        self.autosave.autosave_now();
        self.autosave_pass(web_time::Instant::now());
        self.settle_copies();
    }

    /// Waits for the copies under way.
    fn settle_copies(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(store) = self.recovery.clone() {
            writes::of(&store).wait();
            self.take_written(&store);
        }
    }

    /// Tells the timer of the copies that ended.
    #[cfg(not(target_arch = "wasm32"))]
    fn take_written(&mut self, store: &std::sync::Arc<halopdf_desktop::autosave::RecoveryStore>) {
        for Written { id, revision, result } in writes::of(store).take() {
            // A failure leaves the document due again at the next interval.
            if let Some(message) = self.autosave.finished(id, revision, result) {
                log::warn!("{message}");
            }
        }
    }

    /// Removes the copy of document `id`, after a write of it that is under way.
    #[cfg(not(target_arch = "wasm32"))]
    fn discard_copy(&self, store: &std::sync::Arc<halopdf_desktop::autosave::RecoveryStore>, id: u64) {
        let discard = move |store: &halopdf_desktop::autosave::RecoveryStore| {
            if let Err(e) = store.discard(id) {
                log::warn!("couldn't remove a recovery copy: {e}");
            }
        };
        let writes = writes::of(store);
        if !writes.busy() {
            return discard(store);
        }
        let after = move |store: &halopdf_desktop::autosave::RecoveryStore| {
            discard(store);
            None
        };
        writes.push(store, after, || {});
    }

    /// Decide what is due at `now` and have it written in the background. Whatever the timer stops
    /// tracking (a saved, undone-clean or closed document) loses its copy.
    fn autosave_pass(&mut self, now: web_time::Instant) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(store) = self.recovery.clone() else { return };
            self.take_written(&store);
            let docs: Vec<AutosaveDoc> =
                self.session.autosave_docs().map(|(id, revision, dirty)| AutosaveDoc { id: id.0, revision, dirty }).collect();
            let due = self.autosave.due(now, docs.iter().cloned());
            for id in due.discard {
                self.discard_copy(&store, id);
            }
            for id in due.save {
                let revision = docs.iter().find(|d| d.id == id).map_or(0, |d| d.revision);
                let job = self.session.recovery_job(halopdf_engine::DocId(id));
                let write = move |store: &halopdf_desktop::autosave::RecoveryStore| -> Result<(), String> {
                    let snap = halopdf_engine::guard(|| job.and_then(halopdf_engine::RecoveryJob::run)).ok().flatten();
                    let snap = snap.ok_or("the document could not be copied without its password fields")?;
                    let meta = halopdf_desktop::autosave::RecoveryMeta {
                        name: snap.name,
                        original: snap.path.map(PathBuf::from),
                        extension: "pdf".into(),
                        revision,
                        protected: snap.encrypted,
                    };
                    store.write(id, &meta, &snap.bytes).map_err(|e| e.to_string())
                };
                let wake = self.wake.clone();
                writes::of(&store).push(&store, move |store| Some(Written { id, revision, result: write(store) }), move || wake.wake());
            }
        }
        #[cfg(target_arch = "wasm32")]
        let _ = now;
    }

    /// Drop a document's recovery entry (it was saved, discarded or closed).
    pub(crate) fn forget_recovery(&mut self, doc: halopdf_engine::DocId) {
        // Saved (to a destination the user chose), closed or reloaded from its file: the path is
        // no longer only what the sidecar said.
        self.recovered_paths.remove(&doc);
        self.autosave.forget(doc.0);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(store) = &self.recovery {
            self.discard_copy(store, doc.0);
        }
    }

    /// Replace a document's recovery snapshot with its current state now. After an edit that takes
    /// content out (Apply Redactions, Sanitize, Remove Hidden Information), the last snapshot still
    /// holds what went, until the next autosave, and for good if the app is killed before then.
    pub(crate) fn renew_recovery(&mut self, doc: halopdf_engine::DocId) {
        self.forget_recovery(doc);
        self.autosave_now();
    }

    /// Autosave when the interval has passed (called by `logic`, which also runs while hidden).
    ///
    /// The deadline is monotonic (`web_time::Instant`): egui's input clock does not advance
    /// during a hidden `run_logic`, so using it would stall autosave or restart its interval.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn autosave_tick(&mut self, ctx: &egui::Context, now: web_time::Instant) {
        if self.recovery.is_none() {
            return;
        }
        self.autosave_pass(now);
        // An idle native window has no input-driven frames: wake it at the timer's deadline,
        // which exists only while a changed document waits for its write.
        if let Some(deadline) = self.autosave.deadline() {
            ctx.request_repaint_after(deadline.saturating_duration_since(now));
        }
    }

    /// The web keeps no recovery folder: nothing is autosaved.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn autosave_tick(&mut self, _ctx: &egui::Context, _now: web_time::Instant) {}

    /// Opens the offer for the first entry a previous run left, once nothing else (a password
    /// prompt of an entry just recovered) is in front, and acts on the answer. Called once per
    /// frame with the dialogs' other results.
    pub(crate) fn recovery_pass(&mut self, _ctx: &egui::Context) {
        if let Some(result) = self.dialogs.take::<RecoveryDialog>() {
            #[cfg(not(target_arch = "wasm32"))]
            match result {
                DialogResult::Ok(choice) => {
                    let keys: Vec<String> = if choice.apply_to_all {
                        self.recovered.iter().map(|e| e.key.clone()).collect()
                    } else {
                        self.recovered.first().map(|e| e.key.clone()).into_iter().collect()
                    };
                    match choice.answer {
                        RecoveryAnswer::Recover => self.recover(&keys),
                        RecoveryAnswer::Discard => self.discard_recovered(&keys),
                        // An answer this app doesn't know keeps the copy, like Escape.
                        _ => self.skip_offer(),
                    }
                }
                // Escape keeps the copy for the next launch and stops offering it in this run.
                _ => self.skip_offer(),
            }
            #[cfg(target_arch = "wasm32")]
            let _ = result;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.password_prompt.is_none()
            && !self.dialogs.is_open::<RecoveryDialog>()
            && let Some(entry) = self.recovered.first()
        {
            let age = SystemTime::now().duration_since(entry.saved).unwrap_or_default();
            let mut document = RecoveredDocument::new(entry.key.clone(), entry.meta.name.clone(), age);
            if entry.meta.protected {
                document = document.protected();
            }
            let dialog = RecoveryDialog::new(document).remaining(self.recovered.len());
            let _ = self.dialogs.open(dialog);
        }
    }

    /// Stops offering the first entry in this run; its copy stays for the next launch.
    #[cfg(not(target_arch = "wasm32"))]
    fn skip_offer(&mut self) {
        if !self.recovered.is_empty() {
            self.recovered.remove(0);
        }
    }

    /// Reopen recovered documents (`keys`), as unsaved changes at their original paths.
    pub fn recover(&mut self, keys: &[String]) {
        #[cfg(not(target_arch = "wasm32"))]
        for key in keys {
            let Some(at) = self.recovered.iter().position(|e| &e.key == key) else { continue };
            let entry = self.recovered.remove(at);
            self.startup_superseded = true;
            self.schedule_open(crate::OpenRequest {
                name: entry.meta.name.clone(),
                path: None,
                stamp: None,
                input: crate::open_worker::Input::Recovery(entry.path.clone()),
                password: None,
                activate: true,
                after_open: None,
                recovered: Some(entry.clone()),
                then: None,
                priority: halopdf_host::queue::Priority::VISIBLE,
                target_group: None,
            });
        }
        #[cfg(target_arch = "wasm32")]
        let _ = keys;
    }

    /// The most recently opened tab came from `entry`: keep its recovery entry and path. The
    /// store replaces the old copy with this document's autosaves, and a sidecar that was
    /// missing or damaged is written again now, over the same bytes.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn finish_recovery(&mut self, entry: &RecoveryEntry) {
        let Some(id) = self.views.last().map(|v| v.id) else { return };
        let path = entry.meta.original.as_ref().map(|p| p.to_string_lossy().into_owned());
        self.session.mark_recovered(id, path.clone());
        if path.is_some() {
            self.recovered_paths.insert(id);
        }
        let revision = self.session.autosave_docs().find(|d| d.0 == id).map_or(0, |d| d.1);
        // The copy is already on disk: the timer waits for the next edit.
        self.autosave.mark_autosaved(id.0, revision);
        let Some(store) = self.recovery.clone() else { return };
        store.adopt(id.0, entry);
        let mut meta = entry.meta.clone();
        meta.revision = revision;
        meta.protected |= self.session.get(id).is_some_and(|d| d.info.encrypted);
        let path = entry.path.clone();
        let again = move |store: &halopdf_desktop::autosave::RecoveryStore| {
            match std::fs::read(&path) {
                Ok(bytes) => {
                    if let Err(e) = store.write(id.0, &meta, &bytes) {
                        log::warn!("couldn't replace recovery metadata of {}: {e}", path.display());
                    }
                }
                Err(e) => log::warn!("couldn't read recovery copy {}: {e}", path.display()),
            }
            None
        };
        writes::of(&store).push(&store, again, || {});
    }

    /// Delete recovery entries the user chose not to recover.
    pub fn discard_recovered(&mut self, keys: &[String]) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(store) = &self.recovery {
                for entry in self.recovered.iter().filter(|e| keys.contains(&e.key)) {
                    if let Err(e) = store.remove(entry) {
                        log::warn!("couldn't remove recovery entry {}: {e}", entry.key);
                    }
                }
            }
            self.recovered.retain(|e| !keys.contains(&e.key));
        }
        #[cfg(target_arch = "wasm32")]
        let _ = keys;
    }

    /// Clean shutdown: documents were saved or discarded, so nothing needs recovering. A copy under
    /// way is waited for: the process ends after this, whatever its other threads are doing.
    pub fn shutdown_recovery(&mut self) {
        self.settle_copies();
        #[cfg(not(target_arch = "wasm32"))]
        if self.first_dirty().is_none()
            && let Some(store) = &self.recovery
        {
            for view in &self.views {
                if let Err(e) = store.discard(view.id.0) {
                    log::warn!("couldn't remove a recovery copy: {e}");
                }
            }
        }
    }
}

#[cfg(test)]
mod folder_tests {
    use super::*;

    /// The variables of a user whose folders are all under `/home/ada`.
    fn variables(name: &str) -> Option<OsString> {
        let value = match name {
            "HOME" => "/home/ada",
            "LOCALAPPDATA" => "/home/ada/Local",
            "XDG_STATE_HOME" => "/home/ada/state",
            "XDG_DATA_HOME" => "/home/ada/data",
            _ => return None,
        };
        Some(value.into())
    }

    fn settings(dir: Option<&str>, rule: Rule) -> Resolved {
        Resolved { dir: dir.map(PathBuf::from), rule, warning: None }
    }

    const PLATFORM: &str = if cfg!(target_os = "macos") { "/home/ada/Library/Application Support/HaloPDF" } else { "/home/ada/config/HaloPDF" };

    /// An ordinary installation keeps recovery copies on every platform. macOS had no folder, so nothing was ever
    /// autosaved there, and a crash lost every unsaved change.
    #[test]
    fn an_ordinary_installation_has_a_recovery_folder() {
        let folders = recovery_folders(&settings(Some(PLATFORM), Rule::Platform), variables).expect("a folder for recovery copies");
        let (dir, earlier) = if cfg!(target_os = "macos") {
            // Where an earlier HaloPDF kept them too: there is nothing to move.
            (PathBuf::from(PLATFORM).join("Recovery"), None)
        } else if cfg!(windows) {
            (PathBuf::from("/home/ada/Local").join("HaloPDF").join("Recovery"), None)
        } else {
            ("/home/ada/state/halopdf/Recovery".into(), Some("/home/ada/data/halopdf/recovery".into()))
        };
        assert_eq!(folders, RecoveryFolders { dir, earlier });
    }

    /// Where the environment names no folder, the copies go beside the settings.
    #[test]
    fn without_variables_the_copies_go_beside_the_settings() {
        let folders = recovery_folders(&settings(Some(PLATFORM), Rule::Platform), |_| None);
        assert_eq!(folders, Some(RecoveryFolders { dir: PathBuf::from(PLATFORM).join("Recovery"), earlier: None }));
    }

    /// A portable copy keeps them in its own data folder, and leaves the user's folders alone.
    #[test]
    fn a_portable_copy_keeps_them_in_its_data_folder() {
        let folders = recovery_folders(&settings(Some("/stick/HaloPDFData"), Rule::Portable), variables);
        assert_eq!(folders, Some(RecoveryFolders { dir: PathBuf::from("/stick/HaloPDFData").join("Recovery"), earlier: None }));
    }

    /// A run with a settings folder of its own never takes the copies of the user's other runs into it, and one that is
    /// to keep nothing has no folder beside its settings.
    #[test]
    fn a_settings_folder_named_for_the_run_is_a_profile_of_its_own() {
        let rule = Rule::EnvVar("HALOPDF_CONFIG_DIR".into());
        let folders = recovery_folders(&settings(Some("/tmp/profile"), rule), variables).expect("a folder for recovery copies");
        if folders.dir.starts_with("/tmp/profile") {
            assert_eq!(folders.earlier, None, "the user's own copies stay where they are");
        }
        if cfg!(target_os = "macos") {
            assert_eq!(folders.dir, PathBuf::from("/tmp/profile/Recovery"));
            assert_eq!(recovery_folders(&settings(None, Rule::Isolated("HALOPDF_CONFIG_DIR".into())), variables), None);
        }
    }
}

#[cfg(test)]
mod idle_tests {
    use super::*;
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    use halopdf_host::{AppInfo, Host, ManualJobs, ScriptedFiles};

    pub(super) struct TestDir(PathBuf);

    impl TestDir {
        /// A new folder of this test's own. The tests run on parallel threads of one process, and
        /// two can read the same clock time (it moves in microseconds on macOS), so a counter
        /// tells their folders apart; the time keeps runs of the process apart.
        pub(super) fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
            let path = std::env::temp_dir().join(format!("halopdf-idle-recovery-{}-{nonce}-{n}", std::process::id()));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }

        /// The folder.
        pub(super) fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestDir {
        /// Remove the folder and what the test left in it.
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// An app whose services name `recovery` as the recovery folder (none: recovery is off), and
    /// the host's scripted files and manual jobs.
    pub(super) fn app_in(recovery: Option<&Path>) -> (HaloPdfApp, Arc<ScriptedFiles>, Arc<ManualJobs>) {
        let files = Arc::new(ScriptedFiles::new());
        let jobs = Arc::new(ManualJobs::new());
        let info = AppInfo { id: "halopdf", name: "HaloPDF", version: env!("CARGO_PKG_VERSION") };
        let host = Host::builder(info).jobs(jobs.clone()).files(files.clone()).build();
        let wake = halopdf_host::Wake::none();
        let clipboard = halopdf_desktop::clipboard::Clipboard::new(halopdf_desktop::clipboard::SystemClipboard::new());
        let (intake, _) = halopdf_desktop::open::FileIntake::new(wake.clone());
        let watch = halopdf_desktop::watch::FileWatch::new(wake.clone());
        let services = crate::AppServices::new(wake, clipboard, recovery.map(Path::to_path_buf), intake, watch);
        (HaloPdfApp::with_host(Arc::new(host), services), files, jobs)
    }

    /// The copies in `dir`.
    fn copies(dir: &Path) -> Vec<PathBuf> {
        let read = std::fs::read_dir(dir).unwrap();
        read.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "pdf")).collect()
    }

    fn frame(app: &mut HaloPdfApp, ctx: &egui::Context, now: web_time::Instant) -> Duration {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.autosave_tick(ui.ctx(), now);
        });
        // Headless timer test: acknowledge texture uploads without a GPU backend.
        out.textures_delta.clear();
        // What the frame had written in the background is on disk for the test to look at.
        app.settle_copies();
        out.viewport_output[&egui::ViewportId::ROOT].repaint_delay
    }

    /// An app with a changed document whose recovery folder is held: what is to be written waits until the sender is
    /// dropped or used.
    fn held(dir: &TestDir) -> (HaloPdfApp, halopdf_engine::DocId, std::sync::mpsc::Sender<()>) {
        let (mut app, ..) = app_in(Some(&dir.path().join("recovery")));
        let bytes = app.session.create_blank(200.0, 300.0, 1).unwrap();
        let id = app.session.open_new("Untitled.pdf", bytes).unwrap();
        set_title(&mut app, id, "First");
        app.autosave_now();
        let (release, held) = std::sync::mpsc::channel::<()>();
        let store = app.recovery.clone().unwrap();
        let wait = move |_: &halopdf_desktop::autosave::RecoveryStore| {
            let _ = held.recv();
            None
        };
        writes::of(&store).push(&store, wait, || {});
        (app, id, release)
    }

    fn set_title(app: &mut HaloPdfApp, id: halopdf_engine::DocId, title: &str) {
        app.session.apply(id, halopdf_engine::Edit::SetInfo { key: "Title".into(), value: title.into() }).unwrap();
    }

    /// The titles of the documents in the copies of `dir`.
    fn titles(dir: &TestDir) -> Vec<String> {
        let title = |copy: PathBuf| {
            let mut session = halopdf_engine::Session::new();
            let id = session.open("copy.pdf", None, std::fs::read(copy).unwrap().into(), None).unwrap();
            session.get(id).unwrap().info_value("Title").unwrap_or_default()
        };
        copies(&dir.path().join("recovery")).into_iter().map(title).collect()
    }

    /// Writing a large document and waiting for the disk took the window 0.4 s and more each time. A frame has the copy
    /// written and goes on, the last copy stays until the new one is whole, and no edit made meanwhile is left out.
    #[test]
    fn a_frame_goes_on_while_a_copy_is_written() {
        let dir = TestDir::new();
        let (mut app, id, release) = held(&dir);
        set_title(&mut app, id, "Second");
        let start = web_time::Instant::now();
        app.autosave_pass(start + Duration::from_secs(120));
        assert!(writes::of(app.recovery.as_ref().unwrap()).busy(), "the frame is over, the copy isn't written");
        assert_eq!(titles(&dir), ["First"], "a crash now leaves the last copy");
        set_title(&mut app, id, "Third");
        app.autosave_pass(start + Duration::from_secs(240));
        release.send(()).unwrap();
        app.settle_copies();
        assert_eq!(titles(&dir), ["Second"]);
        app.autosave_pass(start + Duration::from_secs(241));
        assert!(app.autosave.deadline().is_some(), "the edit made meanwhile is due next");
        app.autosave_pass(start + Duration::from_secs(360));
        app.settle_copies();
        assert_eq!(titles(&dir), ["Third"], "what was edited while the copy was written is in the next one");
    }

    /// Saved or closed while its copy is written, a document leaves none behind.
    #[test]
    fn a_document_closed_while_its_copy_is_written_leaves_none() {
        let dir = TestDir::new();
        let (mut app, id, release) = held(&dir);
        set_title(&mut app, id, "Second");
        app.autosave_pass(web_time::Instant::now() + Duration::from_secs(120));
        app.forget_recovery(id);
        assert_eq!(titles(&dir), ["First"], "the window doesn't wait for it either");
        release.send(()).unwrap();
        app.settle_copies();
        assert_eq!(titles(&dir), [""; 0]);
    }

    /// The process ends once the window has closed, so that waits for the copy.
    #[test]
    fn closing_the_window_waits_for_the_copy() {
        let dir = TestDir::new();
        let (mut app, id, release) = held(&dir);
        set_title(&mut app, id, "Second");
        app.autosave_pass(web_time::Instant::now() + Duration::from_secs(120));
        let releasing = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            release.send(()).unwrap();
        });
        app.shutdown_recovery();
        assert_eq!(titles(&dir), ["Second"]);
        releasing.join().unwrap();
    }

    /// A crash in the middle of a write leaves part of the new copy beside the last one, which is the one offered.
    #[test]
    fn a_crash_while_a_copy_is_written_leaves_the_last_one() {
        let dir = TestDir::new();
        let (mut app, id, release) = held(&dir);
        set_title(&mut app, id, "Second");
        drop(release);
        app.settle_copies();
        let folder = dir.path().join("recovery");
        let copy = copies(&folder).remove(0);
        let name = copy.file_name().unwrap().to_string_lossy().into_owned();
        std::fs::write(folder.join(format!(".{name}.4242-0.craft_tmp")), b"%PDF-1.7\nhalf a co").unwrap();
        drop(app);
        let left = halopdf_desktop::autosave::RecoveryStore::open(&folder).unwrap().leftovers();
        assert_eq!(left.iter().map(|entry| &entry.path).collect::<Vec<_>>(), [&copy]);
        assert_eq!(titles(&dir), ["First"]);
    }

    /// #3923 (review on #4327): a copy that is not a regular file is refused before it is
    /// opened. The store lists a FIFO in the recovery folder as an entry, and reading it would
    /// hold the recovery until something wrote to it.
    #[cfg(unix)]
    #[test]
    fn a_snapshot_that_is_not_a_regular_file_is_refused_at_once() {
        use halopdf_desktop::autosave::RecoveryStore;

        let dir = TestDir::new();
        let folder = dir.path().join("recovery");
        let meta = |name: &str| halopdf_desktop::autosave::RecoveryMeta {
            name: name.into(),
            original: None,
            extension: "pdf".into(),
            revision: 1,
            protected: false,
        };
        let first = RecoveryStore::open(&folder).unwrap();
        first.write(1, &meta("fifo.pdf"), b"%PDF-1.7\n").unwrap();
        first.write(2, &meta("folder.pdf"), b"%PDF-1.7\n").unwrap();
        let fifo = folder.join(format!("{}.pdf", first.key(1)));
        let planted = folder.join(format!("{}.pdf", first.key(2)));
        std::fs::remove_file(&fifo).unwrap();
        match std::process::Command::new("mkfifo").arg(&fifo).status() {
            Ok(s) if s.success() => {}
            _ => return, // No mkfifo here: nothing to plant.
        }
        std::fs::remove_file(&planted).unwrap();
        std::fs::create_dir(&planted).unwrap();
        drop(first);
        let entries = RecoveryStore::open(&folder).unwrap().leftovers();
        assert_eq!(entries.len(), 2);
        for entry in entries {
            let (tx, rx) = std::sync::mpsc::channel();
            let path = entry.path.clone();
            std::thread::spawn(move || {
                let _ = tx.send(crate::open_worker::read_recovery_copy(&path).map(|b| b.len()));
            });
            let read = rx.recv_timeout(Duration::from_secs(5)).expect("the read returned instead of waiting on the FIFO");
            assert_eq!(read.map_err(|e| e.kind()), Err(std::io::ErrorKind::InvalidInput), "{}", entry.path.display());
        }
    }

    /// Check that an edit after autosave is not written before its deadline, is written at it
    /// into the same entry, and lets the window sleep after.
    #[test]
    fn second_edit_after_autosave_schedules_next_deadline_and_updates_snapshot() {
        let dir = TestDir::new();
        let (mut app, ..) = app_in(Some(&dir.path().join("recovery")));
        let folder = dir.path().join("recovery");
        let bytes = app.session.create_blank(200.0, 300.0, 1).unwrap();
        let id = app.session.open_new("Untitled.pdf", bytes).unwrap();
        let ctx = egui::Context::default();
        let base = web_time::Instant::now();
        frame(&mut app, &ctx, base);
        frame(&mut app, &ctx, base + Duration::from_secs(60));
        let entries = copies(&folder);
        assert_eq!(entries.len(), 1);
        let copy = entries[0].clone();
        let first = std::fs::read(&copy).unwrap();
        let mut delay = Duration::ZERO;
        for _ in 0..4 {
            delay = frame(&mut app, &ctx, base + Duration::from_secs(61));
        }
        assert_eq!(delay, Duration::MAX);

        app.session.apply(id, halopdf_engine::Edit::SetInfo { key: "Title".into(), value: "Second edit".into() }).unwrap();
        for _ in 0..4 {
            delay = frame(&mut app, &ctx, base + Duration::from_secs(75));
        }
        assert!(delay > Duration::ZERO && delay <= Duration::from_secs(45), "second edit wakes by 120 seconds: {delay:?}");
        assert_eq!(std::fs::read(&copy).unwrap(), first, "editing does not overwrite the snapshot before its deadline");
        frame(&mut app, &ctx, base + Duration::from_secs(119));
        assert_eq!(std::fs::read(&copy).unwrap(), first);
        frame(&mut app, &ctx, base + Duration::from_secs(120));
        assert_eq!(copies(&folder), std::slice::from_ref(&copy), "the same document replaces its existing snapshot");
        let second = std::fs::read(&copy).unwrap();
        assert_ne!(second, first);
        let mut recovered = halopdf_engine::Session::new();
        let restored = recovered.open("Snapshot.pdf", None, second.into(), None).unwrap();
        assert_eq!(recovered.get(restored).unwrap().info_value("Title"), Some("Second edit".into()));
        assert!(app.session.get(id).unwrap().dirty);
        for _ in 0..4 {
            delay = frame(&mut app, &ctx, base + Duration::from_secs(121));
        }
        assert_eq!(delay, Duration::MAX, "the second snapshot also lets the window sleep");
    }

    /// Check that a clean document and a document with recovery disabled never schedule an autosave.
    #[test]
    fn clean_documents_and_disabled_recovery_do_not_schedule_autosave() {
        for recovery_enabled in [false, true] {
            let dir = TestDir::new();
            let folder = dir.path().join("recovery");
            let (mut app, ..) = app_in(recovery_enabled.then_some(folder.as_path()));
            let bytes = app.session.create_blank(200.0, 300.0, 1).unwrap();
            if recovery_enabled {
                app.session.open("Clean.pdf", None, bytes, None).unwrap();
            } else {
                app.session.open_new("Unsaved.pdf", bytes).unwrap();
            }
            let ctx = egui::Context::default();
            let base = web_time::Instant::now();
            let mut delay = Duration::ZERO;
            for _ in 0..4 {
                delay = frame(&mut app, &ctx, base + Duration::from_secs(15));
            }
            assert_eq!(delay, Duration::MAX);
        }
    }
}

#[cfg(test)]
mod sidecar_tests {
    use super::idle_tests::{TestDir, app_in};

    use crate::SaveTarget;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use std::time::Duration;

    /// #3923: a sidecar names a file the user can write (here, one that is not the document's).
    /// After Recover, Save asks where instead of writing that file; the file the user picks is
    /// the document's file from then on.
    #[test]
    fn the_first_save_after_recovering_asks_instead_of_writing_the_sidecars_path() {
        let _ctx = &egui::Context::default();
        let ctx = &egui::Context::default();
        let dir = TestDir::new();
        let folder = dir.path().join("recovery");
        let named = dir.path().join("named.pdf");
        std::fs::write(&named, b"someone else's file").unwrap();
        {
            let (mut crashed, ..) = app_in(Some(&folder));
            let bytes = crashed.session.create_blank(200.0, 300.0, 1).unwrap();
            crashed.open_bytes(ctx, "work.pdf", Some(named.to_string_lossy().into_owned()), bytes.to_vec()).unwrap();
            assert!(crashed.apply_edit(ctx, halopdf_engine::Edit::RotatePages { pages: vec![0], degrees: 90 }));
            crashed.autosave_now();
        }

        let (mut app, files, jobs) = app_in(Some(&folder));
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        assert_eq!(app.recovered.len(), 1);
        let mut h = Harness::builder().with_size(egui::vec2(1200.0, 800.0)).build_eframe(move |cc| {
            crate::HaloPdfApp::install_runtime(&cc.egui_ctx);
            app
        });
        h.run_steps(4);
        h.get_by_label("Recover").click();
        for _ in 0..200 {
            jobs.run_all();
            h.step();
            if h.state().views.len() == 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(h.state().views.len(), 1);
        let chosen = dir.path().join("chosen.pdf");
        files.queue(halopdf_host::Picked::Paths(vec![chosen.clone()]));

        assert!(!h.state_mut().save_active(ctx, SaveTarget::InPlace), "Save asks instead of writing the sidecar's path");
        for _ in 0..20 {
            jobs.run_all();
            h.step();
        }
        // Saves go through the host's files, which hold what is written in memory.
        assert!(files.file(&named).is_none(), "the named file is untouched");
        assert!(files.file(&chosen).expect("the save wrote the chosen file").starts_with(b"%PDF"), "the document went where the user chose");

        // The chosen file is the document's file now: the next Save writes it without asking.
        let ctx_h = h.ctx.clone();
        assert!(h.state_mut().apply_edit(&ctx_h, halopdf_engine::Edit::RotatePages { pages: vec![0], degrees: 90 }));
        assert!(h.state_mut().save_active(ctx, SaveTarget::InPlace));
    }
}
