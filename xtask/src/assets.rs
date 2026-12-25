//! `cargo xtask assets`: enforce the asset policy (AGENTS.md rule 4, docs/development.md "字体和素材的来源").
//!
//! `ATTRIBUTION.toml` lists every asset: committed files (`[[asset]]`), files that
//! Cargo dependencies compile into HaloPDF (`[[bundled]]`), and files xtask downloads at build
//! time (`[[fetched]]`). This gate fails when:
//! - an asset-like file in the repository has no entry, or its SHA-256 is missing or differs;
//! - a licence is not on the allowlist, or a declared licence file is missing;
//! - an icon, image or font names Adobe as author or source, or an `adobe_data` entry is not on
//!   the closed list [`ADOBE_DATA_ALLOWED`];
//! - a `[[bundled]]` crate version is not the one in Cargo.lock;
//! - `ATTRIBUTION.md` is out of date (`--write` regenerates it);
//! - a link to a document, or a document named in a comment, leads nowhere ([`crate::doc_links`]).

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use sha2::{Digest, Sha256};

/// Licences allowed by AGENTS.md rule 4 (SPDX identifiers).
pub const ALLOWED_LICENCES: &[&str] = &[
    "ISC",
    "MIT",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "Apache-2.0",
    "OFL-1.1",
    "Ubuntu-font-1.0",
    "Bitstream-Vera",
    "Unicode-3.0",
    "CC0-1.0",
    "CC-BY-4.0",
    "LicenseRef-Public-Domain",
];

/// Terms of test data that no program contains: allowed in a crate's `tests` folder and nowhere else.
const TEST_DATA_LICENCES: &[&str] = &["IJG", "LicenseRef-Fogra"];

/// The closed list of Adobe-authored, non-visual technical data that dependencies bring: (crate, path).
/// Empty since the reader and renderer became our own crates.
pub const ADOBE_DATA_ALLOWED: &[(&str, &str)] = &[];

/// First-party files on that same closed list: Adobe-authored non-visual technical data we hold
/// ourselves rather than through a dependency. Each still needs an
/// `[[asset]]` entry with `adobe_data = true`, so its SHA-256 is checked and any change to the
/// table has to be re-attested deliberately.
pub const ADOBE_DATA_FILES: &[&str] = &["crates/cmap/assets/cmaps.brotli", "crates/interpret/src/font/generated/metrics.rs"];

/// File extensions that count as assets wherever they appear in the repository.
const ASSET_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "svg", "ico", "icns", "webp", "bmp", "tif", "tiff", "avif", "heic", "ttf", "otf", "ttc", "woff", "woff2", "pfb",
    "pfa", "afm", "icc", "icm", "pdf", "eps", "ps", "ai", "psd", "mp3", "wav", "ogg", "flac", "mp4", "mov", "webm", "cur", "ani", "brotli", "tsv",
];

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    #[serde(default)]
    pub asset: Vec<Asset>,
    #[serde(default)]
    pub bundled: Vec<Bundled>,
    #[serde(default)]
    pub fetched: Vec<Fetched>,
    #[serde(default)]
    pub build_input: Vec<BuildInput>,
}

/// Material compiled in only when the builder opts in (e.g. `CRAFT_FONTS_DIR`): not in this
/// repository, not downloaded by it. Its own repository attributes each file.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildInput {
    pub name: String,
    /// The environment variable that turns it on.
    pub option: String,
    pub title: String,
    pub author: String,
    pub source: String,
    pub licence: String,
    /// The input's own per-file attribution.
    pub attribution: String,
    pub kind: String,
    pub usage: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    pub path: String,
    pub title: String,
    pub author: String,
    pub source: String,
    pub licence: String,
    pub licence_file: String,
    pub kind: String,
    pub usage: String,
    /// Required for every entry.
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub adobe_data: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bundled {
    #[serde(rename = "crate")]
    pub krate: String,
    pub version: String,
    pub path: String,
    pub title: String,
    pub author: String,
    pub source: String,
    pub licence: String,
    pub kind: String,
    pub usage: String,
    pub sha256: String,
    #[serde(default)]
    pub adobe_data: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fetched {
    pub file: String,
    pub url: String,
    pub title: String,
    pub author: String,
    pub source: String,
    pub licence: String,
    pub licence_url: String,
    pub licence_sha256: String,
    pub kind: String,
    pub usage: String,
    pub sha256: String,
    /// The size of the file, where it is known: said before it is downloaded.
    #[serde(default)]
    pub bytes: Option<u64>,
}

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("xtask lives in the workspace").to_path_buf()
}

