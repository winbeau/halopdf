//! Files whose object streams are damaged: the page is drawn from the same objects that editing and redaction work on. A member
//! that only one of the two readers found would be shown and not be removed under a mark.

use halopdf_cos::{Document, ObjRef, Object};
use halopdf_syntax::{Pdf, object};
use std::sync::Arc;

/// Objects 21 on, `count` of them, in object stream 10 at the places `at` says, with the pairs `index` before `body`.
fn packed(index: &str, body: &str, at: &[u16]) -> Vec<u8> {
    let data = format!("{index}{body}");
    let n = index.split_whitespace().count() / 2;
    let stored = [
        (1, "<< /Type /Catalog /Pages 2 0 R >>".to_string()),
        (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string()),
        (3, "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 10 10] >>".to_string()),
        (10, format!("<< /Type /ObjStm /N {n} /First {} /Length {} >>\nstream\n{data}\nendstream", index.len(), data.len())),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let size = 22 + at.len();
    let mut rows = vec![[0u8; 7]; size];
    let mut row = |num: usize, kind: u8, field: u32, last: u16| {
        let ([a, b, c, d], [e, f]) = (field.to_be_bytes(), last.to_be_bytes());
        rows[num] = [kind, a, b, c, d, e, f];
    };
    for (num, body) in &stored {
        row(*num, 1, out.len() as u32, 0);
        out.extend_from_slice(format!("{num} 0 obj\n{body}\nendobj\n").as_bytes());
    }
    for (i, place) in at.iter().enumerate() {
        row(21 + i, 2, 10, *place);
    }
    let xref = out.len();
    row(size - 1, 1, xref as u32, 0);
    let head = format!("{} 0 obj\n<< /Type /XRef /Size {size} /W [1 4 2] /Root 1 0 R /Length {} >>\nstream\n", size - 1, size * 7);
    out.extend_from_slice(head.as_bytes());
    out.extend(rows.concat());
    out.extend_from_slice(format!("\nendstream\nendobj\nstartxref\n{xref}\n%%EOF\n").as_bytes());
    out
}

/// Each packed object as the page's reader and as the document model read it, when it is a string.
fn read(bytes: Vec<u8>, count: usize) -> Vec<[Option<String>; 2]> {
    let pdf = Pdf::new(bytes.clone()).unwrap();
    let document = Document::open(Arc::new(bytes)).unwrap();
    let text = |s: &[u8]| String::from_utf8_lossy(s).into_owned();
    (21..21 + count as i32)
        .map(|num| {
            let shown = pdf.xref().get::<object::String<'_>>(object::ObjectIdentifier::new(num, 0)).map(|s| text(&s));
            let edited = match &*document.get(ObjRef::new(num as u32, 0)) {
                Object::String(s) => Some(text(&s.bytes)),
                _ => None,
            };
            [shown, edited]
        })
        .collect()
}

/// The pairs of the index and what follows it, the places the cross-reference table gives, and the strings to find there.
type Case = (&'static str, &'static str, &'static [u16], &'static [Option<&'static str>]);

#[test]
fn the_page_and_the_document_model_find_the_same_members() {
    let cases: [Case; 9] = [
        // Sound: in order, and stored in another order than listed.
        ("21 0 22 3 23 6 ", "(a)(b)(c)", &[0, 1, 2], &[Some("a"), Some("b"), Some("c")]),
        ("21 6 22 0 23 3 ", "(b)(c)(a)", &[0, 1, 2], &[Some("a"), Some("b"), Some("c")]),
        // The first lost its end, or all of it: it does not take in the second.
        ("21 0 22 6 ", "(mine next)", &[0, 1], &[None, None]),
        ("21 0 22 3 ", "<61(b)", &[0, 1], &[None, Some("b")]),
        ("21 0 22 2 ", " \n(b)", &[0, 1], &[None, Some("b")]),
        // Empty ones at the offset of the one after them.
        ("21 0 22 0 23 3 ", "(b)(c)", &[0, 1, 2], &[None, Some("b"), Some("c")]),
        ("21 0 22 3 23 3 ", "(a)(c)", &[0, 1, 2], &[Some("a"), None, Some("c")]),
        // The cross-reference table has them at the wrong places, and one that the stream does not list.
        ("21 0 22 3 ", "(a)(b)", &[1, 7], &[Some("a"), Some("b")]),
        ("21 0 99 3 ", "(a)(b)", &[0, 1], &[Some("a"), None]),
    ];
    for (index, body, at, want) in cases {
        let want: Vec<_> = want.iter().map(|s| [s.map(str::to_owned), s.map(str::to_owned)]).collect();
        assert_eq!(read(packed(index, body, at), at.len()), want, "{index}{body}");
    }
}
