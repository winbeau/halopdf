//! A page whose content can't be read: a file written anew has nothing to write for it, so every
//! full rewrite refuses instead of saving the page blank. A save that appends keeps the page.

use std::sync::Arc;

use halopdf_engine::sign::{DigitalId, SignError, TimestampAuthority, dss::Evidence};
use halopdf_engine::{
    CombineSource, DamagedPage, DocId, Edit, EditError, FieldConflicts, NewAnnotation, PageDamage, Protection, Session, Shape, SignOptions, SplitBy,
    Style, optimize,
};

use crate::page_damage::{Written, damaged, found_in, untidy};
use crate::support::pdf;

/// `/Contents` of page 2 as the damaged member itself, and as an array with the member as a piece.
const SHAPES: [&str; 2] = ["7 0 R", "[6 0 R 7 0 R]"];
/// The damaged member: an array that has lost its end, which the next member's bytes complete.
const CUT: &str = "[8 0 R ";
const SOUND: &str = "[8 0 R]";

const APPENDS: &str =
    "Page 2 has content that can't be read. A newly written file would lose it. An ordinary save over the original file still works and keeps it.";
const LEFT_OUT: &str = "has content that can't be read. This copy of the document no longer holds it, only the original file does. Delete the page to save the rest, or go back to the original file.";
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