pub fn load(root: &Path) -> Result<Manifest> {
    let path = root.join("ATTRIBUTION.toml");
    let text = std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().fold(String::with_capacity(64), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// `cargo xtask assets [--write]`.
pub fn run(args: &[String]) -> Result<()> {
    let root = root();
    let manifest = load(&root)?;
    let markdown = render_markdown(&manifest);
    if args.iter().any(|a| a == "--write") {
        std::fs::write(root.join("ATTRIBUTION.md"), &markdown)?;
        println!("assets: wrote ATTRIBUTION.md");
    }
    let files = repo_files(&root)?;
    let mut problems = check(&root, &manifest, &files, &cargo_lock_versions(&root)?);
    problems.extend(crate::doc_links::check(&root, &files));
    match std::fs::read_to_string(root.join("ATTRIBUTION.md")) {
        Ok(existing) if existing == markdown => {}
        _ => problems.push("ATTRIBUTION.md is out of date: run `cargo xtask assets --write`".into()),
    }
    if problems.is_empty() {
        println!(
            "assets: ok ({} repository assets, {} bundled by dependencies, {} fetched at build time)",
            manifest.asset.len(),
            manifest.bundled.len(),
            manifest.fetched.len()
        );
        Ok(())
    } else {
        for p in &problems {
            eprintln!("  ✗ {p}");
        }
        bail!("{} problem(s) with assets, their attribution or links to documents", problems.len())
    }
}

/// Files in the working tree that git tracks or would track (respects .gitignore).
fn repo_files(root: &Path) -> Result<Vec<String>> {
    let out = Command::new("git")
        .args(["ls-files", "--cached", "--others", "--exclude-standard", "-z"])
        .current_dir(root)
        .output()
        .context("running git ls-files")?;
    if !out.status.success() {
        bail!("git ls-files failed");
    }
    Ok(out.stdout.split(|b| *b == 0).filter(|s| !s.is_empty()).map(|s| String::from_utf8_lossy(s).into_owned()).collect())
}

fn cargo_lock_versions(root: &Path) -> Result<BTreeSet<(String, String)>> {
    let text = std::fs::read_to_string(root.join("Cargo.lock")).context("reading Cargo.lock")?;
    let mut out = BTreeSet::new();
    let mut name = None;
    for line in text.lines() {
        if let Some(n) = line.strip_prefix("name = \"") {
            name = Some(n.trim_end_matches('"').to_string());
        } else if let (Some(v), Some(n)) = (line.strip_prefix("version = \""), name.take()) {
            out.insert((n, v.trim_end_matches('"').to_string()));
        }
    }
    Ok(out)
}

pub fn is_asset_path(path: &str) -> bool {
    Path::new(path).extension().and_then(std::ffi::OsStr::to_str).is_some_and(|e| ASSET_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Every licence id in an SPDX expression (`MIT OR Apache-2.0`, `MIT AND Bitstream-Vera`).
fn licence_ids(expr: &str) -> impl Iterator<Item = &str> {
    expr.split(|c: char| c.is_whitespace() || c == '(' || c == ')').filter(|t| !t.is_empty() && *t != "OR" && *t != "AND" && *t != "WITH")
}

fn mentions_adobe(s: &str) -> bool {
    s.to_ascii_lowercase().contains("adobe")
}

/// All policy checks that don't depend on the filesystem layout beyond `root` (unit-testable).
pub fn check(root: &Path, m: &Manifest, repo_files: &[String], lock: &BTreeSet<(String, String)>) -> Vec<String> {
    let mut problems = Vec::new();
    let mut seen = BTreeSet::new();
    // Kinds that may never come from Adobe: visual design, and UI translations
    // (which must be clean-room, never taken from a product's string tables).
    let visual = |kind: &str| matches!(kind, "icon" | "image" | "font" | "sample-font" | "logo" | "cursor" | "video" | "translation");
    // Typefaces under the SIL Open Font License are allowed whoever designed them.
    let ofl_font = |kind: &str, licence: &str| {
        matches!(kind, "font" | "sample-font") && licence_ids(licence).next().is_some() && licence_ids(licence).all(|id| id == "OFL-1.1")
    };
    let licence_ok = |what: &str, licence: &str, problems: &mut Vec<String>| {
        for id in licence_ids(licence) {
            let test_data = TEST_DATA_LICENCES.contains(&id) && what.starts_with("crates/") && what.contains("/tests/data/");
            if !ALLOWED_LICENCES.contains(&id) && !test_data {
                problems.push(format!("{what}: licence `{id}` is not on the allowlist (AGENTS.md rule 4)"));
            }
        }
    };
    for a in &m.asset {
        if !seen.insert(a.path.clone()) {
            problems.push(format!("{}: listed twice", a.path));
        }
        licence_ok(&a.path, &a.licence, &mut problems);
        if !root.join(&a.licence_file).is_file() {
            problems.push(format!("{}: licence file {} is missing", a.path, a.licence_file));
        }
        if visual(&a.kind) && !ofl_font(&a.kind, &a.licence) && (mentions_adobe(&a.author) || mentions_adobe(&a.source) || mentions_adobe(&a.title)) {
            problems.push(format!("{}: {} from Adobe is forbidden (docs/development.md \"字体和素材的来源\")", a.path, a.kind));
        }
        if a.adobe_data && !(ADOBE_DATA_FILES.contains(&a.path.as_str()) && a.kind == "data") {
            problems.push(format!("{}: adobe_data is only allowed for the closed list in xtask/src/assets.rs", a.path));
        }
        match (std::fs::read(root.join(&a.path)), &a.sha256) {
            (Err(_), _) => problems.push(format!("{}: listed but missing", a.path)),
            (Ok(_), None) => problems.push(format!("{}: sha256 is missing", a.path)),
            (Ok(bytes), Some(hash)) if sha256_hex(&bytes) == *hash => {}
            (Ok(_), Some(_)) => {
                problems.push(format!("{}: SHA-256 does not match ATTRIBUTION.toml (re-verify provenance, then update the entry)", a.path))
            }
        }
    }
    for f in repo_files {
        if is_asset_path(f) && !seen.contains(f) && root.join(f).is_file() {
            problems.push(format!("{f}: asset has no ATTRIBUTION.toml entry"));
        }
    }
    for b in &m.bundled {
        let what = format!("{}@{} {}", b.krate, b.version, b.path);
        licence_ok(&what, &b.licence, &mut problems);
        if !lock.contains(&(b.krate.clone(), b.version.clone())) {
            problems.push(format!("{what}: crate version not in Cargo.lock (dependency changed: re-audit its bundled assets)"));
        }
        if visual(&b.kind) && !ofl_font(&b.kind, &b.licence) && (mentions_adobe(&b.author) || mentions_adobe(&b.source)) {
            problems.push(format!("{what}: {} from Adobe is forbidden (docs/development.md \"字体和素材的来源\")", b.kind));
        }
        let adobe = mentions_adobe(&b.author) && !ofl_font(&b.kind, &b.licence);
        let approved = ADOBE_DATA_ALLOWED.contains(&(b.krate.as_str(), b.path.as_str())) && b.kind == "data";
        if (adobe || b.adobe_data) && !(approved && b.adobe_data) {
            problems.push(format!("{what}: Adobe-authored material outside the closed list in xtask/src/assets.rs"));
        }
        if b.sha256.len() != 64 {
            problems.push(format!("{what}: sha256 must be 64 hex digits"));
        }
    }
    for f in &m.fetched {
        licence_ok(&f.file, &f.licence, &mut problems);
        if visual(&f.kind) && !ofl_font(&f.kind, &f.licence) && (mentions_adobe(&f.author) || mentions_adobe(&f.source) || mentions_adobe(&f.title)) {
            problems.push(format!("{}: {} from Adobe is forbidden (docs/development.md \"字体和素材的来源\")", f.file, f.kind));
        }
        if f.sha256.len() != 64 || f.licence_sha256.len() != 64 {
            problems.push(format!("{}: sha256 and licence_sha256 must be 64 hex digits", f.file));
        }
        if !f.url.starts_with("https://") || !f.licence_url.starts_with("https://") {
            problems.push(format!("{}: URLs must be https", f.file));
        }
    }
    for b in &m.build_input {
        licence_ok(&b.name, &b.licence, &mut problems);
        if visual(&b.kind) && !ofl_font(&b.kind, &b.licence) && (mentions_adobe(&b.author) || mentions_adobe(&b.source) || mentions_adobe(&b.title)) {
            problems.push(format!("{}: {} from Adobe is forbidden (docs/development.md \"字体和素材的来源\")", b.name, b.kind));
        }
        if !b.source.starts_with("https://") || !b.attribution.starts_with("https://") {
            problems.push(format!("{}: URLs must be https", b.name));
        }
    }
    problems
}

/// Every `[[fetched]]` entry of `kind` in `dir`, with its licence text, verified. What isn't there is downloaded only
/// if `fetch` says so; otherwise this fails and says what that would be and that `command` with `--fetch` does it.
/// Returns the paths of the files. Uses `curl`, present on macOS, Windows 10+ and Linux.
pub fn all_of_kind(m: &Manifest, dir: &Path, kind: &str, fetch: bool, command: &str) -> Result<Vec<PathBuf>> {
    let entries = || m.fetched.iter().filter(|f| f.kind == kind);
    let mut wanted: Vec<Wanted<'_>> = entries().map(Wanted::file).collect();
    // One licence text goes with several files.
    wanted.extend(entries().map(|f| Wanted { name: licence_name(f), url: &f.licence_url, sha256: &f.licence_sha256, bytes: None }));
    wanted.retain(|w| !w.is_in(dir));
    if !wanted.is_empty() {
        let told = listed(&wanted);
        if !fetch {
            bail!(
                "{} files are not in {}, or not as ATTRIBUTION.toml has them:\n{told}`{command} --fetch` downloads them.",
                wanted.len(),
                dir.display()
            );
        }
        println!("assets: {} files to download into {}:\n{told}", wanted.len(), dir.display());
    }
    std::fs::create_dir_all(dir)?;
    let mut out = Vec::new();
    for f in entries() {
        let path = dir.join(&f.file);
        fetch_verified(&f.url, &path, &f.sha256)?;
        let licence = dir.join(licence_name(f));
        fetch_verified(&f.licence_url, &licence, &f.licence_sha256)?;
        out.push(path);
    }
    Ok(out)
}

/// Download (if needed) and verify the `[[fetched]]` entries of `files` into `dir`, without their
/// licence texts: for what is used on this machine alone and never passed on.
pub fn fetch_files(m: &Manifest, dir: &Path, files: &[&str]) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    for file in files {
        let entry = m.fetched.iter().find(|f| f.file == *file).with_context(|| format!("{file} is not in ATTRIBUTION.toml"))?;
        fetch_verified(&entry.url, &dir.join(file), &entry.sha256)?;
    }
    Ok(())
}

/// Those of `files` that `dir` hasn't got as ATTRIBUTION.toml has them: not there, or with another content.
pub fn missing_files<'a>(m: &'a Manifest, dir: &Path, files: &[&str]) -> Result<Vec<&'a Fetched>> {
    let mut missing = Vec::new();
    for file in files {
        let entry = m.fetched.iter().find(|f| f.file == *file).with_context(|| format!("{file} is not in ATTRIBUTION.toml"))?;
        if !std::fs::read(dir.join(file)).is_ok_and(|bytes| sha256_hex(&bytes) == entry.sha256) {
            missing.push(entry);
        }
    }
    Ok(missing)
}

/// The name the licence text of `f` has beside it.
fn licence_name(f: &Fetched) -> String {
    format!("{}.LICENCE.txt", f.file)
}

/// A file that may have to be downloaded.
pub struct Wanted<'a> {
    name: String,
    url: &'a str,
    sha256: &'a str,
    bytes: Option<u64>,
}

