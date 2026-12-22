//! A file that can't be opened is refused with its reason, in the language of the interface.

use egui_kittest::Harness;
use halopdf_ui_egui::HaloPdfApp;

use crate::support::AppHarness as _;
use crate::support::{skip_without_catalogs, skip_without_glyphs};

/// One file for every reason a file is no readable PDF.
const FILES: [&[u8]; 17] = [
    b"",
    &[0; 4096],
    b"%PDF-1.7\n1 0 obj\n<< /Type /Font >>\nendobj\n%%EOF\n",
    b"%PDF-1.7\n1 0 obj\n<< /Type /Font >>\nendobj\n",
    b"\x89PNG\r\n\x1a\n",
    b"\xff\xd8\xff\xe0 JFIF",
    b"GIF89a",
    b"II*\0 picture",
    b"PK\x03\x04 [Content_Types].xml",
    b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1",
    b"{\\rtf1 text}",
    b"%!PS-Adobe-3.0",
    b"Rar!\x1a\x07",
    b"7z\xbc\xaf\x27\x1c",
    b"SQLite format 3\0",
    b"\n<!DOCTYPE html><html></html>",
    b"just some text",
];

/// The app with its interface drawn in `language`.
fn app(language: &str) -> Harness<'static, HaloPdfApp> {
    let mut h = crate::support::apps::harness();
    h.set_option("language", language).unwrap();
    h.run_steps(2);
    h
}

fn refusal(h: &mut Harness<'static, HaloPdfApp>, bytes: &[u8]) -> String {
    let ctx = h.ctx.clone();
    h.state_mut().open_bytes(&ctx, "file.pdf", None, bytes.to_vec()).expect_err("not a PDF")
}

#[test]
fn every_reason_a_file_cannot_be_opened_is_told_in_chinese() {
    let name = "every_reason_a_file_cannot_be_opened_is_told_in_chinese";
    if skip_without_catalogs(name) || skip_without_glyphs(name, "zh-hans", "") {
        return;
    }
    let mut app = app("zh-hans");
    for file in FILES {
        let told = refusal(&mut app, file);
        let reason = told.strip_prefix("无法作为 PDF 读取：").unwrap_or_else(|| panic!("{told}"));
        assert!(!reason.is_ascii() && !reason.contains("it is"), "{told}");
    }
    assert_eq!(refusal(&mut app, b""), "无法作为 PDF 读取：文件是空的（0 字节）");
}

#[test]
fn in_english_the_reason_reads_as_before() {
    assert_eq!(refusal(&mut app("en"), b""), "the file is not a readable PDF: it is empty (0 bytes)");
}
