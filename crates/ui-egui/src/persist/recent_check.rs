//! Recent files whose files are gone leave the list, without the window waiting to find out
//! (#5682).
//!
//! A recent file can be on a network or cloud mount that has stopped answering, where even
//! asking whether the file exists blocks in the kernel, and no timeout can cancel that. So
//! settings keep every recent entry when they load, and one background job per path asks about
//! them once the window is up; each frame only takes the answers it has so far. An entry the job
//! hasn't reached yet, or can't tell about (the mount answers with an error), stays listed and can
//! be opened or removed by hand. A job stuck on a dead mount stays stuck, but nothing waits for it.
//!
//! The same job removes what a save that was cut short left beside the file: the next save of the
//! file would, but there may never be one.

use std::path::{Path, PathBuf};

use halopdf_host::queue::{JobQueue, Priority};

use crate::HaloPdfApp;

/// The recent files restored from settings that haven't been checked yet, and the checks under way.
pub struct RecentCheck {
    /// Paths restored from settings, submitted on the next frame.
    unchecked: Vec<String>,
    /// One job per path; its answer is whether the file is known to be gone.
    checks: JobQueue<String, bool>,
    /// Paths opened while a check was pending: the file is there now, whatever the job found.
    opened: Vec<String>,
    /// The notes of folders that are being written to ([`super::unfinished`]).
    notes: Option<PathBuf>,
    /// They are looked at on the next frame, for what earlier runs left.
    unread: bool,
}

impl RecentCheck {
    /// A check whose jobs run on `checks`.
    pub(crate) fn new(checks: JobQueue<String, bool>) -> Self {
        Self { unchecked: Vec::new(), checks, opened: Vec::new(), notes: None, unread: false }
    }

    /// The same, looking also into the folders that `notes` holds a note of.
    pub(crate) fn noted_in(self, notes: Option<PathBuf>) -> Self {
        Self { unread: notes.is_some(), notes, ..self }
    }

    /// Runs `write`, which writes the file `target` itself instead of through the file service, with a note of its folder.
    pub(crate) fn noting<T>(&self, target: &Path, write: impl FnOnce() -> T) -> T {
        super::unfinished::noted(self.notes.as_deref(), target, write)
    }

    /// Runs the jobs that wait, for a test.
    #[cfg(test)]
    pub(super) fn run_now(&mut self) {
        self.checks.run_inline(10);
    }

    /// Settings just restored these recent files: check them once the window is up.
    pub(crate) fn restored(&mut self, paths: Vec<String>) {
        self.unchecked = paths;
    }

    /// Whether a job is waiting, running or has an answer not yet taken.
    fn pending(&self) -> bool {
        let counts = self.checks.counts();
        counts.queued + counts.running + counts.finished > 0
    }

    /// `path` was just opened: an answer a job gives about it later is out of date.
    pub(crate) fn opened(&mut self, path: &str) {
        if self.pending() || !self.unchecked.is_empty() {
            self.opened.push(path.to_string());
        }
    }
}

/// Whether `path` is known to be gone. Any other answer, an error included, keeps the entry.
fn gone(path: &str) -> bool {
    matches!(std::fs::exists(path), Ok(false))
}

/// How long nobody wrote to the unfinished file of a save before it is taken for abandoned, far
/// longer than any save, in another window or on another computer, takes.
pub(super) const ABANDONED_AFTER: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

/// Whether `name` is one an unfinished save gives its file: `.report.pdf.4242-0.craft_tmp`.
fn is_unfinished(name: &str) -> bool {
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let written = name.strip_prefix('.').and_then(|n| n.strip_suffix(".craft_tmp")).and_then(|n| n.rsplit_once('.'));
    written.is_some_and(|(file, writer)| !file.is_empty() && writer.split_once('-').is_some_and(|(pid, n)| number(pid) && number(n)))
}

/// Removes the unfinished files that saves cut short left in the folder of `path`, those of files
/// saved there under other names too. Best effort: they only take up room.
fn remove_unfinished(path: &str) {
    if let Some(folder) = Path::new(path).parent() {
        remove_unfinished_in(folder);
    }
}

/// Removes them in `folder`, and says how many may still be written to; `None` when it can't be looked into.
pub(super) fn remove_unfinished_in(folder: &Path) -> Option<usize> {
    /// A folder with more than this many files is not looked through to the end.
    const MAX_ENTRIES: usize = 10_000;
    let entries = std::fs::read_dir(folder).ok()?;
    let mut left = 0;
    for entry in entries.take(MAX_ENTRIES).flatten().filter(|entry| entry.file_name().to_str().is_some_and(is_unfinished)) {
        // Of a link, this is the link itself, which no save makes.
        let unused = entry.metadata().ok().filter(std::fs::Metadata::is_file).and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok());
        let removed = unused.is_some_and(|time| time >= ABANDONED_AFTER) && std::fs::remove_file(entry.path()).is_ok();
        left += usize::from(!removed);
    }
    Some(left)
}

