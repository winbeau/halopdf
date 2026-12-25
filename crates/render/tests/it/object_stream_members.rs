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

/// What the page's reader has of object 21, and whether the document model has it: it must not take part of an object for all.
fn cut(body: &str, next: usize) -> (Option<object::Object<'static>>, bool) {
    let bytes = packed(&format!("21 0 22 {next} "), body, &[0, 1]);
    let document = Document::open(Arc::new(bytes.clone())).unwrap();
    let edited = !matches!(&*document.get(ObjRef::new(21, 0)), Object::Null);
    let pdf: &'static Pdf = Box::leak(Box::new(Pdf::new(bytes).unwrap()));
    (pdf.xref().get(object::ObjectIdentifier::new(21, 0)), edited)
}

/// An array or dictionary that ends where the next object starts is shown as far as it is there, by whole items: what the page
/// draws with them is not hidden for the one that is lost. It is not edited, saved or redacted.
#[test]
fn an_array_or_dictionary_cut_short_is_shown_as_far_as_it_is_whole() {
    let numbers = |body: &str, next| match cut(body, next) {
        (Some(object::Object::Array(items)), false) => {
            let raw = items.raw_iter().map(|item| match item {
                object::MaybeRef::Ref(r) => format!("{} R", r.obj_number),
                object::MaybeRef::NotRef(object::Object::Number(n)) => n.as_i64().to_string(),
                object::MaybeRef::NotRef(_) => "other".into(),
            });
            Some(raw.collect::<Vec<_>>())
        }
        (None, _) => None,
        (other, edited) => panic!("{body}: {other:?}, edited: {edited}"),
    };
    for (body, next, want) in [
        ("[5 0 R 6 0 R]", 7, Some(vec!["5 R"])),
        ("[5 0 R 6 0 R]", 6, Some(vec!["5 R"])),
        ("[5 0 R 60 0 R]", 8, Some(vec!["5 R"])),
        ("[1 (a)(b)]", 6, Some(vec!["1", "other"])),
        ("[1 (a)(b)]", 5, Some(vec!["1"])),
        ("[1 [2 3] 4]", 7, Some(vec!["1"])),
        ("[1 2]", 1, Some(vec![])),
        ("(no array)", 3, None),
    ] {
        assert_eq!(numbers(body, next), want.map(|items| items.into_iter().map(str::to_owned).collect()), "{body} cut at {next}");
    }

    let body = "<< /A 1 /B [2 3] /C << /D 4 >> /E 5 >>";
    let keys = |next| match cut(body, next) {
        (Some(object::Object::Dict(dict)), false) => (
            ["A", "B", "C", "E"].into_iter().filter(|key| dict.contains_key(key)).collect::<String>(),
            dict.get::<i32>("A"),
            dict.get::<object::Array<'_>>("B").is_some(),
        ),
        other => panic!("cut at {next}: {other:?}"),
    };
    assert_eq!(keys(body.find("/E").unwrap()), ("ABC".into(), Some(1), true));
    assert_eq!(keys(body.find("4 >>").unwrap()), ("AB".into(), Some(1), true));
    assert_eq!(keys(body.find("3]").unwrap()), ("A".into(), Some(1), false));
    assert_eq!(keys(2), (String::new(), None, false));

    // All there: read as ever, whatever type is asked for.
    let (whole, edited) = cut("[1 2](b)", 5);
    assert!(edited && matches!(whole, Some(object::Object::Array(items)) if items.raw_iter().count() == 2));
}