impl<'a> Wanted<'a> {
    pub fn file(f: &'a Fetched) -> Self {
        Self { name: f.file.clone(), url: &f.url, sha256: &f.sha256, bytes: f.bytes }
    }

    fn is_in(&self, dir: &Path) -> bool {
        std::fs::read(dir.join(&self.name)).is_ok_and(|bytes| sha256_hex(&bytes) == self.sha256)
    }
}

/// `wanted`, a line each with its size and address, and how much it is together.
pub fn listed(wanted: &[Wanted<'_>]) -> String {
    let size = |bytes: u64| if bytes < 100_000 { format!("{:.0} KB", bytes as f64 / 1e3) } else { format!("{:.1} MB", bytes as f64 / 1e6) };
    let mut s: String =
        wanted.iter().map(|w| format!("  {}  {}  {}\n", w.name, w.bytes.map_or_else(|| "size not known".into(), size), w.url)).collect();
    let unknown = wanted.iter().filter(|w| w.bytes.is_none()).count();
    let _ = write!(s, "Together {}", size(wanted.iter().filter_map(|w| w.bytes).sum()));
    if unknown > 0 {
        let _ = write!(s, " and {unknown} whose size is not known");
    }
    s + ".\n"
}

fn fetch_verified(url: &str, path: &Path, sha256: &str) -> Result<()> {
    if std::fs::read(path).is_ok_and(|b| sha256_hex(&b) == sha256) {
        return Ok(());
    }
    println!("assets: fetching {url}");
    let tmp = path.with_extension("part");
    let status = Command::new("curl").args(["-sSfL", "--retry", "3", "-o"]).arg(&tmp).arg(url).status().context("running curl")?;
    if !status.success() {
        bail!("download failed: {url}");
    }
    let bytes = std::fs::read(&tmp)?;
    if sha256_hex(&bytes) != sha256 {
        let _ = std::fs::remove_file(&tmp);
        bail!("{url}: SHA-256 mismatch (expected {sha256}); refusing to use it");
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// `cargo xtask models [DIR] [--fetch]`: check that the OCR models (`kind = "model"`) are in `assets/models/`
/// (git-ignored), where the app and tests look for them, and with `--fetch` download those that aren't. Each comes
/// with its licence (`<file>.LICENCE.txt`), and `ATTRIBUTION.txt` credits them all, so the release packages can ship
/// the directory as it is.
pub fn models(args: &[String]) -> Result<()> {
    let root = root();
    let m = load(&root)?;
    let (flags, dirs): (Vec<&String>, Vec<&String>) = args.iter().partition(|arg| arg.starts_with('-'));
    if let Some(other) = flags.iter().find(|flag| **flag != "--fetch") {
        bail!("unexpected argument `{other}`\nUsage: cargo xtask models [<folder>] [--fetch]");
    }
    let dir = dirs.first().map(PathBuf::from).unwrap_or_else(|| root.join("assets/models"));
    let command = match dirs.first() {
        Some(dir) => format!("cargo xtask models {dir}"),
        None => "cargo xtask models".into(),
    };
    for p in all_of_kind(&m, &dir, "model", !flags.is_empty(), &command)? {
        println!("models: {}", p.display());
    }
    std::fs::write(dir.join("ATTRIBUTION.txt"), models_attribution(&m))?;
    Ok(())
}

/// The credits shipped beside the models (their licences require attribution).
fn models_attribution(m: &Manifest) -> String {
    let mut s = String::from("HaloPDF's text recognition (Scan & OCR) uses these models, unmodified.\n");
    for f in m.fetched.iter().filter(|f| f.kind == "model") {
        let _ = write!(
            s,
            "\n{}\n  {}\n  by {}\n  from {}\n  licence: {} ({}; full text in {}.LICENCE.txt)\n",
            f.file, f.title, f.author, f.source, f.licence, f.licence_url, f.file
        );
    }
    s
}

/// ATTRIBUTION.md, generated from the manifest.
pub fn render_markdown(m: &Manifest) -> String {
    let mut s = String::new();
    s.push_str("# Attribution\n\n");
    s.push_str("<!-- Generated from ATTRIBUTION.toml by `cargo xtask assets --write`. Do not edit by hand. -->\n\n");
    s.push_str("Every asset HaloPDF includes, bundles or uses to build its published material, with its author, source and licence. ");
    s.push_str(
        "The policy is in [AGENTS.md](AGENTS.md) §1. The machine-readable list, with the SHA-256 of every asset, is [ATTRIBUTION.toml](ATTRIBUTION.toml). ",
    );
    s.push_str("Licence texts are kept beside the assets and summarised in [NOTICE](NOTICE).\n\n");
    let esc = |t: &str| t.replace('|', "\\|");
    s.push_str(&format!(
        "## In this repository ({})\n\n| Asset | Title | Author | Licence | Source | Used for |\n|---|---|---|---|---|---|\n",
        m.asset.len()
    ));
    for a in &m.asset {
        let _ = writeln!(s, "| `{}` | {} | {} | {} | {} | {} |", a.path, esc(&a.title), esc(&a.author), a.licence, esc(&a.source), esc(&a.usage));
    }
    s.push_str(&format!(
        "\n## Compiled in through dependencies ({})\n\n| Crate | File | Title | Author | Licence | Source | Used for |\n|---|---|---|---|---|---|---|\n",
        m.bundled.len()
    ));
    for b in &m.bundled {
        let note = if b.adobe_data { " (non-visual data)" } else { "" };
        let _ = writeln!(
            s,
            "| `{}` {} | `{}` | {}{} | {} | {} | {} | {} |",
            b.krate,
            b.version,
            b.path,
            esc(&b.title),
            note,
            esc(&b.author),
            b.licence,
            esc(&b.source),
            esc(&b.usage)
        );
    }
    s.push_str(&format!(
        "\n## Downloaded at build time ({})\n\nFonts are fetched by `cargo xtask demo-pdf --fetch` into `target/demo-fonts/`, those of the scan samples by `cargo xtask scan-quality --fetch` into `target/scan-fonts/`, OCR models by `cargo xtask models --fetch` into `assets/models/`; each is verified by SHA-256 and never committed.\n\n| File | Title | Author | Licence | Source | Used for |\n|---|---|---|---|---|---|\n",
        m.fetched.len()
    ));
    for f in &m.fetched {
        let _ = writeln!(s, "| `{}` | {} | {} | {} | {} | {} |", f.file, esc(&f.title), esc(&f.author), f.licence, esc(&f.source), esc(&f.usage));
    }
    s.push_str(&format!(
        "\n## Optional build inputs ({})\n\nNot in this repository and never downloaded by it: compiled in only when the build sets the option (official releases do). Each input attributes its own files.\n\n| Input | Option | Title | Author | Licence | Source | Attribution | Used for |\n|---|---|---|---|---|---|---|---|\n",
        m.build_input.len()
    ));
    for b in &m.build_input {
        let _ = writeln!(
            s,
            "| `{}` | `{}` | {} | {} | {} | {} | {} | {} |",
            b.name,
            b.option,
            esc(&b.title),
            esc(&b.author),
            b.licence,
            esc(&b.source),
            esc(&b.attribution),
            esc(&b.usage)
        );
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The release packages ship assets/models as fetched (#103): every model is credited there.
    #[test]
    fn models_attribution_credits_every_model() {
        let m = load(&root()).unwrap();
        let text = models_attribution(&m);
        let models: Vec<_> = m.fetched.iter().filter(|f| f.kind == "model").collect();
        assert!(!models.is_empty());
        for f in models {
            assert!(text.contains(&f.file) && text.contains(&f.author) && text.contains(&f.licence), "{}", f.file);
        }
    }

    /// Nothing is downloaded unasked: what is missing is named with its size, and what is there is enough.
    #[test]
    fn missing_files_are_named_with_their_sizes_and_not_downloaded() {
        let mut m = load(&root()).unwrap();
        m.fetched.retain(|f| f.kind == "model");
        assert!(m.fetched.len() > 1 && m.fetched.iter().all(|f| f.bytes.is_some()), "the size of each model is known");
        let dir = std::env::temp_dir().join(format!("halopdf-models-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let check = |m: &Manifest| all_of_kind(m, &dir, "model", false, "cargo xtask models").map_err(|e| e.to_string());
        let told = check(&m).unwrap_err();
        assert!(told.contains("ppocrv6-small-rec.onnx  21.2 MB  https://") && told.contains("Together 31.2 MB"), "{told}");
        assert!(told.contains("`cargo xtask models --fetch` downloads them"), "{told}");
        assert!(!dir.exists(), "nothing was put there");
        std::fs::create_dir_all(&dir).unwrap();
        for f in &mut m.fetched {
            std::fs::write(dir.join(&f.file), &f.file).unwrap();
            f.sha256 = sha256_hex(f.file.as_bytes());
        }
        let told = check(&m).unwrap_err();
        assert!(told.contains("LICENCE.txt  size not known") && !told.contains(".onnx  "), "the licences belong to them: {told}");
        for f in &mut m.fetched {
            std::fs::write(dir.join(licence_name(f)), "terms").unwrap();
            f.licence_sha256 = sha256_hex(b"terms");
        }
        assert_eq!(check(&m).map(|paths| paths.len()), Ok(m.fetched.len()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn asset(path: &str, author: &str, kind: &str, licence: &str) -> Asset {
        Asset {
            path: path.into(),
            title: "t".into(),
            author: author.into(),
            source: "s".into(),
            licence: licence.into(),
            licence_file: "Cargo.toml".into(),
            kind: kind.into(),
            usage: "u".into(),
            sha256: Some(sha256_hex(&std::fs::read(root().join(path)).unwrap_or_default())),
            adobe_data: false,
        }
    }

    fn bundled(krate: &str, path: &str, author: &str, kind: &str, adobe_data: bool) -> Bundled {
        Bundled {
            krate: krate.into(),
            version: "1.0.0".into(),
            path: path.into(),
            title: "t".into(),
            author: author.into(),
            source: "s".into(),
            licence: "BSD-3-Clause".into(),
            kind: kind.into(),
            usage: "u".into(),
            sha256: "0".repeat(64),
            adobe_data,
        }
    }

    #[test]
    fn build_inputs_need_an_open_licence_and_https_links() {
        let input = |licence: &str, attribution: &str| BuildInput {
            name: "craft-fonts".into(),
            option: "CRAFT_FONTS_DIR".into(),
            title: "t".into(),
            author: "a".into(),
            source: "https://github.com/storytold/craft-fonts".into(),
            licence: licence.into(),
            attribution: attribution.into(),
            kind: "font".into(),
            usage: "u".into(),
        };
        let check_one = |b: BuildInput| check(&root(), &Manifest { build_input: vec![b], ..Default::default() }, &[], &lock(&[]));
        assert!(check_one(input("OFL-1.1", "https://example.org/ATTRIBUTION.md")).is_empty());
        assert_eq!(check_one(input("LicenseRef-Proprietary", "https://example.org/A.md")).len(), 1);
        assert_eq!(check_one(input("OFL-1.1", "ATTRIBUTION.md")).len(), 1);
    }

    fn lock(entries: &[(&str, &str)]) -> BTreeSet<(String, String)> {
        entries.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn the_real_manifest_passes() {
        let root = root();
        let m = load(&root).unwrap();
        let problems = check(&root, &m, &repo_files(&root).unwrap(), &cargo_lock_versions(&root).unwrap());
        assert!(problems.is_empty(), "{problems:#?}");
    }

    #[test]
    fn unlisted_asset_is_rejected() {
        // A file that is in the tree (the port took the old `x.svg` out with the chrome icons).
        let p = check(&root(), &Manifest::default(), &["assets/icons/accessibility.svg".into()], &lock(&[]));
        assert!(p.iter().any(|p| p.contains("no ATTRIBUTION.toml entry")), "{p:?}");
    }

    #[test]
    fn adobe_ofl_fonts_are_allowed_and_other_adobe_fonts_rejected() {
        let l = lock(&[("noto", "1.0.0")]);
        let noto = |licence: &str| {
            let mut b = bundled("noto", "fonts/NotoSansCJKsc-Regular.otf", "Adobe", "font", false);
            b.licence = licence.into();
            Manifest { bundled: vec![b], ..Default::default() }
        };
        assert!(check(&root(), &noto("OFL-1.1"), &[], &l).is_empty());
        assert!(check(&root(), &noto("MIT"), &[], &l).iter().any(|p| p.contains("forbidden")));
        assert!(check(&root(), &noto(""), &[], &l).iter().any(|p| p.contains("forbidden")), "an empty licence is not OFL");
        let icon = Manifest { asset: vec![asset("assets/icons/x.svg", "Adobe Inc.", "icon", "OFL-1.1")], ..Default::default() };
        assert!(check(&root(), &icon, &[], &l).iter().any(|p| p.contains("from Adobe is forbidden")));
    }

    #[test]
    fn adobe_icons_are_rejected() {
        let m = Manifest { asset: vec![asset("assets/icons/x.svg", "Adobe Inc.", "icon", "MIT")], ..Default::default() };
        let p = check(&root(), &m, &[], &lock(&[]));
        assert!(p.iter().any(|p| p.contains("from Adobe is forbidden")), "{p:?}");
    }

    #[test]
    fn disallowed_licences_are_rejected() {
        let m = Manifest { asset: vec![asset("assets/icons/x.svg", "Someone", "icon", "LicenseRef-Proprietary OR MIT")], ..Default::default() };
        let p = check(&root(), &m, &[], &lock(&[]));
        assert!(p.iter().any(|p| p.contains("not on the allowlist")), "{p:?}");
    }

    #[test]
    fn terms_of_test_data_hold_for_no_shipped_file() {
        let problems = |path: &str, licence: &str| {
            let m = Manifest { asset: vec![asset(path, "Independent JPEG Group", "data", licence)], ..Manifest::default() };
            check(&root(), &m, &[], &lock(&[])).iter().filter(|p| p.contains("allowlist")).count()
        };
        for licence in ["IJG", "LicenseRef-Fogra"] {
            assert_eq!(problems("crates/jpeg/tests/data/a.jpg", licence), 0);
            assert_eq!(problems("crates/jpeg/src/a.jpg", licence), 1, "{licence} in a file a program could contain");
            assert_eq!(problems("assets/tests/data/a.jpg", licence), 1);
        }
    }

    #[test]
    fn changed_file_fails_hash_check() {
        let mut a = asset("assets/icons/accessibility.svg", "Lucide", "icon", "ISC");
        a.sha256 = Some("0".repeat(64));
        let p = check(&root(), &Manifest { asset: vec![a], ..Default::default() }, &[], &lock(&[]));
        assert!(p.iter().any(|p| p.contains("SHA-256 does not match")), "{p:?}");
    }

    #[test]
    fn adobe_data_only_on_the_closed_list() {
        let l = lock(&[("other", "1.0.0")]);
        // No dependency brings any: what hayro-cmap and hayro-interpret brought is in our own crates now.
        assert!(ADOBE_DATA_ALLOWED.is_empty());
        let sneaky = Manifest { bundled: vec![bundled("other", "fonts/Myriad.otf", "Adobe", "data", true)], ..Default::default() };
        assert!(check(&root(), &sneaky, &[], &l).iter().any(|p| p.contains("closed list")));
        let font = Manifest { bundled: vec![bundled("other", "assets/cmaps.brotli", "Adobe", "font", true)], ..Default::default() };
        assert!(check(&root(), &font, &[], &l).iter().any(|p| p.contains("forbidden")));
    }

    #[test]
    fn first_party_adobe_data_only_on_the_closed_list() {
        let l = lock(&[]);
        let adobe = |path: &str, kind: &str| {
            let mut a = asset(path, "Adobe", kind, "MIT");
            a.adobe_data = true;
            Manifest { asset: vec![a], ..Default::default() }
        };
        for path in ADOBE_DATA_FILES {
            assert_eq!(check(&root(), &adobe(path, "data"), &[], &l), [""; 0], "{path}");
        }

        // Any other first-party file claiming adobe_data is refused.
        assert!(check(&root(), &adobe("Cargo.toml", "data"), &[], &l).iter().any(|p| p.contains("closed list")));

        // A visual asset from Adobe is also forbidden, whichever file it is.
        for path in ["Cargo.toml", "crates/cmap/assets/cmaps.brotli"] {
            let problems = check(&root(), &adobe(path, "font"), &[], &l);
            assert!(problems.iter().any(|p| p.contains("forbidden")), "{path}");
            assert!(problems.iter().any(|p| p.contains("closed list")), "{path}");
        }
    }

    #[test]
    fn dependency_upgrade_forces_reaudit() {
        let m = Manifest { bundled: vec![bundled("other", "a.ttf", "Someone", "font", false)], ..Default::default() };
        assert!(check(&root(), &m, &[], &lock(&[("other", "2.0.0")])).iter().any(|p| p.contains("not in Cargo.lock")));
    }

    #[test]
    fn spdx_expressions_split() {
        assert_eq!(licence_ids("(MIT OR Apache-2.0) AND OFL-1.1").collect::<Vec<_>>(), ["MIT", "Apache-2.0", "OFL-1.1"]);
    }
}