impl HaloPdfApp {
    /// Start checking the recent files restored from settings, and drop the ones found gone so
    /// far (called each frame).
    pub(crate) fn check_restored_recent(&mut self) {
        let paths = std::mem::take(&mut self.recent_check.unchecked);
        if std::mem::take(&mut self.recent_check.unread)
            && let Some(notes) = self.recent_check.notes.clone()
        {
            self.recent_check.checks.submit(notes.to_string_lossy().into_owned(), Priority::BACKGROUND, move |_| {
                super::unfinished::clear(&notes);
                false
            });
        }
        for path in paths {
            let asked = path.clone();
            self.recent_check.checks.submit(path, Priority::BACKGROUND, move |_| {
                remove_unfinished(&asked);
                gone(&asked)
            });
        }
        while let Some(answer) = self.recent_check.checks.try_recv() {
            // A file opened since the check began is there, whatever the job found.
            if answer.result && !self.recent_check.opened.contains(&answer.key) {
                // A favourite stays listed: the user put it there, and its drive may only be away.
                self.recent.retain(|r| r.favorite || r.path != answer.key);
            }
        }
        if !self.recent_check.pending() {
            self.recent_check.opened.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use halopdf_host::queue::QueueOptions;
    use halopdf_host::{ManualJobs, Wake};

    use super::*;

    /// A file opened after its job found it gone, but before that answer was taken, stays listed
    /// (CodeRabbit on #5692).
    #[test]
    fn a_file_opened_while_the_check_is_pending_stays() {
        let mut app = HaloPdfApp::for_unit_tests();
        // No lanes: a job runs only when the test runs it.
        let queue = JobQueue::new(Arc::new(ManualJobs::new()), Wake::none(), QueueOptions { lanes: 0, ..QueueOptions::default() });
        app.recent_check = RecentCheck::new(queue);
        app.recent = vec![crate::state::RecentFile { name: "a.pdf".into(), path: "/gone/a.pdf".into(), pages: 1, ..Default::default() }];
        app.recent_check.restored(vec!["/gone/a.pdf".into()]);
        app.check_restored_recent();
        app.recent_check.opened("/gone/a.pdf");
        assert_eq!(app.recent_check.checks.run_inline(10), 1);
        app.check_restored_recent();
        assert_eq!(app.recent.len(), 1, "the reopened file stays");
        assert!(app.recent_check.opened.is_empty());
        // Without the open, the answer removes it.
        app.recent_check.restored(vec!["/gone/a.pdf".into()]);
        app.check_restored_recent();
        app.recent_check.checks.run_inline(10);
        app.check_restored_recent();
        assert!(app.recent.is_empty());
    }

    /// A save cut short left its unfinished file for good beside a document that wasn't saved again.
    #[test]
    fn what_a_save_cut_short_left_beside_a_recent_file_goes() {
        let dir = std::env::temp_dir().join(format!("halopdf-unfinished-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let old = std::time::SystemTime::now() - 2 * ABANDONED_AFTER;
        let write = |name: &str, at: std::time::SystemTime| {
            let file = std::fs::File::create(dir.join(name)).unwrap();
            file.set_modified(at).unwrap();
        };
        for name in [".report.pdf.4242-0.craft_tmp", ".第一章.pdf.7-12.craft_tmp"] {
            write(name, old);
        }
        let kept = ["report.pdf", ".report.pdf.4242-0.craft_tmp.pdf", ".report.pdf.craft_tmp", "report.pdf.4242-0.craft_tmp", ".4242-0.craft_tmp"];
        kept.iter().for_each(|name| write(name, old));
        // Another window is saving.
        write(".report.pdf.4243-0.craft_tmp", std::time::SystemTime::now());

        let mut app = HaloPdfApp::for_unit_tests();
        let queue = JobQueue::new(Arc::new(ManualJobs::new()), Wake::none(), QueueOptions { lanes: 0, ..QueueOptions::default() });
        app.recent_check = RecentCheck::new(queue);
        app.recent_check.restored(vec![dir.join("report.pdf").to_string_lossy().into_owned(), "/gone/a.pdf".into()]);
        app.check_restored_recent();
        app.recent_check.checks.run_inline(10);
        let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        let mut expected: Vec<&str> = kept.into_iter().chain([".report.pdf.4243-0.craft_tmp"]).collect();
        expected.sort_unstable();
        assert_eq!(left, expected);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_a_path_known_to_be_missing_is_gone() {
        let dir = std::env::temp_dir().join(format!("halopdf-recent-check-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let here = dir.join("here.pdf");
        std::fs::write(&here, b"%PDF-1.7").unwrap();
        assert!(!gone(&here.to_string_lossy()));
        assert!(gone(&dir.join("missing.pdf").to_string_lossy()));
        // A path that can't be asked about (here: one with a NUL) is not known to be gone.
        assert!(!gone("bad\0path.pdf"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
