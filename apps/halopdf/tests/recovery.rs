//! The desktop app keeps recovery copies of unsaved changes, and offers them after a crash.
//!
//! The program itself opens its window before it builds the app, so the test runs what it builds the app with
//! (`HaloPdfApp::new`, over the desktop's own services) in processes of its own: this test program started again, with a
//! home folder of its own. Nothing is shown, and the user's folders are never touched.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use halopdf_desktop::autosave::RecoveryStore;
use halopdf_engine::Edit;
use halopdf_ui_egui::HaloPdfApp;

/// Names the part a process started by the test plays. Unset in an ordinary run, where those tests have nothing to do.
const PART: &str = "HALOPDF_RECOVERY_TEST";

/// How a process that stands for a crashed app ends: no destructor and no shutdown of the app runs.
const CRASHED: i32 = 77;

/// A home folder of the test's own.
struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("halopdf-crash-recovery-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    /// Where the app keeps recovery copies for the user of this home folder.
    fn recovery(&self) -> PathBuf {
        if cfg!(target_os = "macos") {
            self.0.join("Library/Application Support/HaloPDF/Recovery")
        } else if cfg!(windows) {
            self.0.join("Local").join("HaloPDF").join("Recovery")
        } else {
            self.0.join("state/halopdf/Recovery")
        }
    }

    /// Runs the test `name` of this program for the user of this home folder; its exit code and what it printed.
    fn run(&self, name: &str) -> (Option<i32>, String) {
        let out = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name, "--nocapture"])
            .env(PART, name)
            .env("HOME", &self.0)
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .env("XDG_STATE_HOME", self.0.join("state"))
            .env("XDG_DATA_HOME", self.0.join("data"))
            .env("XDG_CACHE_HOME", self.0.join("cache"))
            .env("APPDATA", self.0.join("Roaming"))
            .env("LOCALAPPDATA", self.0.join("Local"))
            .env_remove("HALOPDF_CONFIG_DIR")
            .output()
            .unwrap();
        (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn plays(name: &str) -> bool {
    std::env::var(PART).is_ok_and(|part| part == name)
}

fn copies(dir: &Path) -> usize {
    std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "pdf")).count()
}

/// macOS kept no recovery folder at all: autosave was off, and a crash lost every unsaved change.
#[test]
fn unsaved_changes_survive_a_crash() {
    let home = Home::new();
    let (code, said) = home.run("part_one_edits_and_crashes");
    assert_eq!(code, Some(CRASHED), "{said}");
    assert_eq!(copies(&home.recovery()), 1, "the unsaved document is in {}: {said}", home.recovery().display());
    {
        let store = RecoveryStore::open(home.recovery()).unwrap();
        let left = store.leftovers();
        assert_eq!(left.iter().map(|e| e.meta.name.as_str()).collect::<Vec<_>>(), ["report.pdf"], "the crashed run left it to offer");
    }
    let (code, said) = home.run("part_two_offers_the_copy");
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("recovered report.pdf"), "the next run played its part: {said}");
}

/// Part one: a document is changed, the change is autosaved, and the process ends without the app closing.
#[test]
fn part_one_edits_and_crashes() {
    if !plays("part_one_edits_and_crashes") {
        return;
    }
    let ctx = egui::Context::default();
    let mut app = HaloPdfApp::new(&ctx);
    let bytes = app.session.create_blank(200.0, 300.0, 2).unwrap();
    app.open_bytes(&ctx, "report.pdf", None, bytes.to_vec()).unwrap();
    assert!(app.apply_edit(&ctx, Edit::SetInfo { key: "Title".into(), value: "Unsaved title".into() }));
    app.autosave_now();
    std::process::exit(CRASHED);
}

/// Part two: the next run offers the copy, and Recover brings the change back.
#[test]
fn part_two_offers_the_copy() {
    if !plays("part_two_offers_the_copy") {
        return;
    }
    let mut h = Harness::builder().with_size(egui::vec2(1200.0, 800.0)).build_eframe(|cc| {
        let spec = halopdf_ui::InstallSpec::new(halopdf_host::target::ShellInfo::default(), std::sync::Arc::new(halopdf_window::system::NoWindows));
        halopdf_ui::shell::embed::install(&cc.egui_ctx, spec, &halopdf_ui_egui::fonts::ui_fonts(halopdf_ui_egui::i18n::Lang::EN)).unwrap();
        let mut app = HaloPdfApp::new(&cc.egui_ctx);
        app.set_option(&cc.egui_ctx, "language", "en").unwrap();
        app
    });
    h.run_steps(4);
    h.get_by_label("Recover").click();
    let deadline = Instant::now() + Duration::from_secs(60);
    while h.state().views.is_empty() {
        assert!(Instant::now() < deadline, "the copy didn't open");
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    let app = h.state();
    let doc = app.session.get(app.views[0].id).unwrap();
    assert_eq!(doc.info_value("Title").as_deref(), Some("Unsaved title"));
    assert!(doc.dirty, "it is still to be saved");
    println!("recovered {}", doc.name);
}
