//! The child-process half of the corpus sweep, the fuzzer and the oracles.
//!
//! `cargo xtask check`, `fuzz`, `text-oracle` and `render-oracle` open hostile or odd files, so each file goes
//! to a *separate process* with a wall-clock limit: a hang, a panic or an abort in any dependency is observed and
//! reported instead of taking the sweep down. That process is this program started again as
//! `xtask worker <job> …` (built in release mode, see [`crate::gates::release_exe`]); it is not in the command
//! list. The jobs call `render` and `engine` directly, as the app does:
//!
//! - `worker check-one <file> [--dpi N] [--edit]`: open, inspect, render and read the text of every page, and
//!   with `--edit` also run the object layer end to end. Prints one JSON line.
//! - `worker text <file>`: the text of every page, pages separated by a form feed.
//! - `worker render <file> --page N --dpi D --out <file.pam>`: one page as a netpbm RGB_ALPHA image.
//!
//! The file is always the first argument after the job.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, anyhow, bail};
use halopdf_render::{PageRenderer, RenderConfig, RenderRequest, RequestKind, inspect};

/// Largest input file read into memory (512 MiB).
const MAX_INPUT: u64 = 512 * 1024 * 1024;

/// Pages checked per file: a file of thousands of pages would otherwise dominate a sweep.
const MAX_PAGES: usize = 500;

/// The file at `path`, read no further than [`MAX_INPUT`]: a name that leads to something endless (a device, a
/// pipe nobody closes) fails at the cap instead of filling memory.
fn read(path: &str) -> anyhow::Result<Arc<Vec<u8>>> {
    use std::io::Read as _;
    let mut bytes = Vec::new();
    std::fs::File::open(path).and_then(|f| f.take(MAX_INPUT + 1).read_to_end(&mut bytes)).with_context(|| path.to_string())?;
    if bytes.len() as u64 > MAX_INPUT {
        bail!("{path}: the file is larger than 512 MiB");
    }
    Ok(Arc::new(bytes))
}

/// One line on standard output; an error when it can't be written (the line is the job's answer).
fn emit(line: &str) -> anyhow::Result<()> {
    let mut stdout = std::io::stdout().lock();
    writeln!(stdout, "{line}").and_then(|()| stdout.flush()).context("standard output")
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i.checked_add(1)?)).map(String::as_str)
}

fn dpi_flag(args: &[String], default: &str) -> anyhow::Result<f32> {
    let value = flag(args, "--dpi").unwrap_or(default);
    value
        .parse::<f32>()
        .ok()
        .filter(|dpi| dpi.is_finite() && *dpi > 0.0)
        .ok_or_else(|| anyhow!("bad --dpi: expected a positive number of dots per inch, got {value:?}"))
}

/// `xtask worker <job> …`.
pub fn run(args: &[String]) -> anyhow::Result<()> {
    let job = args.first().map(String::as_str);
    let rest = args.get(1..).unwrap_or_default();
    let file = rest.first().map(String::as_str).filter(|a| !a.starts_with("--"));
    match (job, file) {
        (Some("check-one"), Some(file)) => check_one(file, rest),
        (Some("text"), Some(file)) => text(file),
        (Some("render"), Some(file)) => render(file, rest),
        _ => bail!("worker: usage: worker check-one|text|render <file> [--dpi N] [--page N] [--out FILE] [--edit]"),
    }
}

fn check_one(path: &str, args: &[String]) -> anyhow::Result<()> {
    let dpi = dpi_flag(args, "36")?;
    let start = Instant::now();
    let ms = |start: Instant| u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
    // A file that can't be read (past the input cap, say) is this file's record, not a crash of the child.
    let bytes = match read(path) {
        Ok(bytes) => bytes,
        Err(e) => {
            let detail = format!("{e:#}");
            let status = if detail.contains("larger than") { "input-too-large" } else { "read-error" };
            let line = serde_json::json!({ "file": path, "status": status, "pages": 0, "failed_pages": 0, "warnings": 0,
                "ms": ms(start), "detail": detail.chars().take(400).collect::<String>() });
            emit(&line.to_string())?;
            // (the record is the answer `check` reads; the error and exit status are for a direct run)
            return Err(e);
        }
    };
    let (status, pages, failed, detail, warnings) = match inspect(bytes.clone(), None) {
        Err(e) => (format!("open-error:{}", short(&e.to_string())), 0, 0, e.to_string(), 0),
        Ok(info) => {
            let mut renderer = PageRenderer::new(bytes.clone(), RenderConfig::default());
            let mut failed = Vec::new();
            for page in 0..info.pages.len().min(MAX_PAGES) {
                let pixels =
                    renderer.render(RenderRequest { page, kind: RequestKind::Pixels, tile: None, scale: dpi / 72.0, tag: 0, preview: false });
                let text = renderer.render(RenderRequest { page, kind: RequestKind::Text, tile: None, scale: 1.0, tag: 0, preview: false });
                if let Some(e) = text.error {
                    failed.push(format!("p{} text: {e}", page + 1));
                }
                if let Some(e) = pixels.error {
                    failed.push(format!("p{}: {e}", page + 1));
                }
            }
            let status = if failed.is_empty() { "ok" } else { "page-errors" };
            (status.to_string(), info.pages.len(), failed.len(), failed.join(" | "), info.warnings.len())
        }
    };
    // `--edit` (fuzzing): also run our own object layer end to end, with no panic safety net, so a panic in cos
    // shows up as a crash of this process.
    if args.iter().any(|a| a == "--edit") {
        edit_round_trip(&bytes);
    }
    let line = serde_json::json!({ "file": path, "status": status, "pages": pages, "failed_pages": failed, "warnings": warnings,
        "ms": ms(start), "detail": detail.chars().take(400).collect::<String>() });
    emit(&line.to_string())
}

