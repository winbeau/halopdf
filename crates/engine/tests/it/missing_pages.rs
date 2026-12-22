//! Pages the file names and holds but nobody can read: the document has fewer pages than the file, and
//! the user hears where, and how many if the file says.

use std::sync::Arc;

use halopdf_engine::{DamageReport, DocId, Edit, FieldConflicts, LostAnnotations, MissingPages, Protection, Session};

use crate::support::pdf;

const FONT: &str = "/Resources << /Font << /F1 3 0 R >> >> /MediaBox [0 0 200 300]";

/// A file whose page tree is `root` and the objects from 4 on `own`. Every page of [`page`] shows the
/// number of its object.
fn file(root: &str, own: &[String]) -> Arc<Vec<u8>> {
    let mut bodies = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!("<< /Type /Pages {root} {FONT} >>"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    let contents = bodies.len() + own.len() + 1;
    let text = |n: usize| format!("BT /F1 24 Tf 20 150 Td (Object {n}) Tj ET");
    bodies.extend(own.iter().enumerate().map(|(i, body)| body.replace("CONTENTS", &format!("{} 0 R", contents + i))));
    bodies.extend((4..contents).map(|n| String::from_utf8(pdf::stream("", text(n))).unwrap()));
    Arc::new(pdf::build(&bodies, ""))
}

fn page() -> String {
    "<< /Type /Page /Parent 2 0 R /Contents CONTENTS >>".into()
}

/// A page, or a branch, whose dictionary has lost its end.
fn cut() -> String {
    "<< /Type /Page /Parent 2 0 R /Contents CONTENTS".into()
}

fn branch(kids: &str, count: &str) -> String {
    format!("<< /Type /Pages /Parent 2 0 R /Kids {kids} {count} >>")
}

fn open(bytes: &Arc<Vec<u8>>, password: Option<&str>) -> (Session, DocId) {
    let mut s = Session::new().with_clock(|| 1_800_000_000);
    let id = s.open("a.pdf", None, bytes.clone(), password).unwrap();
    (s, id)
}

fn report(s: &Session, id: DocId) -> DamageReport {
    s.get(id).unwrap().page_check().unwrap().report()
}

/// The object number each page of the document shows.
fn shown(s: &Session, id: DocId) -> Vec<String> {
    let doc = s.get(id).unwrap();
    (0..doc.info.pages.len()).map(|p| pdf::text(&doc.bytes, p).replace("Object ", "")).collect()
}

fn missing(after: usize, count: impl Into<Option<usize>>) -> MissingPages {
    MissingPages { after, count: count.into() }
}

#[test]
fn missing_pages_are_found_with_their_place_and_number() {
    let cases = [
        ("a sound tree", "/Kids [4 0 R 5 0 R] /Count 2", vec![page(), page()], vec![]),
        ("the second of three", "/Kids [4 0 R 5 0 R 6 0 R] /Count 3", vec![page(), cut(), page()], vec![missing(1, 1)]),
        ("the first", "/Kids [4 0 R 5 0 R] /Count 2", vec![cut(), page()], vec![missing(0, 1)]),
        ("the last two", "/Kids [4 0 R 5 0 R 6 0 R] /Count 3", vec![page(), cut(), cut()], vec![missing(1, 2)]),
        ("a branch of seven", "/Kids [4 0 R 5 0 R 6 0 R] /Count 9", vec![page(), cut(), page()], vec![missing(1, 7)]),
        ("two single pages", "/Kids [4 0 R 5 0 R 6 0 R 7 0 R] /Count 4", vec![cut(), page(), cut(), page()], vec![missing(0, 1), missing(1, 1)]),
        (
            "two places, one of them more than a page",
            "/Kids [4 0 R 5 0 R 6 0 R 7 0 R] /Count 9",
            vec![cut(), page(), cut(), page()],
            vec![missing(0, None), missing(1, None)],
        ),
        ("no count", "/Kids [4 0 R 5 0 R]", vec![page(), cut()], vec![missing(1, None)]),
        ("a count that is wrong", "/Kids [4 0 R 5 0 R] /Count 1", vec![page(), cut()], vec![missing(1, None)]),
        (
            "inside a branch",
            "/Kids [4 0 R 5 0 R] /Count 4",
            vec![page(), branch("[6 0 R 7 0 R 8 0 R]", "/Count 3"), page(), cut(), page()],
            vec![missing(2, 1)],
        ),
        (
            "at the end of one branch and the start of the next",
            "/Kids [4 0 R 5 0 R] /Count 4",
            vec![branch("[6 0 R 7 0 R]", "/Count 2"), branch("[8 0 R 9 0 R]", "/Count 2"), page(), cut(), cut(), page()],
            vec![missing(1, 2)],
        ),
        ("the list of a branch", "/Kids [4 0 R 5 0 R] /Count 4", vec![page(), branch("6 0 R", "/Count 3"), "[7 0 R".into()], vec![missing(1, 3)]),
        ("an object the file doesn't have", "/Kids [4 0 R 99 0 R] /Count 2", vec![page()], vec![missing(1, 1)]),
        ("one left from a page taken out", "/Kids [4 0 R 99 0 R] /Count 1", vec![page()], vec![]),
        ("one that is null", "/Kids [4 0 R 5 0 R] /Count 2", vec![page(), "null".into()], vec![]),
    ];
    for (what, root, own, expected) in cases {
        let (s, id) = open(&file(root, &own), None);
        assert_eq!(report(&s, id), DamageReport { missing: expected, ..Default::default() }, "{what}");
    }
}

/// Moving, adding and deleting pages writes the page tree again. What can't be read keeps its place
/// in it, after the page it came after, and stays in what is saved.
#[test]
fn missing_pages_keep_their_place_when_pages_are_edited() {
    let bytes = file("/Kids [4 0 R 5 0 R 6 0 R 7 0 R 8 0 R] /Count 7", &[page(), page(), cut(), page(), page()]);
    let other = Arc::new(pdf::pages(1, ""));
    let insert = Edit::InsertPagesFrom { name: "b.pdf".into(), bytes: other.clone(), pages: None, at: 1, field_conflicts: FieldConflicts::Rename };
    let cases = [
        ("turned", Edit::RotatePages { pages: vec![0], degrees: 90 }, 2),
        ("one before deleted", Edit::DeletePages { pages: vec![0] }, 1),
        ("the one before it deleted", Edit::DeletePages { pages: vec![1] }, 1),
        ("all before it deleted", Edit::DeletePages { pages: vec![0, 1] }, 0),
        ("one after deleted", Edit::DeletePages { pages: vec![3] }, 2),
        ("a copy put in front", Edit::DuplicatePages { pages: vec![2], at: Some(0) }, 3),
        ("another file's page put before it", insert, 3),
        ("a page replaced", Edit::ReplacePages { pages: vec![1], name: "b.pdf".into(), bytes: other, src_pages: vec![0] }, 2),
        ("reversed", Edit::ReversePages { pages: vec![0, 1, 2, 3] }, 3),
    ];
    for (what, edit, after) in cases {
        let (mut s, id) = open(&bytes, None);
        assert_eq!(report(&s, id).missing, [missing(2, 3)]);
        s.apply(id, edit).unwrap();
        assert_eq!(report(&s, id).missing, [missing(after, 3)], "{what}");
        let pages = shown(&s, id);
        // The working file, which other tabs and a recovery start from, says it too.
        let (again, copy) = open(&s.get(id).unwrap().bytes, None);
        assert_eq!((report(&again, copy).missing, shown(&again, copy)), (vec![missing(after, 3)], pages), "{what}: the working file");
        s.undo(id).unwrap();
        assert_eq!(report(&s, id).missing, [missing(2, 3)], "{what}: undone");
    }
}

/// A copy written anew has nothing of the pages, but still says that they are missing, through a
/// crash, edits after it, and a second crash.
#[test]
fn a_recovered_copy_still_says_that_pages_are_missing() {
    let bytes = file("/Kids [4 0 R 5 0 R 6 0 R] /Count 4", &[page(), cut(), page()]);
    let password = "openme";
    let (mut s, id) = open(&bytes, None);
    s.apply(id, Edit::Protect(Protection { open_password: Some(password.into()), ..Protection::default() })).unwrap();
    let copy = s.recovery_snapshot(id).unwrap().bytes;
    let (mut s, id) = open(&copy, Some(password));
    assert_eq!((report(&s, id).missing, shown(&s, id).len()), (vec![missing(1, 2)], 2));
    s.apply(id, Edit::MovePages { pages: vec![1], to: 0 }).unwrap();
    assert_eq!(report(&s, id).missing, [missing(2, 2)], "it stays behind the page it came after");
    let copy = s.recovery_snapshot(id).unwrap().bytes;
    let (s, id) = open(&copy, Some(password));
    assert_eq!((report(&s, id).missing, shown(&s, id).len()), (vec![missing(2, 2)], 2));
}

#[test]
fn annotations_that_cannot_be_read_are_counted() {
    let with = |annots: &str| format!("<< /Type /Page /Parent 2 0 R /Contents CONTENTS /Annots {annots} >>");
    let note = "<< /Type /Annot /Subtype /Text /Rect [10 10 30 30] /Contents (Note) >>".to_string();
    let bad = || "<< /Type /Annot /Subtype /Text /Rect [10 10 30 30] /Contents (Note)".to_string();
    // The first page has two bad ones beside a good one and one that isn't there, the second a bad list.
    let own = [with("[6 0 R 7 0 R 8 0 R 99 0 R]"), with("9 0 R"), note, bad(), bad(), "[6 0 R".into(), page()];
    let (mut s, id) = open(&file("/Kids [4 0 R 5 0 R 10 0 R] /Count 3", &own), None);
    let expected = [LostAnnotations { page: 0, count: Some(2) }, LostAnnotations { page: 1, count: None }];
    assert_eq!(report(&s, id), DamageReport { annotations: expected.to_vec(), ..Default::default() });
    assert!(!report(&s, id).is_empty());
    s.apply(id, Edit::DeletePages { pages: vec![0, 1] }).unwrap();
    assert!(report(&s, id).is_empty());
}
