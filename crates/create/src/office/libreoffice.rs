//! LibreOffice, run as a separate process with a fresh profile that has macros and links off.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use super::process::{Run, WorkDir, read_pdf, run_limited};
use super::{Family, MAX_PDF, OfficeProblem, PictureMode, Program, family};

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

/// The Chinese fonts of Windows and of older Macs, and what stands for each on a Mac.
const CHINESE_FONTS: &[(&str, &[&str])] = &[
    ("Songti SC", &["宋体", "SimSun", "NSimSun", "新宋体", "SimSun-ExtB", "华文宋体", "STSong", "华文中宋", "STZhongsong", "方正小标宋简体"]),
    ("Heiti SC", &["黑体", "SimHei", "华文黑体", "STHeiti"]),
    (
        "Hiragino Sans GB",
        &["微软雅黑", "Microsoft YaHei", "Microsoft YaHei UI", "等线", "DengXian", "等线 Light", "DengXian Light", "PingFang SC", "苹方-简"],
    ),
    ("Kaiti SC", &["楷体", "KaiTi", "楷体_GB2312", "KaiTi_GB2312", "华文楷体", "STKaiti"]),
    ("STFangsong", &["仿宋", "FangSong", "仿宋_GB2312", "FangSong_GB2312", "华文仿宋"]),
];

/// The fonts a LibreOffice without a window finds on a Mac: it reads fontconfig's settings, which say
/// nothing about the system's own there, so that it has only the few it brings along and leaves
/// Chinese text blank. `home` is the user's folder; what is read is kept in `cache`.
fn mac_fonts(home: &Path, cache: &Path) -> String {
    let folder = |name: &str, path: &Path| format!("<{name}>{}</{name}>\n", halopdf_xml::esc(&path.to_string_lossy()));
    let mut conf = String::from("<?xml version=\"1.0\"?>\n<!DOCTYPE fontconfig SYSTEM \"fonts.dtd\">\n<fontconfig>\n");
    for fonts in [Path::new("/System/Library/Fonts"), Path::new("/Library/Fonts"), &home.join("Library/Fonts")] {
        conf.push_str(&folder("dir", fonts));
    }
    conf.push_str(&folder("cachedir", cache));
    for (font, names) in CHINESE_FONTS {
        for name in *names {
            // Behind the font itself, which may be there; Songti is on every Mac.
            conf.push_str(&format!(
                "<match target=\"pattern\"><test qual=\"any\" name=\"family\"><string>{name}</string></test><edit name=\"family\" mode=\"append\" binding=\"same\"><string>{font}</string><string>Songti SC</string></edit></match>\n"
            ));
        }
    }
    conf.push_str("</fontconfig>\n");
    conf
}

/// How LibreOffice stores pictures in the PDF: at their own resolution, as JPEG of high quality, or
/// without loss. The filter's name depends on the kind of document.
fn pdf_filter(ext: &str, pictures: PictureMode) -> String {
    let kind = match family(ext) {
        Family::Text => "writer",
        Family::Sheet => "calc",
        Family::Slides => "impress",
    };
    let lossless = pictures == PictureMode::Lossless;
    format!(
        r#"pdf:{kind}_pdf_Export:{{"ReduceImageResolution":{{"type":"boolean","value":"false"}},"UseLosslessCompression":{{"type":"boolean","value":"{lossless}"}},"Quality":{{"type":"long","value":"95"}}}}"#
    )
}

