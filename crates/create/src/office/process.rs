//! Converters run as separate processes: a private folder for each run, a time limit, and a limit
//! on what it may write.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use super::{MAX_PDF, OfficeProblem, Program};

/// A private temporary folder, removed (with everything in it) when dropped.
pub(super) struct WorkDir(pub(super) PathBuf);

impl WorkDir {
    pub(super) fn new() -> std::io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
        let dir = std::env::temp_dir().join(format!("halopdf-office-{}-{n}-{nanos}", std::process::id()));
        // Not recursive: a folder that already exists is not ours. Owner-only on Unix, where the
        // temporary folder is shared: the document and its PDF are not for other users.
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(super) enum Run {
    Exited(ExitStatus),
    TimedOut,
    /// The watched folder grew past its limit while the command ran.
    TooLarge,
    /// The caller asked for it to stop.
    Stopped,
}

/// The bytes in the files directly inside `dir` (LibreOffice writes its one output there).
/// Anything unreadable counts as nothing, and the sum saturates. Each size is read from the
/// file itself: on Windows a directory listing keeps the old size while a process still
/// has the file open for writing.
pub(super) fn folder_size(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries
        .flatten()
        .filter_map(|entry| std::fs::symlink_metadata(entry.path()).ok())
        .filter(|meta| meta.is_file())
        .fold(0u64, |sum, meta| sum.saturating_add(meta.len()))
}

/// Run `command` to completion, killing it and every process it started once `timeout`
/// passes, once `stop` says so, or once the files in `watch`'s folder add up to more than its limit (so a
/// document that converts to an enormous PDF can't fill the disk before it is checked).
/// `soffice` hands the conversion to its own child, `soffice.bin`, which would
/// otherwise outlive the kill, holding the profile folder and its memory.
pub(super) fn run_limited(mut command: Command, timeout: Duration, watch: Option<(&Path, u64)>, stop: &dyn Fn() -> bool) -> std::io::Result<Run> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Its own process group, so the whole group can be stopped together.
        command.process_group(0);
    }
    let mut child = command.spawn()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(Run::Exited(status)),
            Ok(None) => {}
            Err(error) => {
                kill_tree(&mut child);
                return Err(error);
            }
        }
        if watch.is_some_and(|(dir, limit)| folder_size(dir) > limit) {
            kill_tree(&mut child);
            return Ok(Run::TooLarge);
        }
        if stop() {
            kill_tree(&mut child);
            return Ok(Run::Stopped);
        }
        if start.elapsed() >= timeout {
            kill_tree(&mut child);
            return Ok(Run::TimedOut);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The PDF `program` wrote at `path`.
pub(super) fn read_pdf(path: &Path, program: Program) -> Result<Vec<u8>, OfficeProblem> {
    let size = std::fs::metadata(path).map_err(|_| OfficeProblem::NoPdf(program))?.len();
    if size > MAX_PDF {
        return Err(OfficeProblem::TooLarge(MAX_PDF >> 20));
    }
    let bytes = std::fs::read(path).map_err(|e| OfficeProblem::Local(format!("couldn't read the converted PDF: {e}")))?;
    if bytes.starts_with(b"%PDF-") { Ok(bytes) } else { Err(OfficeProblem::NoPdf(program)) }
}

/// Kill `child` and every process it started, then reap it.
fn kill_tree(child: &mut Child) {
    #[cfg(unix)]
    {
        use rustix::process::{Pid, Signal, kill_process_group};
        // The group `process_group(0)` made has the child's id.
        if let Some(group) = i32::try_from(child.id()).ok().and_then(Pid::from_raw) {
            let _ = kill_process_group(group, Signal::KILL);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Stdio;
        // `/T` walks the tree from the child's id, so it runs while the child is still alive.
        // Windows' own copy, not whatever `taskkill` the PATH finds first.
        let taskkill = std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from("taskkill.exe"), |root| PathBuf::from(root).join("System32").join("taskkill.exe"));
        let _ = Command::new(taskkill)
            .args(["/T", "/F", "/PID", &child.id().to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            // CREATE_NO_WINDOW, as for LibreOffice itself.
            .creation_flags(0x0800_0000)
            .status();
    }
    // The child itself, if the tree kill couldn't reach it.
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::super::tests::DOCX_HEAD;
    use super::*;

    #[test]
    fn a_converter_that_hangs_is_stopped() {
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command.args(["--ignored", "--exact", "office::process::tests::sleeps_for_a_minute", "--nocapture"]);
        command.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        let started = std::time::Instant::now();
        assert!(matches!(run_limited(command, Duration::from_millis(500), None, &|| false), Ok(Run::TimedOut)));
        assert!(started.elapsed() < Duration::from_secs(30));
    }

    #[test]
    fn a_converter_is_stopped_as_soon_as_it_is_cancelled() {
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command.args(["--ignored", "--exact", "office::process::tests::sleeps_for_a_minute", "--nocapture"]);
        command.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        let started = std::time::Instant::now();
        let cancelled = || started.elapsed() > Duration::from_millis(300);
        assert!(matches!(run_limited(command, Duration::from_secs(60), None, &cancelled), Ok(Run::Stopped)));
        assert!(started.elapsed() < Duration::from_secs(30));
    }

    /// The stand-in for a LibreOffice that never finishes (run only by the tests above).
    #[test]
    #[ignore]
    fn sleeps_for_a_minute() {
        std::thread::sleep(Duration::from_secs(60));
    }

    /// Where the stand-ins below write their heartbeat.
    const HEARTBEAT: &str = "HALOPDF_TEST_OFFICE_HEARTBEAT";

    /// This test binary run as one of its own ignored tests, with the heartbeat file set.
    fn stand_in(test: &str, heartbeat: &Path) -> std::process::Command {
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command.args(["--ignored", "--exact", test, "--nocapture"]).env(HEARTBEAT, heartbeat);
        command.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        command
    }

    /// `soffice` starts `soffice.bin` as its own child: a timeout must stop both, or the
    /// child keeps running, holding the profile folder.
    #[test]
    fn a_timeout_stops_the_processes_the_converter_started() {
        let work = WorkDir::new().unwrap();
        let heartbeat = work.0.join("heartbeat");
        let parent = stand_in("office::process::tests::starts_a_child_that_keeps_beating", &heartbeat);
        assert!(matches!(run_limited(parent, Duration::from_secs(5), None, &|| false), Ok(Run::TimedOut)));
        let beats = || std::fs::metadata(&heartbeat).map_or(0, |m| m.len());
        // A killed process may take a moment to go.
        std::thread::sleep(Duration::from_millis(300));
        let after_kill = beats();
        assert!(after_kill > 0, "the grandchild started and was beating before the timeout");
        std::thread::sleep(Duration::from_secs(1));
        assert_eq!(beats(), after_kill, "the grandchild was stopped with its parent");
    }

    /// The stand-in for `soffice`: starts [`beats_until_stopped`] and waits (run only by the
    /// test above).
    #[test]
    #[ignore]
    fn starts_a_child_that_keeps_beating() {
        let Some(heartbeat) = std::env::var_os(HEARTBEAT) else { return };
        let mut child = stand_in("office::process::tests::beats_until_stopped", Path::new(&heartbeat)).spawn().unwrap();
        std::thread::sleep(Duration::from_secs(60));
        let _ = child.kill();
        let _ = child.wait();
    }

    /// The stand-in for `soffice.bin`: appends to the heartbeat file every 50 ms for a minute.
    #[test]
    #[ignore]
    fn beats_until_stopped() {
        use std::io::Write;
        let Some(heartbeat) = std::env::var_os(HEARTBEAT) else { return };
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(heartbeat).unwrap();
        for _ in 0..1200 {
            file.write_all(b".").unwrap();
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Where the stand-in below writes.
    const FILL_DIR: &str = "HALOPDF_TEST_OFFICE_FILL_DIR";

    /// A converter that writes without end is stopped as soon as its output passes the
    /// limit, not after it has run out its time.
    #[test]
    fn a_converter_whose_output_grows_past_the_limit_is_stopped() {
        let work = WorkDir::new().unwrap();
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command.args(["--ignored", "--exact", "office::process::tests::writes_without_end", "--nocapture"]).env(FILL_DIR, &work.0);
        command.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        let limit = 256 * 1024;
        let started = std::time::Instant::now();
        let run = run_limited(command, Duration::from_secs(60), Some((&work.0, limit)), &|| false);
        assert!(matches!(run, Ok(Run::TooLarge)), "stopped for size, not for time");
        assert!(started.elapsed() < Duration::from_secs(30), "stopped long before the timeout");
        // A killed process may take a moment to go; after that nothing is written.
        std::thread::sleep(Duration::from_millis(300));
        let after_kill = folder_size(&work.0);
        assert!(after_kill > limit, "the stand-in had written past the limit");
        std::thread::sleep(Duration::from_secs(1));
        assert_eq!(folder_size(&work.0), after_kill, "the converter was stopped");
    }

    /// The stand-in for a LibreOffice that fills the disk: 64 KiB every 10 ms for a minute
    /// (run only by the test above).
    #[test]
    #[ignore]
    fn writes_without_end() {
        use std::io::Write;
        let Some(dir) = std::env::var_os(FILL_DIR) else { return };
        let mut file = std::fs::File::create(Path::new(&dir).join("document.pdf")).unwrap();
        let chunk = vec![0u8; 64 * 1024];
        for _ in 0..6000 {
            file.write_all(&chunk).unwrap();
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_folder_that_cannot_be_read_counts_as_empty() {
        assert_eq!(folder_size(&std::env::temp_dir().join("halopdf-no-such-folder")), 0);
    }

    /// The temporary folder holds a confidential document and its PDF: on Unix only the owner
    /// may enter it.
    #[cfg(unix)]
    #[test]
    fn the_temporary_folder_is_private_to_its_owner() {
        use std::os::unix::fs::PermissionsExt;
        let work = WorkDir::new().unwrap();
        let mode = std::fs::metadata(&work.0).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "{mode:o}");
    }

    #[test]
    fn temporary_folders_are_removed_with_their_contents() {
        let work = WorkDir::new().unwrap();
        let other = WorkDir::new().unwrap();
        assert_ne!(work.0, other.0);
        let dir = work.0.clone();
        std::fs::create_dir_all(dir.join("profile").join("user")).unwrap();
        std::fs::write(dir.join("document.docx"), DOCX_HEAD).unwrap();
        drop(work);
        assert!(!dir.exists());
    }
}
