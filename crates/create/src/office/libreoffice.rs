//! LibreOffice, run as a separate process with a fresh profile that has macros and links off.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use super::process::{Run, WorkDir, run_limited};
use super::{MAX_PDF, office_extension};
use crate::CreateError;

/// The program names LibreOffice installs on the `PATH`.
#[cfg(windows)]
const PATH_NAMES: &[&str] = &["soffice.exe"];
#[cfg(not(windows))]
const PATH_NAMES: &[&str] = &["soffice", "libreoffice"];

pub(super) fn libreoffice() -> Option<PathBuf> {
    let defaults = default_locations(&|key| std::env::var_os(key));
    candidates(std::env::var_os("HALOPDF_SOFFICE"), std::env::var_os("PATH"), defaults).into_iter().find(|p| p.is_file())
}

/// Where to look, in order: the override, each `PATH` folder, then `defaults`.
pub(super) fn candidates(override_path: Option<OsString>, path: Option<OsString>, defaults: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = override_path.filter(|p| !p.is_empty()).map(PathBuf::from).into_iter().collect();
    if let Some(path) = path {
        for dir in std::env::split_paths(&path) {
            out.extend(PATH_NAMES.iter().map(|name| dir.join(name)));
        }
    }
    out.extend(defaults);
    out
}

/// The usual install locations, given a way to read environment variables.
#[cfg(windows)]
pub(super) fn default_locations(env: &dyn Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"]
        .iter()
        .filter_map(|key| env(key))
        .map(|dir| PathBuf::from(dir).join("LibreOffice").join("program").join("soffice.exe"))
        .collect()
}

/// The usual install locations, given a way to read environment variables.
#[cfg(target_os = "macos")]
pub(super) fn default_locations(env: &dyn Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let app = Path::new("LibreOffice.app/Contents/MacOS/soffice");
    let mut out = vec![Path::new("/Applications").join(app)];
    out.extend(env("HOME").map(|home| PathBuf::from(home).join("Applications").join(app)));
    out
}

/// The usual install locations, given a way to read environment variables.
#[cfg(not(any(windows, target_os = "macos")))]
pub(super) fn default_locations(_env: &dyn Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    [
        "/usr/bin/soffice",
        "/usr/bin/libreoffice",
        "/usr/local/bin/soffice",
        "/usr/local/bin/libreoffice",
        "/usr/lib/libreoffice/program/soffice",
        "/opt/libreoffice/program/soffice",
    ]
    .iter()
    .map(PathBuf::from)
    .collect()
}

/// The fresh profile's settings: no macros at all, no links to untrusted locations, and
/// linked content in Writer and Calc documents (sections, files, external data) never
/// updated on load, so a document can't make LibreOffice fetch from the network or a share.
/// The two `Link` settings number "Never" differently (Writer.xcs: 0 Always, 1 On request,
/// 2 Never; Calc.xcs: 0 Always, 1 Never, 2 On request). Impress has no such setting.
pub(super) const PROFILE_SETTINGS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<oor:items xmlns:oor="http://openoffice.org/2001/registry" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
<item oor:path="/org.openoffice.Office.Common/Security/Scripting"><prop oor:name="DisableMacrosExecution" oor:op="fuse"><value>true</value></prop></item>
<item oor:path="/org.openoffice.Office.Common/Security/Scripting"><prop oor:name="MacroSecurityLevel" oor:op="fuse"><value>3</value></prop></item>
<item oor:path="/org.openoffice.Office.Common/Security/Scripting"><prop oor:name="BlockUntrustedRefererLinks" oor:op="fuse"><value>true</value></prop></item>
<item oor:path="/org.openoffice.Office.Writer/Content/Update"><prop oor:name="Link" oor:op="fuse"><value>2</value></prop></item>
<item oor:path="/org.openoffice.Office.Calc/Content/Update"><prop oor:name="Link" oor:op="fuse"><value>1</value></prop></item>
</oor:items>
"#;

