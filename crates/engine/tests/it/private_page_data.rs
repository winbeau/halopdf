//! Pages are looked through without the private data other programs leave on them (`/PieceInfo`);
//! it stays in the document, and in what is saved.

use std::sync::Arc;

use halopdf_cos::{Document, ObjRef, Object};
use halopdf_engine::{Edit, Session};

/// Two pages with private data; the first one's holds the number 41, the second one's 42.
fn document() -> Vec<u8> {
    let page = |n: u32| {
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Resources << >> /PieceInfo << /InDesign << /Private << /Mark {n} >> >> >> /LastModified (D:20260101) >>"
        )
    };
    let objects =
        ["<< /Type /Catalog /Pages 2 0 R >>".to_string(), "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_string(), page(41), page(42)];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
    out
}

/// The number in a page's private data.
fn mark(doc: &Document, page: usize) -> Option<i64> {
    let page = halopdf_model::page_at(doc, page)?.obj;
    let whole = doc.get(page);
    let inner = |d: &halopdf_cos::Dict, key: &[u8]| d.get(key).and_then(Object::as_dict).cloned();
    inner(&inner(&inner(whole.as_dict()?, b"PieceInfo")?, b"InDesign")?, b"Private")?.get(b"Mark").and_then(Object::as_int)
}

#[test]
fn moving_and_turning_pages_keeps_their_private_data() {
    let mut s = Session::new();
    let id = s.open("two.pdf", None, Arc::new(document()), None).unwrap();
    s.apply(id, Edit::MovePages { pages: vec![1], to: 0 }).unwrap();
    s.apply(id, Edit::RotatePages { pages: vec![0], degrees: 90 }).unwrap();
    let saved = Document::open(s.get(id).unwrap().bytes.clone()).unwrap();
    assert_eq!([mark(&saved, 0), mark(&saved, 1)], [Some(42), Some(41)]);
}

#[test]
fn a_page_looked_through_is_the_page_as_edited() {
    let mut doc = Document::open(Arc::new(document())).unwrap();
    let original = doc.clone();
    let page = ObjRef::new(3, 0);
    let light = doc.get_without_piece_info(page);
    assert!(!light.as_dict().unwrap().contains(b"PieceInfo"));
    assert!(light.as_dict().unwrap().contains(b"LastModified"));
    assert_eq!(mark(&doc, 0), Some(41), "the page itself is whole");
    doc.update_dict(page, |d| d.set(b"Rotate".to_vec(), Object::Int(90))).unwrap();
    assert_eq!(mark(&doc, 0), Some(41));
    assert_eq!(doc.get_without_piece_info(page).as_dict().unwrap().get(b"Rotate"), Some(&Object::Int(90)));
    // A copy from before the edit still reads as it did, though both share what was read.
    assert!(!original.get_without_piece_info(page).as_dict().unwrap().contains(b"Rotate"));
    doc.free(page);
    assert_eq!(*doc.get_without_piece_info(page), Object::Null);
    assert_eq!(*doc.get_without_piece_info(ObjRef::new(4, 7)), Object::Null, "a reference of another generation");
}