/// Open with cos, touch every object, edit the catalog, save incrementally and in full (both output styles), and
/// reopen each result. Errors are fine; panics, hangs and aborts are bugs.
fn edit_round_trip(bytes: &Arc<Vec<u8>>) {
    use halopdf_cos::{DecodeBudget, Document, Object, SaveOptions, write_full, write_incremental};
    let Ok(mut doc) = Document::open(bytes.clone()) else { return };
    // One allowance for every stream, charged for what each decode did (failed ones too), so many small bombs
    // can't each inflate to the per-stream limit.
    let mut budget = DecodeBudget::page();
    for num in doc.object_numbers().into_iter().take(20_000) {
        if budget.exhausted() {
            break;
        }
        if let Ok(o) = doc.try_get(num)
            && let Object::Stream(s) = &*o
        {
            let _ = budget.decode(s);
        }
    }
    if let Some(root) = doc.root() {
        let _ = doc.update_dict(root, |d| d.set(b"HaloPDFFuzz".to_vec(), Object::Bool(true)));
    }
    let classic = SaveOptions { object_streams: false, ..SaveOptions::default() };
    for out in [write_incremental(&doc, &SaveOptions::default()), write_full(&doc, &SaveOptions::default()), write_full(&doc, &classic)]
        .into_iter()
        .flatten()
    {
        if let Ok(again) = Document::open(Arc::new(out)) {
            let _ = again.root().map(|r| again.get(r));
        }
    }
}

/// The first words of an error, as one lower-case token for the status column.
fn short(s: &str) -> String {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).take(4).collect::<Vec<_>>().join("-").to_lowercase()
}

fn text(path: &str) -> anyhow::Result<()> {
    let bytes = read(path)?;
    let mut renderer = PageRenderer::new(bytes, RenderConfig::default());
    let mut failed = Vec::new();
    for page in 0..renderer.page_count() {
        let out = renderer.render(RenderRequest { page, kind: RequestKind::Text, tile: None, scale: 1.0, tag: 0, preview: false });
        if let Some(e) = out.error {
            failed.push(format!("page {}: {e}", page + 1));
            continue;
        }
        if page > 0 {
            emit("\u{c}")?;
        }
        emit(&out.text.map(|t| t.plain_text()).unwrap_or_default())?;
    }
    if failed.is_empty() { Ok(()) } else { Err(anyhow!("text: {}", failed.join("; "))) }
}

fn render(path: &str, args: &[String]) -> anyhow::Result<()> {
    let page: usize = flag(args, "--page")
        .unwrap_or("1")
        .parse()
        .ok()
        .filter(|page| *page > 0)
        .ok_or_else(|| anyhow!("bad --page: expected a positive page number"))?;
    let dpi = dpi_flag(args, "96")?;
    let out = flag(args, "--out").ok_or_else(|| anyhow!("render: missing --out <file.pam>"))?;
    let bytes = read(path)?;
    // The app renders a display copy that draws comments missing their /AP streams and the state of named-layer
    // signatures; the oracle compares that, not the file's bare content.
    let display = halopdf_engine::display_bytes_for(bytes, None);
    let mut renderer = PageRenderer::new(display, RenderConfig { reject_oversize: true, ..Default::default() });
    let pixels = renderer.render(RenderRequest { page: page - 1, kind: RequestKind::Pixels, tile: None, scale: dpi / 72.0, tag: 0, preview: false });
    if let Some(e) = pixels.error {
        bail!("{e}");
    }
    // PAM (netpbm RGB_ALPHA): the raw premultiplied pixels.
    let mut pam = format!("P7\nWIDTH {}\nHEIGHT {}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n", pixels.width, pixels.height).into_bytes();
    pam.extend_from_slice(&pixels.rgba);
    std::fs::write(out, pam).with_context(|| out.to_string())
}

