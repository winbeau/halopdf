//! Pages that are pasted, duplicated, extracted, inserted or combined keep what their digital signatures show and lose the
//! signatures. The pages look the same, so the app says it.

use egui_kittest::Harness;
use halopdf_ui_egui::{ExtractOptions, FilePurpose, HaloPdfApp};

use crate::support::AppHarness as _;
use crate::support::fixtures::{pdf_of, stream};
use crate::support::shown_notice;

const TOLD: &str = "The digital signatures on the copied pages stayed behind. Only what they show was kept, as stamps.";

/// Two pages, the first with a signature that shows as a box.
pub(crate) fn signed() -> Vec<u8> {
    pdf_of(&[
        b"<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [5 0 R] /SigFlags 3 >> >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 300 200] >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Annots [5 0 R] >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R >>".to_vec(),
        b"<< /Type /Annot /Subtype /Widget /FT /Sig /T (Seal) /V 6 0 R /Rect [20 20 180 60] /F 4 /P 3 0 R /AP << /N 7 0 R >> >>".to_vec(),
        b"<< /Type /Sig /Filter /Adobe.PPKLite /SubFilter /adbe.pkcs7.detached /ByteRange [0 1 2 1] /Contents <00> >>".to_vec(),
        stream("/Type /XObject /Subtype /Form /BBox [0 0 160 40]", b"0 0 160 40 re S"),
    ])
}

fn harness(bytes: Vec<u8>) -> Harness<'static, HaloPdfApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::support::apps::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "contract.pdf", None, bytes).unwrap();
        app
    });
    h.run_steps(3);
    h
}

fn told(h: &mut Harness<'static, HaloPdfApp>) -> bool {
    h.run_steps(3);
    shown_notice(h).is_some_and(|notice| notice == TOLD)
}

#[test]
fn pasting_a_page_says_that_its_signature_stayed_behind() {
    for (page, left) in [(0, true), (1, false)] {
        let mut h = harness(signed());
        h.state_mut().views[0].select_pages(&[page]);
        assert!(h.execute("page.copy"));
        assert!(h.execute("page.paste"));
        assert_eq!(told(&mut h), left, "page {}", page + 1);
        let doc = h.state().session.get(h.state().views[0].id).unwrap();
        assert_eq!((doc.info.pages.len(), doc.signatures.iter().filter(|s| s.signed).count()), (3, 1), "the copy has no signature");
    }
}

#[test]
fn duplicating_a_page_says_that_its_signature_stayed_behind() {
    for (page, left) in [(0, true), (1, false)] {
        let mut h = harness(signed());
        h.state_mut().views[0].select_pages(&[page]);
        assert!(h.execute("page.duplicate"));
        assert_eq!(told(&mut h), left, "page {}", page + 1);
        assert_eq!(h.state().session.get(h.state().views[0].id).unwrap().info.pages.len(), 3);
    }
}

#[test]
fn extracting_a_page_says_that_its_signature_stayed_behind() {
    for (pages, left) in [("1", true), ("2", false), ("1-2", true)] {
        let mut h = harness(signed());
        let ctx = h.ctx.clone();
        h.state_mut().extract_selection(&ctx, ExtractOptions { pages: pages.into(), ..Default::default() });
        assert_eq!(told(&mut h), left, "pages {pages}");
        assert_eq!(h.state().views.len(), 2, "the pages open as a document of their own");
    }
}

#[test]
fn inserting_and_combining_files_says_that_their_signatures_stayed_behind() {
    let unsigned = crate::support::fixtures::pdf_pages(1);
    let mut h = harness(unsigned.clone());
    let ctx = h.ctx.clone();
    h.state_mut().insert_files(&ctx, vec![("plain.pdf".into(), unsigned.clone())]);
    assert!(!told(&mut h), "nothing was signed");
    h.state_mut().insert_files(&ctx, vec![("signed.pdf".into(), signed()), ("plain.pdf".into(), unsigned.clone())]);
    assert!(told(&mut h), "one of the files was signed");

    for (range, left) in [("", true), ("2", false), ("2, 1", true)] {
        let mut h = harness(unsigned.clone());
        let ctx = h.ctx.clone();
        h.state_mut().use_files(&ctx, FilePurpose::Combine, vec![("signed.pdf".into(), signed()), ("plain.pdf".into(), unsigned.clone())]);
        h.run_steps(3);
        h.state_mut().combine_draft[0].range = range.into();
        h.state_mut().combine_staged(&ctx);
        assert_eq!(told(&mut h), left, "pages {range:?}");
        assert_eq!(h.state().views.len(), 2, "the combined document is open");
    }
}
