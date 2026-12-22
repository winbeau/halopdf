//! The `worker` jobs that `check`, `fuzz`, `text-oracle` and `render-oracle` start for each file: they read a PDF
//! through `render` and `engine` and report on standard output, so a crash or a hang stays in the child.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A one-page PDF whose offsets are right, with the line "Hello worker" in Helvetica.
fn pdf() -> Vec<u8> {
    let content = "BT /F1 18 Tf 20 100 Td (Hello worker) Tj ET";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_string(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len() + 1),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
    out
}

/// A folder of this run's own, removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(test: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("halopdf-xtask-worker-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn worker(args: &[&str], file: &Path, more: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask")).arg("worker").args(args).arg(file).args(more).output().unwrap()
}

fn record(out: &Output) -> serde_json::Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stdout)))
}

#[test]
fn check_one_reports_a_good_file_as_ok() {
    let dir = Scratch::new("ok");
    let out = worker(&["check-one"], &dir.file("good.pdf", &pdf()), &["--dpi", "36"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let record = record(&out);
    assert_eq!(record["status"], "ok", "{record}");
    assert_eq!(record["pages"], 1);
    assert_eq!(record["failed_pages"], 0);
}

#[test]
fn check_one_names_a_file_that_does_not_open() {
    let dir = Scratch::new("garbage");
    let out = worker(&["check-one"], &dir.file("garbage.pdf", b"this is not a PDF at all"), &[]);
    assert!(out.status.success(), "a file that does not open is its own record, not a failed child: {}", String::from_utf8_lossy(&out.stderr));
    let status = record(&out)["status"].as_str().unwrap().to_string();
    assert!(status.starts_with("open-error:"), "{status}");
}

#[test]
fn check_one_says_when_the_file_cannot_be_read() {
    let dir = Scratch::new("missing");
    let out = worker(&["check-one"], &dir.0.join("not-there.pdf"), &[]);
    assert!(!out.status.success(), "the exit status says the read failed");
    assert_eq!(record(&out)["status"], "read-error");
}

#[test]
fn check_one_can_also_edit_and_save_what_it_opened() {
    let dir = Scratch::new("edit");
    let out = worker(&["check-one"], &dir.file("good.pdf", &pdf()), &["--dpi", "18", "--edit"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(record(&out)["status"], "ok");
}

#[test]
fn text_prints_the_text_of_the_page() {
    let dir = Scratch::new("text");
    let out = worker(&["text"], &dir.file("good.pdf", &pdf()), &[]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stdout).contains("Hello worker"), "{}", String::from_utf8_lossy(&out.stdout));
}

#[test]
fn render_writes_the_page_as_a_pam_image() {
    let dir = Scratch::new("render");
    let file = dir.file("good.pdf", &pdf());
    let pam = dir.0.join("page.pam");
    let out = worker(&["render"], &file, &["--page", "1", "--dpi", "72", "--out", &pam.to_string_lossy()]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let bytes = std::fs::read(&pam).unwrap();
    assert!(bytes.starts_with(b"P7\nWIDTH 200\nHEIGHT 200\nDEPTH 4\n"), "{}", String::from_utf8_lossy(&bytes[..bytes.len().min(60)]));
    assert!(bytes.len() > 200 * 200 * 4, "the header is followed by the pixels");
}

#[test]
fn render_refuses_a_page_the_file_does_not_have() {
    let dir = Scratch::new("render-missing-page");
    let file = dir.file("good.pdf", &pdf());
    let pam = dir.0.join("page.pam");
    let out = worker(&["render"], &file, &["--page", "9", "--out", &pam.to_string_lossy()]);
    assert!(!out.status.success());
    assert!(!pam.exists(), "no image is written for a page that is not drawn");
}

#[test]
fn an_unknown_job_is_a_usage_error() {
    let dir = Scratch::new("usage");
    let out = worker(&["frobnicate"], &dir.file("good.pdf", &pdf()), &[]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("usage"), "{}", String::from_utf8_lossy(&out.stderr));
}
