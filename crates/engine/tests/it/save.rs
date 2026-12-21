//! What a save writes and checks before it writes.

use std::sync::Arc;

use halopdf_engine::{Edit, EditError, Protection, Session};

use crate::support::pdf;

fn session(n: usize) -> (Session, halopdf_engine::DocId) {
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let id = s.open("a.pdf", None, Arc::new(pdf::pages(n, "")), None).unwrap();
    (s, id)
}

/// Issue #1329: an in-place save is incremental only when it keeps the file it is saving over:
/// protecting or sanitizing rewrites the file, a rotation does not.
#[test]
fn an_in_place_save_reports_a_required_rewrite_as_not_incremental() {
    let original = pdf::pages(3, "");
    let cases: [(&str, Edit, bool); 3] = [
        ("rotate", Edit::RotatePages { pages: vec![0], degrees: 90 }, true),
        ("protect", Edit::Protect(Protection { open_password: Some("openme".into()), ..Protection::default() }), false),
        ("remove hidden", Edit::Sanitize, false),
    ];
    for (name, edit, incremental) in cases {
        let mut s = Session::new().with_clock(|| 1_700_000_000);
        let id = s.open("a.pdf", None, Arc::new(original.clone()), None).unwrap();
        s.apply(id, edit).unwrap();
        let saved = s.save_bytes(id).unwrap();
        let kept = saved.starts_with(&original);
        // What the application reports as "incremental": the bytes extend the file as it was saved.
        let reported = saved.starts_with(&s.get(id).unwrap().saved_bytes());
        assert_eq!((reported, kept), (incremental, incremental), "{name}");
    }
}

/// #1664 repairs the missing page tree on open. The former #1698 failure fixture saves
/// successfully, keeping its page and pixels through a full rewrite.
#[test]
fn a_recovered_page_tree_survives_a_full_save() {
    let bodies: [&[u8]; 4] = [
        b"<< /Type /Catalog /Pages 3 0 R >>",
        b"<< /Type /Page /MediaBox [0 0 200 300] /Contents 4 0 R >>",
        b"[ 0 ]",
        b"<< /Length 18 >>\nstream\n0 0 m 100 100 l S\nendstream",
    ];
    let original = Arc::new(pdf::build(&bodies, ""));
    let mut s = Session::new();
    let id = s.open("damaged.pdf", None, original.clone(), None).unwrap();
    assert_eq!(s.get(id).unwrap().info.pages.len(), 1);
    let doc_bytes = s.get(id).unwrap().display.clone();
    let (width, height, pixels) = pdf::render(&doc_bytes, 0, 1.0);
    assert!(pixels.as_chunks::<4>().0.iter().any(|p| p[..3] != [255, 255, 255]), "the original page is not blank");
    let saved = s.save_full_bytes(id).unwrap();
    s.check_save(id, &saved).unwrap();
    s.mark_saved(id, saved.clone(), None).unwrap();
    assert!(!s.get(id).unwrap().dirty);
    assert_ne!(saved, original, "a full save writes the repaired page tree");

    let mut again = Session::new();
    let id = again.open("damaged.pdf", None, saved, None).unwrap();
    assert_eq!(again.get(id).unwrap().info.pages.len(), 1);
    let (new_width, new_height, new_pixels) = pdf::render(&again.get(id).unwrap().display.clone(), 0, 1.0);
    assert_eq!((new_width, new_height), (width, height));
    assert_eq!(new_pixels, pixels, "saving must preserve the recovered page's drawing");
}

/// Bytes that do not reopen as the document, or reopen with a page fewer, are refused before they
/// are written (`check_save`), and the document stays as it was: its state is not marked saved.
#[test]
fn invalid_save_bytes_are_refused_before_a_write_and_never_mark_saved() {
    let (mut s, id) = session(2);
    let saved = s.save_bytes(id).unwrap();
    s.check_save(id, &saved).unwrap();
    s.mark_saved(id, saved.clone(), Some("out.pdf".into())).unwrap();
    s.apply(id, Edit::RotatePages { pages: vec![1], degrees: 90 }).unwrap();
    let state = |s: &Session| {
        let doc = s.get(id).unwrap();
        (doc.dirty, doc.bytes.clone(), doc.path.clone(), doc.can_undo().map(str::to_owned))
    };
    let before = state(&s);
    assert!(before.0, "the rotation is unsaved");

    // A parse failure, and a valid PDF that loses a page.
    for bytes in [b"not a PDF".to_vec(), pdf::pages(1, "")] {
        let refused = s.check_save(id, &Arc::new(bytes)).expect_err("invalid output must be refused");
        assert!(matches!(refused, EditError::Reopen(_)), "{refused:?}");
        assert!(refused.to_string().contains("could not be reopened"), "{refused}");
        assert_eq!(state(&s), before, "failed validation must preserve document state");
    }

    // The bytes the document does write pass the check and mark it saved.
    let again = s.save_bytes(id).unwrap();
    s.check_save(id, &again).unwrap();
    s.mark_saved(id, again.clone(), None).unwrap();
    assert!(!s.get(id).unwrap().dirty);
    assert_ne!(again, saved);
}
