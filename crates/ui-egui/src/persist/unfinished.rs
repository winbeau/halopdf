//! The folders files are being written to, noted while they are. A save that is cut short leaves its unfinished file beside
//! the file it was to become; the check of the recent files ([`super::recent_check`]) removes those, but a folder that was
//! saved to for the first time holds no recent file. The note a cut-short save leaves says where to look.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use halopdf_host::{FileError, Files, PickId, PickRequest, Picked};

use super::recent_check::remove_unfinished_in;

/// How long a note is kept for a folder that can't be looked into, such as one on a drive that isn't connected.
const KEPT: Duration = Duration::from_secs(90 * 24 * 60 * 60);

/// Where the notes are: beside the recovery folder `recovery`.
pub(crate) fn notes_beside(recovery: &Path) -> PathBuf {
    recovery.with_file_name("Unfinished saves")
}

/// The note that a file is being written to a folder, there until this is dropped.
struct Note(Option<PathBuf>);

impl Note {
    /// Best effort: the file is written whether it can be noted or not.
    fn new(notes: &Path, target: &Path) -> Self {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let write = || {
            let folder = std::path::absolute(target.parent()?).ok()?;
            std::fs::create_dir_all(notes).ok()?;
            let note = notes.join(format!("{}-{}.txt", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
            std::fs::write(&note, folder.to_str()?).ok()?;
            Some(note)
        };
        Note(write())
    }
}

impl Drop for Note {
    fn drop(&mut self) {
        if let Some(note) = &self.0 {
            let _ = std::fs::remove_file(note);
        }
    }
}

/// Runs `write`, which writes the file `target`, with a note in `notes` of its folder until it is done.
pub(crate) fn noted<T>(notes: Option<&Path>, target: &Path, write: impl FnOnce() -> T) -> T {
    let _note = notes.map(|notes| Note::new(notes, target));
    write()
}

/// The file service `files`, with a note in `notes` of each folder while it writes there.
pub(crate) struct NotedFiles<F> {
    pub(crate) files: F,
    pub(crate) notes: Option<PathBuf>,
}

impl<F: Files> Files for NotedFiles<F> {
    fn write(&self, path: &Path, bytes: &[u8]) -> Result<(), FileError> {
        noted(self.notes.as_deref(), path, || self.files.write(path, bytes))
    }

    fn pick(&self, request: PickRequest) -> PickId {
        self.files.pick(request)
    }

    fn take_answer(&self, id: PickId) -> Option<Picked> {
        self.files.take_answer(id)
    }

    fn forget(&self, id: PickId) {
        self.files.forget(id);
    }

    fn pick_pending(&self) -> bool {
        self.files.pick_pending()
    }

    fn read(&self, path: &Path) -> Result<Vec<u8>, FileError> {
        self.files.read(path)
    }

    fn exists(&self, path: &Path) -> bool {
        self.files.exists(path)
    }

    fn last_folder(&self, purpose: &str) -> Option<PathBuf> {
        self.files.last_folder(purpose)
    }

    fn save(&self, request: PickRequest, bytes: Vec<u8>) -> PickId {
        self.files.save(request, bytes)
    }

    fn answer_next(&self, picked: Picked) -> Result<(), FileError> {
        self.files.answer_next(picked)
    }
}

/// Removes the unfinished files in the folders the notes in `notes` name, and the notes with them. A folder that still has
/// one, as a save under way does, keeps its note.
pub(super) fn clear(notes: &Path) {
    /// More notes than so many cut-short saves leave are looked at in later runs.
    const MAX_NOTES: usize = 1000;
    let Ok(entries) = std::fs::read_dir(notes) else { return };
    for entry in entries.take(MAX_NOTES).flatten().filter(|entry| entry.file_name().to_str().is_some_and(is_note)) {
        let age = entry.metadata().ok().filter(std::fs::Metadata::is_file).and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok());
        // A young one may be of another window that has yet to create its file.
        let Some(age) = age.filter(|age| *age >= super::recent_check::ABANDONED_AFTER) else { continue };
        let folder = std::fs::read_to_string(entry.path()).ok().map(PathBuf::from).filter(|folder| folder.is_absolute());
        let left = folder.map(|folder| remove_unfinished_in(&folder));
        if matches!(left, None | Some(Some(0))) || age >= KEPT {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Whether `name` is one [`Note::new`] gives.
fn is_note(name: &str) -> bool {
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    name.strip_suffix(".txt").and_then(|n| n.split_once('-')).is_some_and(|(pid, n)| number(pid) && number(n))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::SystemTime;

    use halopdf_host::queue::{JobQueue, QueueOptions};
    use halopdf_host::{ManualJobs, NoPickFiles, Wake};

    use super::super::recent_check::{ABANDONED_AFTER, RecentCheck};
    use super::*;

    fn temporary(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("halopdf-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    /// A file last written to long ago.
    fn old(path: &Path, text: &str) {
        std::fs::write(path, text).unwrap();
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(SystemTime::now() - 2 * ABANDONED_AFTER).unwrap();
    }

    /// The app is told of the folder while it writes there, and only then.
    #[test]
    fn a_folder_is_noted_while_a_file_is_written_there() {
        let dir = temporary("noted");
        let notes = notes_beside(&dir.join("Recovery"));
        let files = NotedFiles { files: NoPickFiles::default(), notes: Some(notes.clone()) };
        let target = dir.join("new.pdf");
        assert!(files.write(&target, b"%PDF-1.7").is_ok());
        assert!(files.write(&dir.join("missing/new.pdf"), b"%PDF-1.7").is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"%PDF-1.7");
        assert_eq!(names(&notes), [""; 0], "written or refused, no note is left");
        noted(Some(&notes), &target, || {
            let [note] = names(&notes).try_into().unwrap();
            assert!(is_note(&note));
            assert_eq!(std::fs::read_to_string(notes.join(note)).unwrap(), dir.to_str().unwrap());
        });
        assert_eq!(names(&notes), [""; 0]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Save As into a folder nothing was opened from, cut short: the next start removes what it left there.
    #[test]
    fn what_a_save_cut_short_left_in_a_new_folder_goes() {
        let dir = temporary("cut-short");
        let (notes, folder, busy) = (dir.join("notes"), dir.join("folder"), dir.join("busy"));
        for made in [&notes, &folder, &busy] {
            std::fs::create_dir_all(made).unwrap();
        }
        old(&folder.join(".report.pdf.4242-0.craft_tmp"), "%PDF");
        old(&folder.join("report.pdf"), "%PDF");
        old(&notes.join("4242-0.txt"), folder.to_str().unwrap());
        // Another window is saving there now, and one has only just begun.
        std::fs::write(busy.join(".large.pdf.4243-0.craft_tmp"), "%PDF").unwrap();
        old(&notes.join("4243-0.txt"), busy.to_str().unwrap());
        std::fs::write(notes.join("4244-0.txt"), folder.to_str().unwrap()).unwrap();
        // A drive that isn't connected, and what is no note.
        old(&notes.join("4245-0.txt"), dir.join("away").to_str().unwrap());
        old(&notes.join("readme.txt"), folder.to_str().unwrap());

        let mut app = crate::HaloPdfApp::for_unit_tests();
        let queue = JobQueue::new(Arc::new(ManualJobs::new()), Wake::none(), QueueOptions { lanes: 0, ..QueueOptions::default() });
        app.recent_check = RecentCheck::new(queue).noted_in(Some(notes.clone()));
        app.check_restored_recent();
        app.recent_check.run_now();
        app.check_restored_recent();
        assert_eq!(names(&folder), ["report.pdf"]);
        assert_eq!(names(&busy), [".large.pdf.4243-0.craft_tmp"]);
        assert_eq!(names(&notes), ["4243-0.txt", "4244-0.txt", "4245-0.txt", "readme.txt"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