/// What is left of the cut list is shown, and none of what the next object holds. That does not pass for the page's content: the
/// user is told, and nothing takes the page for whole. (The tests below are about the ways to save it.)
#[test]
fn a_page_shows_what_can_be_read_of_a_list_cut_short_and_is_not_saved_redacted() {
    for (contents, damage, shown) in [(SHAPES[0], PageDamage::Whole, "SECOND"), (SHAPES[1], PageDamage::Partial, "FIRST")] {
        let damaged = file(contents, CUT);
        assert_eq!(pdf::text(&damaged, 1).split_whitespace().collect::<Vec<_>>().join(" "), shown, "{contents}");
        assert!(pdf::render(&damaged, 1, 1.0) == pdf::render(&file(contents, SOUND), 1, 1.0), "{contents}: as with the list whole");
        assert_eq!(found_in(&damaged, None), [DamagedPage { page: 1, damage }], "{contents}");

        let (mut s, id) = open(&damaged);
        let quads = vec![[0.0, 300.0, 200.0, 300.0, 0.0, 0.0, 200.0, 0.0]];
        let shape = Shape::Redact { quads, overlay: String::new(), look: Default::default() };
        let mark = NewAnnotation { page: 1, style: Style::default_for(&shape), shape, contents: String::new(), author: "Reviewer".into() };
        s.apply(id, Edit::AddAnnotation(mark)).unwrap();
        s.apply(id, Edit::ApplyRedactions { pages: None }).unwrap();
        // What was shown can't be taken out of the file, so no file is written that is said to be redacted.
        for refused in [refusal(s.save_bytes(id)), refusal(s.save_full_bytes(id)), refusal(s.extract(id, &[1]))] {
            assert_eq!(refused, format!("Page 2 {REWRITES}"), "{contents}");
        }
    }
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
    let (s, id) = open(&without_xref(SHAPES[0], CUT));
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
    let expected = "couldn't use damaged.pdf: Page 2 has content that can't be read. Leave that page out.";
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

/// A way to a new file: its name, where the second page of the source is in the file, the password
/// it opens with, and the file or the refusal.
type NewFile = (&'static str, usize, Option<&'static str>, Result<Arc<Vec<u8>>, EditError>);

/// Every way to a new file from the three pages of `bytes`.
fn new_files(bytes: &Arc<Vec<u8>>) -> Vec<NewFile> {
    const PASSWORD: &str = "openme";
    let opened = |edit: Option<Edit>| {
        let mut s = Session::new().with_clock(|| 1_800_000_000);
        let id = s.open("a.pdf", None, bytes.clone(), None).unwrap();
        if let Some(edit) = edit {
            s.apply(id, edit).unwrap();
        }
        (s, id)
    };
    let (s, id) = opened(None);
    let (protected, p) = opened(Some(Edit::Protect(Protection { open_password: Some(PASSWORD.into()), ..Protection::default() })));
    let (shorter, d) = opened(Some(Edit::DeletePages { pages: vec![0] }));
    vec![
        ("save as", 1, None, s.save_full_bytes(id)),
        ("a new password", 1, Some(PASSWORD), protected.save_bytes(p)),
        ("another page deleted", 0, None, shorter.save_bytes(d)),
        ("optimize", 1, None, s.reduced_bytes(id).map(|r| r.0)),
        ("extract", 0, None, s.extract(id, &[1])),
        ("split", 0, None, s.split(id, &SplitBy::PageCount(1)).map(|parts| parts[1].2.clone())),
        ("combine", 1, None, s.combine(&[("a.pdf".into(), bytes.clone())])),
    ]
}

/// The notice and the saves agree: a new file is as damaged as the one it came from, so that it is
/// told of again, or it isn't written and the page is named. No damaged page becomes one that
/// passes for an empty page.
#[test]
fn a_new_file_keeps_the_damage_of_its_pages_or_is_refused() {
    for (what, bytes, damage, written) in damaged() {
        let bytes = Arc::new(bytes);
        for (way, page, password, file) in new_files(&bytes) {
            match (written, file) {
                (Written::AsItIs, Ok(file)) => assert_eq!(found_in(&file, password), [DamagedPage { page, damage }], "{what}: {way}"),
                (Written::Never, Err(e)) => {
                    // A copy of the second page is refused for that page of the document it comes from.
                    let named = if way == "another page deleted" { 1 } else { 2 };
                    assert!(e.to_string().contains(&format!("Page {named} has content that can't be read.")), "{what}: {way}: {e}");
                }
                (_, file) => panic!("{what}: {way}: {}", refusal(file)),
            }
        }
        // An ordinary save appends to the file, and the working file of one that can't is marked.
        let mut s = Session::new().with_clock(|| 1_800_000_000);
        let id = s.open("a.pdf", None, bytes.clone(), None).unwrap();
        s.apply(id, title()).unwrap();
        let saved = s.save_bytes(id).unwrap();
        assert!(saved.starts_with(&bytes), "{what}: an ordinary save appends");
        assert_eq!(found_in(&saved, None), [DamagedPage { page: 1, damage }], "{what}: an ordinary save");
        s.apply(id, Edit::DeletePages { pages: vec![0] }).unwrap();
        assert_eq!(found_in(&s.get(id).unwrap().bytes, None), [DamagedPage { page: 0, damage }], "{what}: the working file");
    }
}

/// The edits that bring pages of the file `bytes`, called b.pdf, into a document: `pages` of it
/// before the first page, and in place of the first page.
fn brought_in(bytes: &Arc<Vec<u8>>, pages: &[usize]) -> [Edit; 2] {
    let (name, bytes) = ("b.pdf".to_string(), bytes.clone());
    [
        Edit::InsertPagesFrom {
            name: name.clone(),
            bytes: bytes.clone(),
            pages: Some(pages.to_vec()),
            at: 0,
            field_conflicts: FieldConflicts::Rename,
        },
        Edit::ReplacePages { pages: vec![0], name, bytes, src_pages: pages.to_vec() },
    ]
}

/// Inserting and replacing pages goes by the same rule as writing a new file.
#[test]
fn pages_from_another_file_keep_their_damage_or_are_refused() {
    let mine = Arc::new(pdf::pages(1, ""));
    let bring = |edit: Edit| {
        let mut s = Session::new().with_clock(|| 1_800_000_000);
        let id = s.open("a.pdf", None, mine.clone(), None).unwrap();
        let done = s.apply(id, edit).map(|_| ());
        (s, id, done)
    };
    for (what, bytes, damage, written) in damaged() {
        let bytes = Arc::new(bytes);
        for edit in brought_in(&bytes, &[1]) {
            let (s, id, done) = bring(edit);
            match written {
                Written::AsItIs => {
                    done.unwrap();
                    assert_eq!(found_in(&s.save_bytes(id).unwrap(), None), [DamagedPage { page: 0, damage }], "{what}");
                }
                Written::Never => {
                    let why = refusal(done);
                    assert_eq!(why, "couldn't use b.pdf: Page 2 has content that can't be read. Leave that page out.", "{what}");
                    assert!(!s.get(id).unwrap().dirty, "{what}: the document is as it was");
                }
            }
        }
        // The pages beside it can be taken.
        for edit in brought_in(&bytes, &[0]) {
            let (s, id, done) = bring(edit);
            done.unwrap();
            assert_eq!(pdf::text(&s.save_bytes(id).unwrap(), 0), "Shown", "{what}");
        }
    }
    for (what, bytes) in untidy() {
        for edit in brought_in(&Arc::new(bytes), &[1]) {
            let (s, id, done) = bring(edit);
            done.unwrap_or_else(|e| panic!("{what}: {e}"));
            assert_eq!(found_in(&s.save_bytes(id).unwrap(), None), [], "{what}");
        }
    }
}

/// A copy of a page inside its own document names the same content, so nothing gets lost.
#[test]
fn a_duplicated_damaged_page_is_as_damaged() {
    for (what, bytes, damage, _) in damaged() {
        let mut s = Session::new().with_clock(|| 1_800_000_000);
        let id = s.open("a.pdf", None, Arc::new(bytes.clone()), None).unwrap();
        s.apply(id, Edit::DuplicatePages { pages: vec![1], at: None }).unwrap();
        let saved = s.save_bytes(id).unwrap();
        assert!(saved.starts_with(&bytes), "{what}");
        assert_eq!(found_in(&saved, None), [DamagedPage { page: 1, damage }, DamagedPage { page: 2, damage }], "{what}");
    }
}

#[test]
fn pages_that_are_empty_or_untidy_but_whole_are_written() {
    for (what, bytes) in untidy() {
        for (way, _, password, file) in new_files(&Arc::new(bytes)) {
            let file = file.unwrap_or_else(|e| panic!("{what}: {way}: {e}"));
            assert_eq!(found_in(&file, password), [], "{what}: {way}");
        }
    }
}

/// [`file`] cut before its last lines, so that it has no usable cross-reference data and every
/// write of it is a full one.
fn without_xref(contents: &str, member: &str) -> Arc<Vec<u8>> {
    let mut bytes = file(contents, member).to_vec();
    let end = bytes.windows(9).rposition(|w| w == b"startxref").unwrap();
    bytes.truncate(end);
    Arc::new(bytes)
}

/// The document as a new session opens it from the copy the running one kept, after a crash.
fn recovered(s: &Session, id: DocId, password: Option<&str>) -> (Session, DocId) {
    let copy = s.recovery_snapshot(id).expect("there is unsaved work");
    let mut next = Session::new().with_clock(|| 1_800_000_000);
    let id = next.open(copy.name, None, copy.bytes, password).unwrap();
    next.mark_recovered(id, Some("/docs/a.pdf".into()));
    (next, id)
}

/// A crash must not turn "can't be saved" into "saved blank": the copy kept for recovery is a file
/// written in full for some documents, and only the original still has what can't be read.
#[test]
fn a_recovered_copy_still_refuses_to_lose_content_that_cannot_be_read() {
    let password = "openme";
    let protect = || Edit::Protect(Protection { open_password: Some(password.into()), ..Protection::default() });
    let delete = || Edit::DeletePages { pages: vec![0] };
    let cases = [
        ("no cross-reference data", without_xref(SHAPES[0], CUT), title(), None, 2, LEFT_OUT),
        ("a new password", file(SHAPES[0], CUT), protect(), Some(password), 2, LEFT_OUT),
        ("neither that nor the first page", without_xref(SHAPES[1], CUT), delete(), None, 1, LEFT_OUT),
        // This copy is the original with the deletion appended. Only a save has to write it anew.
        ("another page deleted", file(SHAPES[1], CUT), delete(), None, 1, REWRITES),
    ];
    for (what, bytes, edit, password, page, why) in cases {
        let (mut s, id) = open(&bytes);
        s.apply(id, edit).unwrap();
        let (mut s, id) = recovered(&s, id, password);
        let expected = format!("Page {page} {why}");
        assert_eq!(refusal(s.save_bytes(id)), expected, "{what}: save");
        assert_eq!(refusal(s.save_full_bytes(id)), expected, "{what}: save as");
        let found = s.get(id).unwrap().page_check().unwrap().run();
        assert_eq!(found.iter().map(|d| d.page + 1).collect::<Vec<_>>(), [page], "{what}: the user is told of the page");
        // A second crash changes nothing.
        s.apply(id, title()).unwrap();
        let (mut s, id) = recovered(&s, id, password);
        assert_eq!(refusal(s.save_bytes(id)), expected, "{what}: recovered twice");
        // The way out the message names.
        if s.get(id).unwrap().info.pages.len() > 1 {
            s.apply(id, Edit::DeletePages { pages: vec![page - 1] }).unwrap();
            let saved = s.save_bytes(id).unwrap();
            assert!(saved.windows(7).all(|w| w != b"LeftOut"), "{what}: the mark stays out of the user's file");
        }
    }
}

/// Combine takes an open document as its working file, which is written anew after some edits.
#[test]
fn an_open_document_with_unsaved_edits_is_not_combined_without_its_damaged_page() {
    let (mut s, id) = open(&file(SHAPES[0], CUT));
    s.apply(id, Edit::DeletePages { pages: vec![0] }).unwrap();
    let working = s.get(id).unwrap().bytes.clone();
    assert_eq!(refusal(s.combine(&[("a.pdf".into(), working)])), "couldn't use a.pdf: Page 1 has content that can't be read. Leave that page out.");
}

/// A copy that is the original file with the edits appended still has the damaged bytes.
#[test]
fn a_recovered_copy_that_holds_the_original_can_be_saved() {
    let original = file(SHAPES[0], CUT);
    let (mut s, id) = open(&original);
    s.apply(id, title()).unwrap();
    let (s, id) = recovered(&s, id, None);
    assert!(s.save_bytes(id).unwrap().starts_with(&original));
    assert_eq!(refusal(s.save_full_bytes(id)), APPENDS);
}

/// A file whose page tree is gone is repaired as it opens, by writing it again when it has no
/// cross-reference data either. Saving that repair must not lose the damaged page.
#[test]
fn a_file_repaired_on_opening_refuses_to_lose_content_that_cannot_be_read() {
    let gone = |member: &str| {
        let mut bytes = without_xref(SHAPES[0], member).to_vec();
        let at = bytes.windows(8).position(|w| w == b"/Kids [4").unwrap();
        bytes[at..at + 8].copy_from_slice(b"/Gone [4");
        Arc::new(bytes)
    };
    let (mut s, id) = open(&gone(CUT));
    let expected = format!("Page 2 {LEFT_OUT}");
    assert_eq!(refusal(s.save_bytes(id)), expected, "unchanged");
    s.apply(id, title()).unwrap();
    assert_eq!(refusal(s.save_bytes(id)), expected, "edited");
    assert_eq!(refusal(s.save_full_bytes(id)), expected, "save as");
    let (s, id) = open(&gone(SOUND));
    assert_eq!(pdf::text(&s.save_bytes(id).unwrap(), 1), "SECOND", "a sound file is repaired and saved");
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