/// Convert with the LibreOffice at `program`, giving up after `timeout` or once `stop` says so.
pub(super) fn convert_with(
    program: &Path,
    ext: &'static str,
    bytes: &[u8],
    pictures: PictureMode,
    timeout: Duration,
    stop: &dyn Fn() -> bool,
) -> Result<Vec<u8>, OfficeProblem> {
    let local = |what: &str, e: std::io::Error| OfficeProblem::Local(format!("{what}: {e}"));
    let work = WorkDir::new().map_err(|e| local("couldn't make a temporary folder", e))?;
    // A fixed input name: the document's own name never reaches LibreOffice's command line.
    let input = work.0.join(format!("document.{ext}"));
    let profile = work.0.join("profile");
    let out = work.0.join("out");
    let prepared = std::fs::write(&input, bytes)
        .and_then(|()| std::fs::create_dir_all(profile.join("user")))
        .and_then(|()| std::fs::write(profile.join("user").join("registrymodifications.xcu"), PROFILE_SETTINGS))
        .and_then(|()| std::fs::create_dir(&out));
    prepared.map_err(|e| local("couldn't prepare the conversion", e))?;

    let mut command = Command::new(program);
    command
        .arg(format!("-env:UserInstallation={}", file_url(&profile)))
        .args(["--headless", "--invisible", "--nologo", "--norestore", "--nodefault", "--nolockcheck", "--convert-to"])
        .arg(pdf_filter(ext, pictures))
        .arg("--outdir")
        .arg(&out)
        .arg(&input)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if cfg!(target_os = "macos") {
        let conf = work.0.join("fonts.conf");
        let home = std::env::var_os("HOME").map(PathBuf::from);
        // Reading every font takes a second or two: what was found is kept for the next time.
        let cache = home.as_ref().map_or_else(|| work.0.join("fonts"), |home| home.join("Library/Caches/HaloPDF/office-fonts"));
        std::fs::write(&conf, mac_fonts(home.as_deref().unwrap_or(&work.0), &cache)).map_err(|e| local("couldn't prepare the conversion", e))?;
        command.env("FONTCONFIG_FILE", conf);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console window flashes up during the conversion.
        command.creation_flags(0x0800_0000);
    }
    const LIBREOFFICE: Program = Program::LibreOffice;
    let status = match run_limited(command, timeout, Some((&out, MAX_PDF)), stop) {
        Ok(Run::Exited(status)) => status,
        Ok(Run::TooLarge) => return Err(OfficeProblem::TooLarge(MAX_PDF >> 20)),
        Ok(Run::TimedOut) => return Err(OfficeProblem::TimedOut(LIBREOFFICE, timeout.as_secs())),
        Ok(Run::Stopped) => return Err(OfficeProblem::Cancelled),
        Err(e) => return Err(OfficeProblem::NotStarted(LIBREOFFICE, format!("{}: {e}", program.display()))),
    };
    let pdf = out.join("document.pdf");
    if !pdf.is_file() && !status.success() {
        return Err(OfficeProblem::Refused(LIBREOFFICE, status.to_string()));
    }
    read_pdf(&pdf, LIBREOFFICE)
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

    /// Pictures keep their resolution whichever way they are stored, for every kind of document.
    #[test]
    fn pictures_are_never_made_smaller() {
        for (ext, filter) in
            [("pptx", "impress"), ("odp", "impress"), ("docx", "writer"), ("rtf", "writer"), ("odt", "writer"), ("xlsx", "calc"), ("ods", "calc")]
        {
            for (mode, lossless) in [(PictureMode::Compact, "false"), (PictureMode::Lossless, "true")] {
                let options = pdf_filter(ext, mode);
                assert!(options.starts_with(&format!("pdf:{filter}_pdf_Export:{{")), "{ext}: {options}");
                assert!(options.contains(r#""ReduceImageResolution":{"type":"boolean","value":"false"}"#), "{options}");
                assert!(options.contains(&format!(r#""UseLosslessCompression":{{"type":"boolean","value":"{lossless}"}}"#)), "{options}");
            }
        }
    }

    #[test]
    fn a_missing_converter_is_an_error_not_a_crash() {
        let missing = std::env::temp_dir().join("halopdf-no-such-soffice").join("soffice");
        let error = convert_with(&missing, "docx", DOCX_HEAD, PictureMode::Compact, Duration::from_secs(5), &|| false).unwrap_err();
        assert!(error.to_string().contains("couldn't start LibreOffice"), "{error}");
    }

    #[test]
    fn a_converter_that_makes_no_pdf_is_reported() {
        // This test binary stands in for LibreOffice: it rejects the arguments and exits
        // without writing anything.
        let program = std::env::current_exe().unwrap();
        let error = convert_with(&program, "docx", DOCX_HEAD, PictureMode::Compact, Duration::from_secs(60), &|| false).unwrap_err();
        assert!(error.to_string().contains("LibreOffice"), "{error}");
    }

    #[test]
    fn the_font_settings_are_xml_whatever_the_users_folder_is_called() {
        let conf = mac_fonts(Path::new("/Users/Jo & <Ann>"), Path::new("/tmp/cache"));
        let root = halopdf_xml::parse(conf.as_bytes()).unwrap();
        let folders: Vec<_> = root.children("dir").map(|d| d.text().into_owned()).collect();
        assert_eq!(folders, ["/System/Library/Fonts", "/Library/Fonts", "/Users/Jo & <Ann>/Library/Fonts"]);
        assert!(root.children("match").count() > 30);
    }

    /// Chinese text is drawn with a Chinese font: LibreOffice without a window finds none of the Mac's
    /// own unless it is told where they are, and leaves the characters blank.
    #[cfg(target_os = "macos")]
    #[test]
    fn chinese_text_is_not_left_blank() {
        let Some(program) = libreoffice() else {
            eprintln!("skipped: LibreOffice isn't installed");
            return;
        };
        // 城市 in SimSun, a font of Windows.
        let rtf = b"{\\rtf1\\ansi{\\fonttbl\\f0\\fnil SimSun;}\\f0\\pard \\u22478?\\u24066?\\par}";
        let pdf = convert_with(&program, "rtf", rtf, PictureMode::Compact, super::super::TIMEOUT, &|| false).unwrap();
        let doc = halopdf_cos::Document::open(std::sync::Arc::new(pdf)).unwrap();
        let fonts: Vec<String> = doc
            .scan_objects()
            .filter_map(|(_, o)| o.as_dict().and_then(|d| d.name(b"BaseFont")).map(|n| String::from_utf8_lossy(n).into_owned()))
            .collect();
        assert!(fonts.iter().any(|f| f.contains("Songti")), "{fonts:?}");
    }

    /// A real conversion, when LibreOffice is installed (skipped otherwise).
    #[test]
    fn libreoffice_converts_a_document_when_installed() {
        let Some(program) = libreoffice() else {
            eprintln!("skipped: LibreOffice isn't installed");
            return;
        };
        let rtf = b"{\\rtf1\\ansi{\\fonttbl\\f0\\fswiss Helvetica;}\\f0\\pard Hello from HaloPDF.\\par}";
        let pdf = convert_with(&program, "rtf", rtf, PictureMode::Compact, super::super::TIMEOUT, &|| false).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
    }
}
