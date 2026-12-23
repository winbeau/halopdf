//! PowerPoint, driven with AppleScript to export a private copy of a document as PDF.
//!
//! The user may be working in the same program, so: only our own copy is opened and closed, the
//! program is never quit, and a document the user has open with unsaved changes stops the
//! conversion instead of giving a PDF of an old version. The copy lies in one folder, always the
//! same, because the program asks the user for access folder by folder and remembers the answer.
//! One conversion runs at a time, over all windows of HaloPDF; the others wait their turn.
//!
//! The way of driving PowerPoint follows `native_export` and `export_workspace` of PPTX Precise for
//! Mac 1.2.0, Copyright (c) 2026 Wenbiao Zhao, MIT (licenses/pptx-precise-mac/LICENSE).

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use super::process::{Run, folder_size, read_pdf, run_limited};
use super::{Follow, MAX_PDF, OfficeProblem, Program, Step};

const POWERPOINT: &str = include_str!("powerpoint.applescript");
const CLOSE: &str = include_str!("close.applescript");

/// How long a document may take: a long presentation does take minutes, and the first time the user
/// has to find the question about the folder.
const TIMEOUT: Duration = Duration::from_secs(300);
/// The script gives up a little earlier than it is stopped, to close its document itself.
const HEAD_START: Duration = Duration::from_secs(5);
/// How long a stopped conversion's document is looked for: the program may still be opening it, and
/// takes no other orders meanwhile. Without the lock file of an open document, only the first.
const CLOSING: [Duration; 2] = [Duration::from_secs(10), Duration::from_secs(60)];

/// Our files in the work folder. The program puts a lock file beside each, which begins with `~$`,
/// sometimes in place of the first two letters: the mark is what is left of both.
const PREFIX: &str = "HaloPDF-";
const MARK: &str = "loPDF-";

/// Whether `program` is in one of the folders for programs.
pub(super) fn is_installed(program: Program) -> bool {
    let app = format!("Microsoft {}.app", program.name());
    let home = std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Applications"));
    cfg!(target_os = "macos") && [Some(PathBuf::from("/Applications")), home].into_iter().flatten().any(|folder| folder.join(&app).is_dir())
}

/// Where conversions happen, and with what.
#[derive(Clone)]
pub(super) struct Office {
    /// The program that runs AppleScript.
    script: PathBuf,
    /// The folder the documents are copied into.
    work: PathBuf,
    timeout: Duration,
}

impl Office {
    /// The one for this user.
    pub fn here() -> Result<Self, OfficeProblem> {
        let home = std::env::var_os("HOME").ok_or_else(|| OfficeProblem::Local("there is no home folder".into()))?;
        let work = PathBuf::from(home).join("Library/Application Support/HaloPDF/Office/Work");
        Ok(Self { script: PathBuf::from("/usr/bin/osascript"), work, timeout: TIMEOUT })
    }