/// Every `.pdf` under `paths`, sorted; a directory is walked once however many links lead to it.
fn collect(paths: &[&Path]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    let mut visited = std::collections::HashSet::new();
    while let Some(p) = stack.pop() {
        if p.is_dir() {
            let Ok(identity) = p.canonicalize() else {
                eprintln!("{}: could not resolve directory", p.display().to_string().escape_debug());
                continue;
            };
            if !visited.insert(identity) {
                continue;
            }
            if let Ok(entries) = std::fs::read_dir(&p) {
                stack.extend(entries.flatten().map(|e| e.path()));
            }
        } else if p.extension().and_then(std::ffi::OsStr::to_str).is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
            out.push(p);
        }
    }
    out.sort();
    out
}

/// Check every PDF under `root` in its own process and return one record per file (`file`, `status`, `pages`,
/// `failed_pages`, `warnings`, `ms`, `detail`). `status` is `ok`, `page-errors`, `open-error:…`, `read-error`,
/// `crash`, `timeout` or `harness-error`.
pub fn sweep(exe: &Path, root: &Path, timeout: Duration, dpi: u32) -> anyhow::Result<Vec<serde_json::Value>> {
    let files = collect(&[root]);
    if files.is_empty() {
        bail!("check: no PDF files found in {}", root.display());
    }
    let mut results = Vec::new();
    let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
    for (n, file) in files.iter().enumerate() {
        let record = check_in_child(exe, file, dpi, timeout);
        let status = record["status"].as_str().unwrap_or("?").to_string();
        *counts.entry(status.split(':').next().unwrap_or("?").to_string()).or_default() += 1;
        if status != "ok" {
            // One record per line: a file name or detail with a line break or a terminal control in it is written
            // escaped, so it can't forge another record (the JSON report keeps both).
            let detail: String = record["detail"].as_str().unwrap_or("").chars().take(160).collect();
            eprintln!(
                "[{}/{}] {:<28} {}  {}",
                n + 1,
                files.len(),
                status.escape_debug().to_string(),
                file.display().to_string().escape_debug(),
                detail.escape_debug()
            );
        }
        results.push(record);
    }
    eprintln!("\nchecked {} files: {counts:?}", files.len());
    Ok(results)
}

fn check_in_child(exe: &Path, file: &Path, dpi: u32, timeout: Duration) -> serde_json::Value {
    let file_s = file.to_string_lossy().to_string();
    let child =
        Command::new(exe).args(["worker", "check-one", &file_s, "--dpi", &dpi.to_string()]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => return serde_json::json!({ "file": file_s, "status": "harness-error", "detail": e.to_string() }),
    };
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut out = String::new();
                if let Some(mut so) = child.stdout.take() {
                    use std::io::Read as _;
                    let _ = so.read_to_string(&mut out);
                }
                return match serde_json::from_str::<serde_json::Value>(out.trim()) {
                    Ok(v) => v,
                    Err(_) => serde_json::json!({ "file": file_s, "status": "crash", "detail": format!("child exited with {status}") }),
                };
            }
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return serde_json::json!({ "file": file_s, "status": "timeout", "detail": format!("exceeded {}s", timeout.as_secs()) });
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return serde_json::json!({ "file": file_s, "status": "harness-error", "detail": e.to_string() }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collect_finds_every_pdf_once_in_order_and_ignores_the_rest() {
        let dir = std::env::temp_dir().join(format!("halopdf-xtask-collect-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("b/deep")).unwrap();
        for name in ["z.pdf", "a.PDF", "notes.txt", "b/m.pdf", "b/deep/c.pdf"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        // A link back up the tree must not make the walk see the same folder twice.
        #[cfg(unix)]
        std::os::unix::fs::symlink(&dir, dir.join("b/loop")).unwrap();
        let found: Vec<String> = collect(&[dir.as_path()]).iter().map(|p| p.strip_prefix(&dir).unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(found, ["a.PDF", "b/deep/c.pdf", "b/m.pdf", "z.pdf"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn short_keeps_the_first_four_words_of_an_error() {
        assert_eq!(short("Invalid xref table: object 12 is missing, really"), "invalid-xref-table-object");
    }
}
