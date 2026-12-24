//! Panics: a panic anywhere (UI pass, frame workers, background jobs) is logged with its thread
//! and location, written to a crash log with a backtrace, and kept for the app's error window.
//!
//! Code returns errors and never panics; this is the net for one that escapes anyway. Without it
//! a panic on the UI thread closes a desktop launch silently, and one in a worker leaves a view
//! blank with no trace. [`catch`] turns a panic inside an import, an export or a command into an
//! error the app shows, so the open documents stay in place.
//!
//! The crash log is `<dir>/crash-<days since 1970>.log`, appended to, one entry per panic:
//! `=== <App> <version> (unix <secs>)`, the summary, the backtrace. On the web there is no file;
//! the previous hook still prints to the browser console. Text a panic message quotes between
//! backticks is left out everywhere the message goes: it can be the user's writing.
//!
//! ```ignore
//! crash::install("PhotoCraft", env!("CARGO_PKG_VERSION"), Some(log_dir));
//! let opened = crash::catch(|| import(path))
//!     .unwrap_or_else(|_| Err(t("Open failed with an internal error (logged); your open documents are unchanged")));
//! if let Some(summary) = crash::take_last() { error_window.show(summary); }
//! ```

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

/// The app name, version and crash log directory the hook reads.
#[cfg_attr(target_arch = "wasm32", allow(dead_code, reason = "the file side is native only"))]
struct State {
    app: &'static str,
    version: &'static str,
    dir: Option<PathBuf>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// A poisoned lock is taken over: the hook runs while panicking and must not panic itself.
fn lock<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(not(target_arch = "wasm32"))]
fn unix_secs() -> u64 {
    (crate::clock::unix_ms() / 1000.0) as u64
}

#[cfg(not(target_arch = "wasm32"))]
fn write_log(summary: &str) {
    use std::io::Write;
    let Some(path) = log_path() else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let (app, version) = lock(&STATE).as_ref().map_or(("app", ""), |s| (s.app, s.version));
    let backtrace = std::backtrace::Backtrace::force_capture();
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "=== {app} {version} (unix {})\n{summary}\n{backtrace}\n", unix_secs());
    }
}

#[cfg(target_arch = "wasm32")]
fn write_log(_summary: &str) {}

/// Today's crash log file, when [`install`] was given a directory.
pub fn log_path() -> Option<PathBuf> {
    // filmcraft: crates/ui-egui/src/crash.rs:55
    #[cfg(not(target_arch = "wasm32"))]
    {
        let dir = lock(&STATE).as_ref()?.dir.clone()?;
        Some(dir.join(format!("crash-{}.log", unix_secs() / 86_400)))
    }
    #[cfg(target_arch = "wasm32")]
    None
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "crash_tests.rs"]
mod crash_tests;
