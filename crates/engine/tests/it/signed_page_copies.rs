//! Copies of a digitally signed page: the seal is still seen, but a copy isn't signed.

use std::sync::Arc;

use halopdf_engine::{DocId, Edit, EditError, Session};

use crate::support::pdf::{pages, render};

/// The first page as it is shown.
fn shown(s: &Session, id: DocId) -> (u32, u32, Vec<u8>) {
    render(&s.get(id).unwrap().display, 0, 1.0)
}

/// A page extracted from a signed document can be redacted, cleaned and given a password: it held
/// a copy of the signature, invalid from the start, and was refused as a signed document.
#[test]
fn a_page_taken_from_a_signed_document_shows_the_seal_and_is_not_signed() {
    let p12 = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../sign/tests/data/ec-p256.p12")).unwrap();
    let signer = halopdf_sign::pkcs12::open(&p12, "test").unwrap();
    let mut s = Session::new().with_clock(|| 1_800_000_000);
    let id = s.open("contract.pdf", None, Arc::new(pages(2, "")), None).unwrap();
    let blank = shown(&s, id);
    let seal = halopdf_sign::SignOptions { page: 0, rect: Some([20.0, 20.0, 180.0, 60.0]), ..Default::default() };
    let signed = s.sign(id, &signer, seal).unwrap();
    s.mark_signed(id, signed, None).unwrap();
    let sealed = shown(&s, id);
    assert_ne!(sealed, blank);
    assert!(matches!(s.apply(id, Edit::Sanitize), Err(EditError::SignedRewrite(_))));

    let copy = s.open("page.pdf", None, s.extract(id, &[0]).unwrap(), None).unwrap();
    assert!(!s.get(copy).unwrap().is_signed(), "{:?}", s.get(copy).unwrap().signatures);
    assert!(shown(&s, copy) == sealed, "the seal looks as it did");
    s.apply(copy, Edit::Sanitize).unwrap();

    // Within the document: one signature, before and after a save.
    s.apply(id, Edit::DuplicatePages { pages: vec![0], at: None }).unwrap();
    let again = s.open("again.pdf", None, s.save_bytes(id).unwrap(), None).unwrap();
    for id in [id, again] {
        assert_eq!(s.get(id).unwrap().signatures.len(), 1);
        assert_eq!(s.get(id).unwrap().info.pages.len(), 3);
    }
}
