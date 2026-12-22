//! A page whose content can't be read: a file written anew has nothing to write for it, so every
//! full rewrite refuses instead of saving the page blank. A save that appends keeps the page.

use std::sync::Arc;

use halopdf_engine::sign::{DigitalId, SignError, TimestampAuthority, dss::Evidence};
use halopdf_engine::{CombineSource, DocId, Edit, EditError, FieldConflicts, Protection, Session, SignOptions, SplitBy, optimize};

use crate::support::pdf;

/// `/Contents` of page 2 as the damaged member itself, and as an array with the member as a piece.
const SHAPES: [&str; 2] = ["7 0 R", "[6 0 R 7 0 R]"];
/// The damaged member: an array that has lost its end, which the next member's bytes complete.
const CUT: &str = "[8 0 R ";
const SOUND: &str = "[8 0 R]";

const APPENDS: &str =
    "Page 2 has content that can't be read. A newly written file would lose it. An ordinary save over the original file still works and keeps it.";
const REWRITES: &str = "has content that can't be read. A newly written file would lose it. Saving this document now always rewrites the whole file: delete the page, or undo the change that requires this.";

/// Two pages, "FIRST" and "SECOND". Object 7, on the way to the second page's content stream, is
/// `member` in object stream 10, right before object 9.
fn file(contents: &str, member: &str) -> Arc<Vec<u8>> {
    let index = format!("7 0 9 {} ", member.len());
    let members = format!("{index}{member}6 0 R]");
    let page = |contents: &str| {
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Resources << /Font << /F1 3 0 R >> >> /Contents {contents} >>").into_bytes()
    };
    let bodies: [(u8, Vec<u8>); 8] = [
        (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
        (2, b"<< /Type /Pages /Kids [4 0 R 5 0 R] /Count 2 >>".to_vec()),
        (3, b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec()),
        (4, page("6 0 R")),
        (5, page(contents)),
        (6, pdf::stream("", "BT /F1 24 Tf 20 150 Td (FIRST) Tj ET")),
        (8, pdf::stream("", "BT /F1 24 Tf 20 100 Td (SECOND) Tj ET")),
        (10, pdf::stream(&format!("/Type /ObjStm /N 2 /First {}", index.len()), members)),
    ];
    let in_file = |at: usize| [1, (at >> 8) as u8, at as u8, 0];
    let mut rows = [[0u8; 4]; 12];
    let mut out = b"%PDF-1.7\n".to_vec();
    for (number, body) in &bodies {
        rows[usize::from(*number)] = in_file(out.len());
        out.extend_from_slice(format!("{number} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    (rows[7], rows[9]) = ([2, 0, 10, 0], [2, 0, 10, 1]);
    let at = out.len();
    rows[11] = in_file(at);
    out.extend_from_slice(b"11 0 obj\n");
    out.extend_from_slice(&pdf::stream("/Type /XRef /Size 12 /Root 1 0 R /W [1 2 1]", rows.concat()));
    out.extend_from_slice(format!("\nendobj\nstartxref\n{at}\n%%EOF\n").as_bytes());
    Arc::new(out)
}

fn open(bytes: &Arc<Vec<u8>>) -> (Session, DocId) {
    // After the test certificate's start date.
    let mut s = Session::new().with_clock(|| 1_800_000_000);
    let id = s.open("a.pdf", None, bytes.clone(), None).unwrap();
    assert_eq!(s.get(id).unwrap().info.pages.len(), 2);
    (s, id)
}

fn refusal<T>(result: Result<T, EditError>) -> String {
    match result {
        Ok(_) => "written".into(),
        Err(e) => e.to_string(),
    }
}

fn title() -> Edit {
    Edit::SetInfo { key: "Title".into(), value: "T".into() }
}

#[test]
fn an_ordinary_save_keeps_a_page_whose_content_cannot_be_read() {
    for contents in SHAPES {
        let original = file(contents, CUT);
        let (mut s, id) = open(&original);
        s.apply(id, title()).unwrap();
        let saved = s.save_bytes(id).unwrap();
        s.check_save(id, &saved).unwrap();
        assert!(saved.len() > original.len() && saved.starts_with(&original), "{contents}: the save appends");
        for page in 0..2 {
            assert_eq!(pdf::text(&saved, page), pdf::text(&original, page), "{contents}: page {page} reads as before");
        }
    }
}

#[test]
fn save_as_refuses_to_lose_content_that_cannot_be_read() {
    for contents in SHAPES {
        let (mut s, id) = open(&file(contents, CUT));
        assert_eq!(refusal(s.save_full_bytes(id)), APPENDS, "{contents}");
        s.apply(id, title()).unwrap();
        assert_eq!(refusal(s.save_full_bytes(id)), APPENDS, "{contents}, edited");
    }
}

#[test]
fn a_save_that_rewrites_the_file_refuses_to_lose_content_that_cannot_be_read() {
    let protect = || Edit::Protect(Protection { open_password: Some("openme".into()), ..Protection::default() });
    // Deleting another page rewrites the file too, and moves the damaged page up.
    for (edit, page) in [(protect(), 2), (Edit::DeletePages { pages: vec![0] }, 1)] {
        let (mut s, id) = open(&file(SHAPES[0], CUT));
        s.apply(id, edit).unwrap();
        assert_eq!(refusal(s.save_bytes(id)), format!("Page {page} {REWRITES}"));
        // Both ways out the message names.
        s.undo(id).unwrap();
        s.save_bytes(id).unwrap();
        s.apply(id, Edit::DeletePages { pages: vec![1] }).unwrap();
        let saved = s.save_bytes(id).unwrap();
        assert_eq!(pdf::text(&saved, 0), "FIRST");
    }
    // A file with no usable cross-reference data is rewritten by every save.
    let mut damaged = file(SHAPES[0], CUT).to_vec();
    let end = damaged.windows(9).rposition(|w| w == b"startxref").unwrap();
    damaged.truncate(end);
    let (s, id) = open(&Arc::new(damaged));
    assert_eq!(refusal(s.save_bytes(id)), format!("Page 2 {REWRITES}"));
}

#[test]
fn optimizing_refuses_to_lose_content_that_cannot_be_read() {
    let (s, id) = open(&file(SHAPES[0], CUT));
    assert_eq!(refusal(s.optimized_bytes(id, &optimize::Settings::default(), &[])), APPENDS);
    assert_eq!(refusal(s.reduced_bytes(id)), APPENDS);
}

#[test]
fn extracting_refuses_only_the_page_whose_content_cannot_be_read() {
    let (s, id) = open(&file(SHAPES[0], CUT));
    assert_eq!(refusal(s.extract(id, &[1])), APPENDS);
    assert_eq!(pdf::text(&s.extract(id, &[0]).unwrap(), 0), "FIRST");
}

#[test]
fn splitting_refuses_to_lose_content_that_cannot_be_read() {
    let (s, id) = open(&file(SHAPES[0], CUT));
    assert_eq!(refusal(s.split(id, &SplitBy::PageCount(1))), APPENDS);
    assert_eq!(refusal(s.split_by_size(id, 1)), APPENDS);
}

#[test]
fn combining_names_the_file_whose_content_cannot_be_read() {
    let (sound, damaged) = (Arc::new(pdf::pages(1, "")), file(SHAPES[0], CUT));
    let s = Session::new();
    let source = |range: Option<&str>| -> Vec<CombineSource> {
        vec![("sound.pdf".into(), sound.clone(), None), ("damaged.pdf".into(), damaged.clone(), range.map(Into::into))]
    };
    let expected = format!("couldn't use damaged.pdf: {APPENDS}");
    let each = |range: Option<&str>| s.combine_each(source(range).into_iter().map(Ok::<_, EditError>)).map(Option::unwrap);
    // The damaged file's pages as two runs of one file.
    let grouped = |second: &str| {
        let mut sources = source(Some("1"));
        sources.push(("damaged.pdf".into(), damaged.clone(), Some(second.into())));
        s.combine_grouped(&sources, &[1, 2, 2], &[])
    };
    assert_eq!(refusal(s.combine(&[("sound.pdf".into(), sound.clone()), ("damaged.pdf".into(), damaged.clone())])), expected, "combine");
    assert_eq!(refusal(s.combine_ranges(&source(None))), expected, "combine_ranges");
    assert_eq!(refusal(s.combine_unlocked_reporting(&source(Some("2")), &[], FieldConflicts::Rename)), expected, "combine_unlocked_reporting");
    assert_eq!(refusal(each(None)), expected, "combine_each");
    assert_eq!(refusal(grouped("2")), expected, "combine_grouped");
    // Its sound page can be combined.
    for (name, combined) in [("ranges", s.combine_ranges(&source(Some("1")))), ("each", each(Some("1"))), ("grouped", grouped("1"))] {
        assert_eq!(pdf::text(&combined.unwrap(), 1), "FIRST", "{name}");
    }
}

/// Never asked: the refusal comes before anything is stamped.
struct Unreachable;
impl TimestampAuthority for Unreachable {
    fn timestamp(&self, _: &[u8]) -> Result<Vec<u8>, SignError> {
        Err(SignError::Crypto("the timestamp authority was asked".into()))
    }
}

/// Signing writes the file as a save does, in full after a page was deleted.
#[test]
fn signing_refuses_to_lose_content_that_cannot_be_read() {
    let p12 = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../sign/tests/data/ec-p256.p12")).unwrap();
    let identity: DigitalId = halopdf_engine::sign::pkcs12::open(&p12, "test").unwrap();
    let options = || SignOptions { rect: None, ..SignOptions::default() };
    let original = file(SHAPES[0], CUT);
    let (mut s, id) = open(&original);
    assert!(s.sign(id, &identity, options()).unwrap().starts_with(&original), "signing the file as it is appends");
    s.apply(id, Edit::DeletePages { pages: vec![0] }).unwrap();
    let expected = format!("Page 1 {REWRITES}");
    assert_eq!(refusal(s.sign(id, &identity, options())), expected, "sign");
    assert_eq!(refusal(s.sign_with_timestamp(id, &identity, options(), &Unreachable)), expected, "sign_with_timestamp");
    assert_eq!(refusal(s.timestamp_document(id, &Unreachable, String::new())), expected, "timestamp_document");
    assert_eq!(refusal(s.embed_ltv(id, &Evidence::default())), expected, "embed_ltv");
}

/// The same file with the member whole: nothing is refused, and both pages are written.
#[test]
fn content_reached_through_a_sound_object_stream_is_written() {
    let bytes = file(SHAPES[0], SOUND);
    let (s, id) = open(&bytes);
    let written = [
        ("save as", s.save_full_bytes(id).unwrap()),
        ("optimize", s.reduced_bytes(id).unwrap().0),
        ("extract", s.extract(id, &[0, 1]).unwrap()),
        ("combine", s.combine(&[("a.pdf".into(), bytes.clone())]).unwrap()),
    ];
    for (name, out) in written {
        assert_eq!([pdf::text(&out, 0), pdf::text(&out, 1)], ["FIRST", "SECOND"], "{name}");
    }
}