    /// Has `program` make the PDF of `bytes`, a document of the format `extension`. `original` is
    /// where the user has it.
    pub fn export(
        &self,
        program: Program,
        bytes: &[u8],
        extension: &str,
        original: Option<&Path>,
        follow: Follow<'_>,
    ) -> Result<Vec<u8>, OfficeProblem> {
        let turn = self.turn(follow)?;
        (follow.step)(Step::Converting(program));
        self.clear();
        let copy = self.copy(bytes, extension)?;
        let pdf = copy.with_extension("pdf");
        let original = original.map(|p| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())).unwrap_or_default();
        let wait = self.timeout.saturating_sub(HEAD_START).max(Duration::from_secs(1)).as_secs().to_string();
        let mut command = Command::new(&self.script);
        // What the script works on are its arguments, never part of its text.
        command.arg("-e").arg(POWERPOINT).arg(&copy).arg(&pdf).arg(&original).arg(wait).arg(extension);
        let (ran, killed) = self.run(program, command, follow.cancelled);
        let result = ran.and_then(|()| read_pdf(&pdf, program));
        if killed {
            // The script could not close its document.
            self.close_later(copy, turn);
        } else {
            self.clear();
        }
        result
    }

    /// Runs a script to its end and says what went wrong, and whether it had to be stopped.
    fn run(&self, program: Program, mut command: Command, stop: &dyn Fn() -> bool) -> (Result<(), OfficeProblem>, bool) {
        let errors = self.work.join(format!("{PREFIX}errors.txt"));
        let log = match File::create(&errors) {
            Ok(log) => log,
            Err(e) => return (Err(local(&e)), false),
        };
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(log);
        // The folder holds the document already: what the PDF adds is limited.
        let limit = folder_size(&self.work).saturating_add(MAX_PDF);
        match run_limited(command, self.timeout, Some((&self.work, limit)), stop) {
            Ok(Run::Exited(status)) if status.success() => (Ok(()), false),
            Ok(Run::Exited(_)) => {
                let mut text = Vec::new();
                let _ = File::open(&errors).and_then(|f| f.take(64 * 1024).read_to_end(&mut text));
                (Err(problem(program, &String::from_utf8_lossy(&text), self.timeout)), false)
            }
            Ok(Run::TimedOut) => (Err(OfficeProblem::TimedOut(program, self.timeout.as_secs())), true),
            Ok(Run::TooLarge) => (Err(OfficeProblem::TooLarge(MAX_PDF >> 20)), true),
            Ok(Run::Stopped) => (Err(OfficeProblem::Cancelled), true),
            Err(e) => (Err(OfficeProblem::NotStarted(program, e.to_string())), false),
        }
    }

    /// Waits until no other conversion is running, in this window or another.
    fn turn(&self, follow: Follow<'_>) -> Result<File, OfficeProblem> {
        make_private(&self.work).map_err(|e| local(&e))?;
        // Beside the work folder, which holds nothing but documents.
        let path = self.work.with_file_name("lock");
        let lock = OpenOptions::new().create(true).truncate(false).write(true).open(path).map_err(|e| local(&e))?;
        let mut told = false;
        loop {
            match lock.try_lock() {
                Ok(()) => return Ok(lock),
                Err(std::fs::TryLockError::WouldBlock) => {}
                Err(std::fs::TryLockError::Error(e)) => return Err(local(&e)),
            }
            if (follow.cancelled)() {
                return Err(OfficeProblem::Cancelled);
            }
            if !told {
                (follow.step)(Step::Waiting);
                told = true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Writes the document into the work folder under a name used once.
    fn copy(&self, bytes: &[u8], extension: &str) -> Result<PathBuf, OfficeProblem> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let name = format!("{PREFIX}{}-{}-{nanos}.{extension}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        // The program reports real paths.
        let path = std::fs::canonicalize(&self.work).unwrap_or_else(|_| self.work.clone()).join(name);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(&path).and_then(|mut file| file.write_all(bytes)).map_err(|e| {
            let _ = std::fs::remove_file(&path);
            local(&e)
        })?;
        Ok(path)
    }

    /// Our files in the work folder, lock files included.
    fn ours(&self) -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(&self.work) else { return Vec::new() };
        let is_ours = |e: &std::fs::DirEntry| e.file_name().to_string_lossy().contains(MARK) && e.file_type().is_ok_and(|t| t.is_file());
        entries.flatten().filter(is_ours).map(|e| e.path()).collect()
    }

    /// Removes what conversions left behind, this one or one that was cut short. A document that is
    /// still open is closed first.
    fn clear(&self) {
        let left = self.ours();
        if left.iter().any(|p| is_lock_file(p)) {
            for document in left.iter().filter(|p| !is_lock_file(p) && p.extension().is_some_and(|e| e != "pdf" && e != "txt")) {
                self.close(document);
            }
        }
        for path in self.ours() {
            let _ = std::fs::remove_file(path);
        }
    }

    /// Closes `document` if the program has it open; whether there is nothing more to wait for.
    fn close(&self, document: &Path) -> bool {
        let answer = self.work.join(format!("{PREFIX}answer.txt"));
        let Ok(out) = File::create(&answer) else { return true };
        let mut command = Command::new(&self.script);
        command.arg("-e").arg(CLOSE).arg(document).stdin(Stdio::null()).stdout(out).stderr(Stdio::null());
        let _ = run_limited(command, Duration::from_secs(15), None, &|| false);
        let text = std::fs::read_to_string(&answer).unwrap_or_default();
        matches!(text.trim(), "closed" | "not running")
    }

    /// Closes the document of a stopped conversion and removes it, without keeping the user waiting.
    /// The next conversion's turn comes when that is done.
    fn close_later(&self, document: PathBuf, turn: File) {
        let office = self.clone();
        let work = move || {
            let start = Instant::now();
            let patience = || CLOSING[usize::from(office.ours().iter().any(|p| is_lock_file(p)))];
            while !office.close(&document) && start.elapsed() < patience() {
                std::thread::sleep(Duration::from_secs(1));
            }
            office.clear();
            drop(turn);
        };
        // Without a thread, the next conversion clears up.
        let _ = std::thread::Builder::new().name("halopdf-office-close".into()).spawn(work);
    }
}

/// The program keeps a file of this kind beside a document as long as it is open.
fn is_lock_file(path: &Path) -> bool {
    path.file_name().is_some_and(|n| n.to_string_lossy().starts_with("~$"))
}

fn local(e: &std::io::Error) -> OfficeProblem {
    OfficeProblem::Local(format!("couldn't prepare the conversion: {e}"))
}

/// Makes the folder, for its owner only.
fn make_private(folder: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// What an error of a script means. It ends in the error's number: `… (-1743)`.
fn problem(program: Program, errors: &str, timeout: Duration) -> OfficeProblem {
    let last = errors.trim().lines().last().unwrap_or_default();
    let (text, number) = last
        .strip_suffix(')')
        .and_then(|l| l.rsplit_once('('))
        .and_then(|(text, number)| Some((text.trim(), number.parse::<i32>().ok()?)))
        .unwrap_or((last, 0));
    match number {
        // errAEEventNotPermitted, errAEEventWouldRequireUserConsent
        -1743 | -1744 => OfficeProblem::NotAllowed(program),
        // errAETimeout
        -1712 => OfficeProblem::TimedOut(program, timeout.as_secs()),
        // connectionInvalid, procNotFound: the program went away, by a crash or the user's hand.
        -609 | -600 => OfficeProblem::Closed(program),
        9001 => OfficeProblem::Unsaved(program),
        9002 => OfficeProblem::NoPdf(program),
        9003 => OfficeProblem::NoAccess(program),
        _ => {
            // `<script>:123:456: execution error: PowerPoint got an error: …`
            let said = text.rsplit("execution error: ").next().unwrap_or(text);
            let said = said.split_once("got an error: ").map_or(said, |(_, s)| s).trim().trim_end_matches('.');
            let number = if number == 0 { String::new() } else { format!(" {number}") };
            OfficeProblem::Refused(program, format!("{said}{number}").trim().to_owned())
        }
    }
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use std::cell::RefCell;
    use std::os::unix::fs::PermissionsExt;

    use super::super::process::WorkDir;
    use super::*;

    /// An `osascript` that is a shell script: `$1` the document, `$2` the PDF, `$3` the user's file,
    /// `$4` the seconds, `$5` the format. The script it was asked to run is in `$SCRIPT`.
    fn office(home: &WorkDir, shell: &str) -> Office {
        let script = home.0.join("osascript");
        std::fs::write(&script, format!("#!/bin/sh\ntest \"$1\" = -e || exit 9\nSCRIPT=$2\nshift 2\n{shell}\n")).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        Office { script, work: home.0.join("Office/Work"), timeout: Duration::from_secs(20) }
    }

    const NEVER: Follow<'static> = Follow { step: &|_| {}, cancelled: &|| false };

    fn export(office: &Office) -> Result<Vec<u8>, OfficeProblem> {
        office.export(Program::PowerPoint, b"PK slides", "pptx", None, NEVER)
    }

    #[test]
    fn the_program_gets_a_private_copy_and_nothing_is_left_behind() {
        let home = WorkDir::new().unwrap();
        // Says what it was given in the PDF, and leaves a lock file as PowerPoint does.
        let office = office(
            &home,
            r#"test "$(cat "$1")" = "PK slides" || exit 8; touch "$(dirname "$1")/~\$loPDF-x.pptx"; printf '%%PDF-1.7 %s|%s|%s' "$1" "$3" "$5" > "$2""#,
        );
        let mine = home.0.join("My talk \"1\" & more.pptx");
        std::fs::write(&mine, b"PK slides").unwrap();
        let pdf = office.export(Program::PowerPoint, b"PK slides", "pptx", Some(&mine), NEVER).unwrap();
        let said = String::from_utf8(pdf).unwrap();
        let [copy, original, format] = said.trim_start_matches("%PDF-1.7 ").split('|').collect::<Vec<_>>()[..] else { panic!("{said}") };
        assert!(copy.contains("/Office/Work/HaloPDF-") && copy.ends_with(".pptx"), "{copy}");
        assert_eq!(Path::new(original), std::fs::canonicalize(&mine).unwrap(), "quotes and spaces in a name go through as they are");
        assert_eq!(format, "pptx");
        assert_eq!(std::fs::read_dir(&office.work).unwrap().count(), 0, "the copy, the PDF and the lock file are gone");
        let mode = std::fs::metadata(&office.work).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }

    #[test]
    fn what_the_program_reports_is_told_apart() {
        let says = |text: &str| problem(Program::PowerPoint, text, Duration::from_secs(300));
        let line = |rest: &str| format!("/x/powerpoint.applescript:120:140: execution error: {rest}\n");
        assert_eq!(
            says(&line("Not authorized to send Apple events to Microsoft PowerPoint. (-1743)")),
            OfficeProblem::NotAllowed(Program::PowerPoint)
        );
        assert_eq!(
            says(&line("Microsoft PowerPoint got an error: AppleEvent timed out. (-1712)")),
            OfficeProblem::TimedOut(Program::PowerPoint, 300)
        );
        assert_eq!(says(&line("Microsoft PowerPoint got an error: Connection is invalid. (-609)")), OfficeProblem::Closed(Program::PowerPoint));
        assert_eq!(says(&line("unsaved changes (9001)")), OfficeProblem::Unsaved(Program::PowerPoint));
        assert_eq!(says(&line("An error of type -9074 has occurred. (-9074) (9003)")), OfficeProblem::NoAccess(Program::PowerPoint));
        // In the system's language, the number still says what it is.
        assert_eq!(says(&line("未获得授权将Apple事件发送给Microsoft PowerPoint。 (-1743)")), OfficeProblem::NotAllowed(Program::PowerPoint));
        let other = says(&line("Microsoft PowerPoint got an error: The file is damaged. (-50)"));
        assert_eq!(other, OfficeProblem::Refused(Program::PowerPoint, "The file is damaged -50".into()));
        assert!(other.is_the_programs(), "LibreOffice may still read it");
        assert_eq!(says(""), OfficeProblem::Refused(Program::PowerPoint, String::new()));
    }

    #[test]
    fn a_script_that_fails_is_reported_and_cleared_up() {
        let home = WorkDir::new().unwrap();
        let office = office(&home, r#"echo "x: execution error: unsaved changes (9001)" >&2; exit 1"#);
        assert_eq!(export(&office), Err(OfficeProblem::Unsaved(Program::PowerPoint)));
        assert_eq!(std::fs::read_dir(&office.work).unwrap().count(), 0);
        // PowerPoint gave the script no answer, and the script has cleared up: the next one needn't wait.
        let office = self::office(&home, r#"echo "x: execution error: AppleEvent timed out. (-1712)" >&2; exit 1"#);
        for _ in 0..2 {
            let steps = RefCell::new(Vec::new());
            let step = |s| steps.borrow_mut().push(s);
            let result = office.export(Program::PowerPoint, b"PK slides", "pptx", None, Follow { step: &step, cancelled: &|| false });
            assert_eq!(result, Err(OfficeProblem::TimedOut(Program::PowerPoint, 20)));
            assert_eq!(steps.into_inner(), [Step::Converting(Program::PowerPoint)]);
        }
        let office = self::office(&home, r#"printf 'not a PDF' > "$2""#);
        assert_eq!(export(&office), Err(OfficeProblem::NoPdf(Program::PowerPoint)));
        let office = self::office(&home, "exit 0");
        assert_eq!(export(&office), Err(OfficeProblem::NoPdf(Program::PowerPoint)), "a script that ends without a PDF");
    }

    /// Cancelling answers at once; the document the program still has open is then closed, and only
    /// that one, before the next conversion's turn.
    #[test]
    fn cancelling_is_immediate_and_closes_the_copy_afterwards() {
        let home = WorkDir::new().unwrap();
        let closed = home.0.join("closed");
        let shell = format!(
            r#"case "$SCRIPT" in *'Exports one'*) touch "$(dirname "$1")/opened"; sleep 60;; *) sleep 1; printf '%s\n' "$1" >> '{}'; echo closed;; esac"#,
            closed.display()
        );
        let office = office(&home, &shell);
        let opened = office.work.join("opened");
        let started = Instant::now();
        let follow = Follow { step: &|_| {}, cancelled: &|| opened.exists() };
        let result = office.export(Program::PowerPoint, b"PK slides", "pptx", None, follow);
        assert_eq!(result, Err(OfficeProblem::Cancelled));
        assert!(started.elapsed() < Duration::from_secs(10));
        // The next one waits for the clearing up.
        let steps = RefCell::new(Vec::new());
        let step = |s| steps.borrow_mut().push(s);
        let other = WorkDir::new().unwrap();
        let after = Office { work: office.work.clone(), ..self::office(&other, r#"printf '%%PDF-1.7' > "$2""#) };
        assert!(after.export(Program::PowerPoint, b"PK slides", "pptx", None, Follow { step: &step, cancelled: &|| false }).is_ok());
        assert_eq!(steps.into_inner(), [Step::Waiting, Step::Converting(Program::PowerPoint)]);
        let closed = std::fs::read_to_string(closed).unwrap();
        assert!(closed.contains("/HaloPDF-") && closed.lines().count() == 1, "{closed}");
        assert!(office.ours().is_empty(), "{:?}", office.ours());
    }

    #[test]
    fn a_program_that_never_answers_is_given_up_on() {
        let home = WorkDir::new().unwrap();
        let mut office = office(&home, r#"case "$SCRIPT" in *'Exports one'*) sleep 60;; *) echo closed;; esac"#);
        office.timeout = Duration::from_secs(1);
        assert_eq!(export(&office), Err(OfficeProblem::TimedOut(Program::PowerPoint, 1)));
    }

    /// A conversion cut short (the app was killed) leaves its copy, open in the program. The next one
    /// closes it first, and leaves other files alone.
    #[test]
    fn copies_left_by_a_crash_are_closed_and_removed() {
        let home = WorkDir::new().unwrap();
        let closed = home.0.join("closed");
        let shell = format!(
            r#"case "$SCRIPT" in *'Exports one'*) printf '%%PDF-1.7' > "$2";; *) printf '%s\n' "$1" >> '{}'; echo closed;; esac"#,
            closed.display()
        );
        let office = office(&home, &shell);
        std::fs::create_dir_all(&office.work).unwrap();
        for name in ["HaloPDF-1-0-5.pptx", "~$HaloPDF-1-0-5.pptx", "HaloPDF-1-0-5.pdf", "notes.txt"] {
            std::fs::write(office.work.join(name), b"left").unwrap();
        }
        assert!(export(&office).is_ok());
        let left: Vec<_> = std::fs::read_dir(&office.work).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left, ["notes.txt"]);
        let closed = std::fs::read_to_string(closed).unwrap();
        assert!(closed.trim().ends_with("HaloPDF-1-0-5.pptx") && closed.lines().count() == 1, "{closed}");
    }

    #[test]
    fn one_conversion_runs_at_a_time() {
        let home = WorkDir::new().unwrap();
        // Fails if another is between its start and its end.
        let office = office(&home, r#"d="$(dirname "$1")/../running"; mkdir "$d" || exit 7; sleep 0.3; rmdir "$d"; printf '%%PDF-1.7' > "$2""#);
        std::thread::scope(|scope| {
            let runs: Vec<_> = (0..4).map(|_| scope.spawn(|| export(&office))).collect();
            for run in runs {
                assert_eq!(run.join().unwrap().as_deref(), Ok(&b"%PDF-1.7"[..]));
            }
        });
    }

    /// The packaged app says why it wants to control PowerPoint, in English and Chinese, and may ask at
    /// all: without the text or the entitlement macOS refuses without a question.
    #[test]
    fn the_packaged_app_may_ask_to_control_powerpoint() {
        const KEY: &str = "NSAppleEventsUsageDescription";
        let plist = include_str!("../../../../packaging/macos/Info.plist.in");
        let said = plist.split_once(&format!("<key>{KEY}</key>")).and_then(|(_, rest)| rest.split_once("</string>")).unwrap().0;
        assert!(said.contains("Microsoft PowerPoint"), "{said}");
        for (strings, word) in [
            (include_str!("../../../../packaging/macos/lproj/en.lproj/InfoPlist.strings"), "asks"),
            (include_str!("../../../../packaging/macos/lproj/zh-Hans.lproj/InfoPlist.strings"), "演示文稿"),
        ] {
            assert!(strings.contains(&format!("\"{KEY}\" = \"HaloPDF")) && strings.contains(word), "{strings}");
        }
        let entitlements = include_str!("../../../../packaging/macos/entitlements.plist");
        assert!(entitlements.contains("<key>com.apple.security.automation.apple-events</key>\n  <true/>"));
        assert!(include_str!("../../../../packaging/macos/package.sh").contains("lproj"), "the texts go into the app");
    }

    /// The scripts never quit the program, and close only the copy they were given.
    #[test]
    fn the_scripts_touch_only_their_own_document() {
        for script in [POWERPOINT, CLOSE] {
            let code: Vec<&str> = script.lines().map(str::trim).filter(|l| !l.starts_with("--")).collect();
            assert!(!code.iter().any(|l| l.contains("quit") || l.contains("close every") || l.contains("close presentations")), "{script}");
            assert!(code.iter().filter(|l| l.starts_with("close ")).all(|l| l.starts_with("close opened") || l.starts_with("close presentation i")));
        }
    }
}