/// `path` as a `file://` URL, which `-env:UserInstallation` takes.
pub(super) fn file_url(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    let mut url = String::from("file://");
    // A Windows path (`C:/…`) needs the third slash a Unix path already starts with.
    if !path.starts_with('/') {
        url.push('/');
    }
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/:".contains(&b) {
            url.push(char::from(b));
        } else {
            url.push_str(&format!("%{b:02X}"));
        }
    }
    url
}

/// Convert with the LibreOffice at `program`, giving up after `timeout`.
pub(super) fn convert_with(program: &Path, name: &str, bytes: &[u8], timeout: Duration) -> Result<Vec<u8>, CreateError> {
    convert_capped(program, name, bytes, timeout, MAX_PDF)
}

/// [`convert_with`] with the converted PDF's size limit given: the output folder is watched
/// while LibreOffice runs, and the finished file is checked again.
pub(super) fn convert_capped(program: &Path, name: &str, bytes: &[u8], timeout: Duration, max_pdf: u64) -> Result<Vec<u8>, CreateError> {
    let too_large = || format!("the converted PDF is larger than {} MB", max_pdf / (1024 * 1024));
    let failed = |why: String| CreateError::Office(format!("{name}: {why}"));
    let ext = office_extension(name).ok_or_else(|| failed("this isn't a Word, Excel or PowerPoint file".into()))?;
    let work = WorkDir::new().map_err(|e| failed(format!("couldn't make a temporary folder: {e}")))?;
    // A fixed input name: the document's own name never reaches LibreOffice's command line.
    let input = work.0.join(format!("document.{ext}"));
    let profile = work.0.join("profile");
    let out = work.0.join("out");
    let prepared = std::fs::write(&input, bytes)
        .and_then(|()| std::fs::create_dir_all(profile.join("user")))
        .and_then(|()| std::fs::write(profile.join("user").join("registrymodifications.xcu"), PROFILE_SETTINGS))
        .and_then(|()| std::fs::create_dir(&out));
    prepared.map_err(|e| failed(format!("couldn't prepare the conversion: {e}")))?;

    let mut command = Command::new(program);
    command
        .arg(format!("-env:UserInstallation={}", file_url(&profile)))
        .args(["--headless", "--invisible", "--nologo", "--norestore", "--nodefault", "--nolockcheck", "--convert-to", "pdf", "--outdir"])
        .arg(&out)
        .arg(&input)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console window flashes up during the conversion.
        command.creation_flags(0x0800_0000);
    }
    let status = match run_limited(command, timeout, Some((&out, max_pdf))) {
        Ok(Run::Exited(status)) => status,
        Ok(Run::TooLarge) => return Err(failed(format!("{}; LibreOffice was stopped", too_large()))),
        Ok(Run::TimedOut) => return Err(failed(format!("LibreOffice took longer than {} seconds and was stopped", timeout.as_secs()))),
        Err(e) => return Err(failed(format!("couldn't start LibreOffice ({}): {e}", program.display()))),
    };
    let pdf = out.join("document.pdf");
    let size = match std::fs::metadata(&pdf) {
        Ok(meta) => meta.len(),
        Err(_) if !status.success() => return Err(failed(format!("LibreOffice couldn't convert it ({status})"))),
        Err(_) => return Err(failed("LibreOffice didn't produce a PDF; the file may be damaged or password-protected".into())),
    };
    if size > max_pdf {
        return Err(failed(too_large()));
    }
    let bytes = std::fs::read(&pdf).map_err(|e| failed(format!("couldn't read the converted PDF: {e}")))?;
    if !bytes.starts_with(b"%PDF-") {
        return Err(failed("LibreOffice's output isn't a PDF".into()));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::super::tests::DOCX_HEAD;
    use super::*;

    #[test]
    fn file_urls_escape_spaces_and_keep_drive_letters() {
        assert_eq!(file_url(Path::new("/tmp/a b/profile")), "file:///tmp/a%20b/profile");
        assert_eq!(file_url(Path::new(r"C:\Users\Jo Ann\profile")), "file:///C:/Users/Jo%20Ann/profile");
        assert_eq!(file_url(Path::new("/tmp/é")), "file:///tmp/%C3%A9");
    }

    #[test]
    fn the_override_comes_first_then_the_path_then_the_defaults() {
        let path = std::env::join_paths([Path::new("first"), Path::new("second")]).unwrap();
        let found = candidates(Some(OsString::from("custom/soffice")), Some(path), vec![PathBuf::from("default/soffice")]);
        assert_eq!(found.first(), Some(&PathBuf::from("custom/soffice")));
        assert!(found.get(1).is_some_and(|p| p.starts_with("first")));
        assert_eq!(found.last(), Some(&PathBuf::from("default/soffice")));
        // An empty override is no override.
        assert_eq!(candidates(Some(OsString::new()), None, Vec::new()), Vec::<PathBuf>::new());
    }

    #[test]
    fn default_locations_read_only_the_given_environment() {
        let found = default_locations(&|_| None);
        assert!(found.iter().all(|p| p.is_absolute()), "{found:?}");
    }

    /// Each setting the fresh profile makes, as (path, property, value).
    fn profile_settings() -> Vec<(&'static str, &'static str, &'static str)> {
        let between = |s: &'static str, start: &str, end: &str| s.split_once(start).and_then(|(_, rest)| rest.split_once(end)).map(|(v, _)| v);
        PROFILE_SETTINGS
            .split("<item ")
            .skip(1)
            .filter_map(|item| {
                Some((between(item, "oor:path=\"", "\"")?, between(item, "oor:name=\"", "\"")?, between(item, "<value>", "</value>")?))
            })
            .collect()
    }

    #[test]
    fn the_profile_turns_off_macros_and_never_updates_links() {
        let settings = profile_settings();
        let scripting = "/org.openoffice.Office.Common/Security/Scripting";
        assert!(settings.contains(&(scripting, "DisableMacrosExecution", "true")), "{settings:?}");
        assert!(settings.contains(&(scripting, "MacroSecurityLevel", "3")), "{settings:?}");
        assert!(settings.contains(&(scripting, "BlockUntrustedRefererLinks", "true")), "{settings:?}");
        // "Never" is 2 for Writer but 1 for Calc (Writer.xcs and Calc.xcs); Writer's 1 is
        // its default, "On request".
        assert!(settings.contains(&("/org.openoffice.Office.Writer/Content/Update", "Link", "2")), "{settings:?}");
        assert!(settings.contains(&("/org.openoffice.Office.Calc/Content/Update", "Link", "1")), "{settings:?}");
        assert_eq!(settings.len(), 5, "{settings:?}");
    }

    #[test]
    fn a_missing_converter_is_an_error_not_a_crash() {
        let missing = std::env::temp_dir().join("halopdf-no-such-soffice").join("soffice");
        let error = convert_with(&missing, "Report.docx", DOCX_HEAD, Duration::from_secs(5)).unwrap_err();
        assert!(error.to_string().contains("couldn't start LibreOffice"), "{error}");
    }

    #[test]
    fn a_converter_that_makes_no_pdf_is_reported() {
        // This test binary stands in for LibreOffice: it rejects the arguments and exits
        // without writing anything.
        let program = std::env::current_exe().unwrap();
        let error = convert_with(&program, "Report.docx", DOCX_HEAD, Duration::from_secs(60)).unwrap_err();
        assert!(error.to_string().contains("LibreOffice"), "{error}");
    }

    /// A real conversion, when LibreOffice is installed (skipped otherwise).
    #[test]
    fn libreoffice_converts_a_document_when_installed() {
        let Some(program) = libreoffice() else {
            eprintln!("skipped: LibreOffice isn't installed");
            return;
        };
        let rtf = b"{\\rtf1\\ansi{\\fonttbl\\f0\\fswiss Helvetica;}\\f0\\pard Hello from HaloPDF.\\par}";
        let pdf = convert_with(&program, "hello.rtf", rtf, super::super::TIMEOUT).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
    }
}
