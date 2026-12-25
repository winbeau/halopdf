//! A file written anew would lose a page whose content can't be read, so the save is refused. The refusal is in the
//! language of the interface, names the way out, and stays until it is closed.

use std::sync::Arc;

use egui_kittest::Harness;
use halopdf_engine::Edit;
use halopdf_host::{Picked, ScriptedFiles};
use halopdf_ui_egui::{HaloPdfApp, SaveTarget};

use crate::support::fixtures::stream;
use crate::support::{shown_notice, skip_without_catalogs, skip_without_glyphs};

/// Two pages; the second one's content is a member of an object stream that has lost its end. The page tree and the
/// cross-reference data are gone too where the file is to be `repaired` as it opens, by writing it again.
fn unreadable(repaired: bool) -> Vec<u8> {
    let cut = "[8 0 R ";
    let index = format!("7 0 9 {} ", cut.len());
    let page = |contents: &str| {
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Resources << /Font << /F1 3 0 R >> >> /Contents {contents} >>").into_bytes()
    };
    let bodies: [(usize, Vec<u8>); 8] = [
        (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
        (2, format!("<< /Type /Pages /{} [4 0 R 5 0 R] /Count 2 >>", if repaired { "Gone" } else { "Kids" }).into_bytes()),
        (3, b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec()),
        (4, page("6 0 R")),
        (5, page("7 0 R")),
        (6, stream("", b"BT /F1 24 Tf 20 150 Td (FIRST) Tj ET")),
        (8, stream("", b"BT /F1 24 Tf 20 100 Td (SECOND) Tj ET")),
        (10, stream(&format!("/Type /ObjStm /N 2 /First {}", index.len()), format!("{index}{cut}6 0 R]").as_bytes())),
    ];
    let in_file = |at: usize| [1, (at >> 8) as u8, at as u8, 0];
    let mut rows = [[0u8; 4]; 12];
    let mut out = b"%PDF-1.7\n".to_vec();
    for (number, body) in &bodies {
        rows[*number] = in_file(out.len());
        out.extend_from_slice(format!("{number} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    if repaired {
        return out;
    }
    (rows[7], rows[9]) = ([2, 0, 10, 0], [2, 0, 10, 1]);
    let at = out.len();
    rows[11] = in_file(at);
    out.extend_from_slice(b"11 0 obj\n");
    out.extend_from_slice(&stream("/Type /XRef /Size 12 /Root 1 0 R /W [1 2 1]", &rows.concat()));
    out.extend_from_slice(format!("\nendobj\nstartxref\n{at}\n%%EOF\n").as_bytes());
    out
}

fn harness(language: &'static str, file: Vec<u8>) -> (Harness<'static, HaloPdfApp>, Arc<ScriptedFiles>) {
    let files = Arc::new(ScriptedFiles::answering([(); 2].map(|()| Picked::Paths(vec!["/scripted/copy.pdf".into()]))));
    let app_files = files.clone();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::support::apps::app_with_files(app_files);
        app.set_option(&egui::Context::default(), "language", language).unwrap();
        app.open_bytes(&egui::Context::default(), "doc.pdf", None, file).unwrap();
        app
    });
    h.run_steps(4);
    (h, files)
}

fn save_as(h: &mut Harness<'static, HaloPdfApp>) -> String {
    let ctx = h.ctx.clone();
    h.state_mut().save_active(&ctx, SaveTarget::As);
    h.run_steps(6);
    shown_notice(h).expect("the refusal is told")
}

#[test]
fn a_refusal_to_lose_a_page_is_told_in_chinese_with_the_way_out() {
    let name = "a_refusal_to_lose_a_page_is_told_in_chinese_with_the_way_out";
    if skip_without_catalogs(name) || skip_without_glyphs(name, "zh-hans", "") {
        return;
    }
    let (mut h, files) = harness("zh-hans", unreadable(false));
    let told = save_as(&mut h);
    assert!(told.contains("第 2 页有无法读取的内容。重新写出的文件会丢失它。直接保存到原文件仍然可以，并且会保留这些内容。"), "{told}");
    // A deleted page has every save write the file anew.
    let ctx = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx, Edit::DeletePages { pages: vec![0] }));
    let told = save_as(&mut h);
    assert!(
        told.contains(
            "第 1 页有无法读取的内容。重新写出的文件会丢失它。这份文档现在每次保存都会重写整个文件：请删除这一页，或撤销造成整份重写的更改。"
        ),
        "{told}"
    );
    assert!(files.file(std::path::Path::new("/scripted/copy.pdf")).is_none(), "nothing was written");
}

/// Only the original file still has what a copy written without it lacks: here the copy a repair made.
#[test]
fn a_copy_that_lacks_a_page_names_the_original_file_in_chinese() {
    let name = "a_copy_that_lacks_a_page_names_the_original_file_in_chinese";
    if skip_without_catalogs(name) || skip_without_glyphs(name, "zh-hans", "") {
        return;
    }
    let (mut h, files) = harness("zh-hans", unreadable(true));
    let told = save_as(&mut h);
    let expected = "第 2 页有无法读取的内容。这份副本里已经没有这些内容，只有原文件里还有。请删除这一页再保存其余部分，或回到原文件。";
    assert!(told.contains(expected), "{told}");
    assert!(files.file(std::path::Path::new("/scripted/copy.pdf")).is_none(), "nothing was written");
}

#[test]
fn a_refusal_to_lose_a_page_stays_until_it_is_closed() {
    let (mut h, _files) = harness("en", unreadable(false));
    let told = save_as(&mut h);
    assert!(told.ends_with("An ordinary save over the original file still works and keeps it."), "{told}");
    // Forty seconds, longer than any other notice stays.
    h.run_steps(160);
    assert_eq!(shown_notice(&h), Some(told));
}
