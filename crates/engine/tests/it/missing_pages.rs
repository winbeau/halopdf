//! Pages the file names and holds but nobody can read: the document has fewer pages than the file, and
//! the user hears where, and how many if the file says.

use std::sync::Arc;

use halopdf_engine::{
    DamageReport, DocId, Edit, EditError, FieldConflicts, LostAnnotations, MissingPages, PagesMissing, Protection, Session, SignOptions, SplitBy,
    print, sign,
};

use halopdf_filters::{Filter, Params, decode_tolerant};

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

type Written = Result<Arc<Vec<u8>>, EditError>;
type Write = Box<dyn Fn(&Session, DocId) -> Written>;
/// A way to a file: its name, the document it starts from, what writes it, and the refusal.
type Way = (&'static str, Session, DocId, Write, EditError);

/// Three pages, the second of them and one more missing: "Object 4" and "Object 6" are shown.
fn damaged() -> Arc<Vec<u8>> {
    file("/Kids [4 0 R 5 0 R 6 0 R] /Count 4", &[page(), cut(), page()])
}

fn refusal(places: &[MissingPages], ordinary_save_keeps: bool) -> EditError {
    EditError::MissingPages(PagesMissing {
        source: None,
        places: places.iter().copied().map(Into::into).collect(),
        rest: Vec::new(),
        ordinary_save_keeps,
    })
}

/// Every way to a file that has all the pages of an open document, with what is missing from it.
fn whole_files() -> Vec<Way> {
    let opened = |edit: Option<Edit>| {
        let (mut s, id) = open(&damaged(), None);
        if let Some(edit) = edit {
            s.apply(id, edit).unwrap();
        }
        (s, id)
    };
    let (here, moved) = (refusal(&[missing(1, 2)], true), refusal(&[missing(0, 2)], false));
    let protect = Edit::Protect(Protection { permissions_password: Some("owner".into()), ..Protection::default() });
    let mut ways: Vec<Way> = Vec::new();
    let mut add = |what, (s, id): (Session, DocId), write: Write, why| ways.push((what, s, id, write, why));
    add("save as", opened(None), Box::new(|s, id| s.save_full_bytes(id)), here);
    add("a new password", opened(Some(protect)), Box::new(|s, id| s.save_bytes(id)), refusal(&[missing(1, 2)], false));
    add("a page deleted", opened(Some(Edit::DeletePages { pages: vec![0] })), Box::new(|s, id| s.save_bytes(id)), refusal(&[missing(0, 2)], false));
    add("signed after that", opened(Some(Edit::DeletePages { pages: vec![0] })), Box::new(signed), moved);
    let here = || refusal(&[missing(1, 2)], true);
    add("optimize", opened(None), Box::new(|s, id| s.reduced_bytes(id).map(|r| r.0)), here());
    add("extract all", opened(None), Box::new(|s, id| s.extract(id, &[1, 0])), here());
    add("split", opened(None), Box::new(|s, id| s.split(id, &SplitBy::PageCount(5)).map(|parts| parts[0].2.clone())), here());
    add("split by size", opened(None), Box::new(|s, id| s.split_by_size(id, 1 << 20).map(|parts| parts[0].2.clone())), here());
    ways
}

fn signed(s: &Session, id: DocId) -> Written {
    let p12 = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../sign/tests/data/ec-p256.p12")).unwrap();
    s.sign(id, &sign::pkcs12::open(&p12, "test").unwrap(), SignOptions { rect: None, ..SignOptions::default() })
}

/// `file` has the pages `pages`, says so itself, and holds no trace of others.
fn assert_complete(what: &str, file: &Arc<Vec<u8>>, pages: &[&str]) {
    let (s, id) = open(file, None);
    let mut found = shown(&s, id);
    found.sort();
    assert_eq!(found, pages, "{what}");
    assert!(report(&s, id).is_empty(), "{what}");
    let doc = halopdf_cos::Document::open(file.clone()).unwrap();
    let tree = doc.get(doc.root().unwrap()).as_dict().and_then(|c| c.get(b"Pages").map(|p| doc.resolve(p))).unwrap();
    assert_eq!(tree.as_dict().and_then(|t| t.get(b"Count").and_then(|c| c.as_int())), Some(pages.len() as i64), "{what}");
    assert!(file.windows(19).all(|w| w != b"HaloPDFMissingPages"), "{what}: the mark stays out of the user's file");
}

/// A file that would silently have fewer pages than the one it is written from is not written
/// before the user has said yes. The refusal is one of its own, for the interface to ask.
#[test]
fn a_file_without_the_missing_pages_is_written_only_after_a_yes() {
    for (what, mut s, id, write, why) in whole_files() {
        assert_eq!(write(&s, id), Err(why), "{what}");
        s.accept_missing_pages(id);
        let file = write(&s, id).unwrap_or_else(|e| panic!("{what}: {e}"));
        let left = if s.get(id).unwrap().info.pages.len() == 1 { &["6"][..] } else { &["4", "6"] };
        assert_complete(what, &file, left);
    }
    let told = |places: Vec<MissingPages>, keeps| {
        PagesMissing { source: None, places: places.into_iter().map(Into::into).collect(), rest: Vec::new(), ordinary_save_keeps: keeps }.to_string()
    };
    assert_eq!(
        told(vec![missing(0, 1), missing(3, 2), missing(9, None)], true),
        "Some pages can't be read and aren't shown: 1 page before page 1, 2 pages after page 3, pages after page 9. A newly written file would not have them. An ordinary save over the original file still works and keeps them."
    );
    assert!(
        told((0..7).map(|n| missing(n, 1)).collect(), false)
            .ends_with(" after page 4 and in 2 more places. A newly written file would not have them.")
    );
}

/// What doesn't claim to be the whole document needs no yes, nor does a save that keeps the pages.
#[test]
fn taking_some_pages_and_an_ordinary_save_need_no_yes() {
    let bytes = damaged();
    let (mut s, id) = open(&bytes, None);
    s.apply(id, Edit::RotatePages { pages: vec![0], degrees: 90 }).unwrap();
    let saved = s.save_bytes(id).unwrap();
    assert!(saved.starts_with(&bytes), "it is appended to the original");
    let (again, copy) = open(&saved, None);
    assert_eq!(report(&again, copy).missing, [missing(1, 2)]);
    assert_complete("extract one", &s.extract(id, &[1]).unwrap(), &["6"]);
    assert_complete("combine one", &s.combine_ranges(&[("a.pdf".into(), bytes.clone(), Some("2".into()))]).unwrap(), &["6"]);
}

/// A recovered copy was written without the pages: saving it over the original would lose them.
#[test]
fn a_recovered_copy_replaces_the_original_only_after_a_yes() {
    let (mut s, id) = open(&damaged(), None);
    s.apply(id, Edit::DeletePages { pages: vec![0] }).unwrap();
    let copy = s.recovery_snapshot(id).unwrap().bytes;
    for edited in [false, true] {
        let (mut s, id) = open(&copy, None);
        s.mark_recovered(id, Some("/docs/a.pdf".into()));
        if edited {
            s.apply(id, Edit::RotatePages { pages: vec![0], degrees: 90 }).unwrap();
        }
        let why = || Err(refusal(&[missing(0, 2)], false));
        assert_eq!((s.save_bytes(id), s.save_full_bytes(id)), (why(), why()), "edited: {edited}");
        s.accept_missing_pages(id);
        assert_eq!(shown(&s, id), ["6"]);
        let (saved, anew) = (s.save_bytes(id).unwrap(), s.save_full_bytes(id).unwrap());
        let (again, copy) = open(&saved, None);
        assert_eq!((report(&again, copy), shown(&again, copy)), (DamageReport::default(), vec!["6".to_string()]), "edited: {edited}: save");
        assert_complete("save as", &anew, &["6"]);
    }
}

/// The names of our marks, wherever `file` holds them: in its text, or packed in a stream, of its
/// newest revision or an older one.
fn marks_in(file: &[u8]) -> Vec<&'static str> {
    let holds = |data: &[u8], name: &str| data.windows(name.len()).any(|w| w == name.as_bytes());
    let starts = file.windows(7).enumerate().filter(|(at, w)| *w == b"stream\n" && !file[..*at].ends_with(b"end")).map(|(at, _)| at + 7);
    let unpacked: Vec<(Vec<u8>, bool)> =
        starts.filter_map(|at| decode_tolerant(&[(Filter::Flate, Params::default())], &file[at..], 1 << 24).ok()).collect();
    let mut names = vec!["HaloPDFMissingPages", "HaloPDFContentLeftOut"];
    names.retain(|name| holds(file, name) || unpacked.iter().any(|(data, _)| holds(data, name)));
    names
}

/// `file` counts the pages it has, and every entry of its page tree can be read.
fn assert_clean(what: &str, file: &Arc<Vec<u8>>) {
    assert_eq!(marks_in(file), [""; 0], "{what}");
    let pages = halopdf_render::inspect(file.clone(), None).unwrap().pages.len();
    let doc = halopdf_cos::Document::open(file.clone()).unwrap();
    let tree = doc.get(doc.root().unwrap()).as_dict().and_then(|c| c.get(b"Pages").map(|p| doc.resolve(p))).unwrap();
    let tree = tree.as_dict().unwrap();
    let kids = doc.resolve(tree.get(b"Kids").unwrap());
    let readable = kids.as_array().unwrap().iter().filter(|kid| doc.resolve(kid).as_dict().is_some()).count();
    assert_eq!((tree.get(b"Count").and_then(|c| c.as_int()), kids.as_array().unwrap().len(), readable), (Some(pages as i64), pages, pages), "{what}");
}

/// A copy written for a recovery holds our marks. None of them, nor what they stand for, gets into
/// a file of the user's, on any way out of the copy and whatever the user did about the damage.
#[test]
fn marks_of_a_recovered_copy_stay_out_of_every_file() {
    // Objects 4 and 7 are sound pages, 5 has content that can't be read, 6 can't be read itself. With
    // no cross-reference data the file is written anew from the start.
    let own = [page(), page().replace("CONTENTS", "8 0 R"), cut(), page(), "not an object".to_string()];
    let mut bytes = file("/Kids [4 0 R 5 0 R 6 0 R 7 0 R] /Count 4", &own).to_vec();
    bytes.truncate(bytes.windows(5).rposition(|w| w == b"xref\n").unwrap());
    let (mut s, id) = open(&Arc::new(bytes), None);
    s.apply(id, Edit::RotatePages { pages: vec![0], degrees: 90 }).unwrap();
    let copy = s.recovery_snapshot(id).unwrap().bytes;
    assert_eq!(marks_in(&copy), ["HaloPDFMissingPages", "HaloPDFContentLeftOut"], "the copy itself has both");

    let other = Arc::new(pdf::pages(1, ""));
    let replace = Edit::ReplacePages { pages: vec![1], name: "b.pdf".into(), bytes: other.clone(), src_pages: vec![0] };
    for (done, edit) in [("the page deleted", Edit::DeletePages { pages: vec![1] }), ("the page replaced", replace)] {
        let resolved = |then: Option<Edit>| {
            let (mut s, id) = open(&copy, None);
            s.mark_recovered(id, Some("/docs/a.pdf".into()));
            assert_eq!(report(&s, id).missing, [missing(2, 1)]);
            s.apply(id, edit.clone()).unwrap();
            assert!(matches!(s.save_bytes(id), Err(EditError::MissingPages(_))), "{done}: asked first");
            s.accept_missing_pages(id);
            if let Some(then) = then {
                s.apply(id, then).unwrap();
            }
            (s, id)
        };
        let (mut s, id) = resolved(None);
        let all: Vec<usize> = (0..s.get(id).unwrap().info.pages.len()).collect();
        let saved = s.save_bytes(id).unwrap();
        let mut files = vec![
            ("save", saved.clone()),
            ("save as", s.save_full_bytes(id).unwrap()),
            ("optimize", s.reduced_bytes(id).unwrap().0),
            ("extract", s.extract(id, &all).unwrap()),
            ("split", s.split(id, &SplitBy::PageCount(1)).unwrap()[1].2.clone()),
            ("sign", signed(&s, id).unwrap()),
            ("print", Arc::new(s.print_pdf(id, &print::Settings { pages: all.clone(), ..Default::default() }).unwrap())),
        ];
        let working = s.get(id).unwrap().bytes.clone();
        s.accept_missing_pages_in(&working);
        files.push(("combine", s.combine(&[("a.pdf".into(), working.clone()), ("b.pdf".into(), other.clone())]).unwrap()));
        let (mut into, dest) = open(&other, None);
        into.accept_missing_pages_in(&working);
        into.apply(dest, Edit::InsertPagesFrom { name: "a.pdf".into(), bytes: working, pages: None, at: 0, field_conflicts: FieldConflicts::Rename })
            .unwrap();
        files.push(("insert", into.save_bytes(dest).unwrap()));
        // Saved, edited and saved again; and an edit taken back after the save.
        s.mark_saved(id, saved, Some("/docs/a.pdf".into())).unwrap();
        s.apply(id, Edit::RotatePages { pages: vec![0], degrees: 90 }).unwrap();
        files.push(("save again", s.save_bytes(id).unwrap()));
        s.undo(id).unwrap();
        s.undo(id).unwrap();
        s.apply(id, edit.clone()).unwrap();
        files.push(("save after an undo", s.save_bytes(id).unwrap()));
        let protect = Edit::Protect(Protection { permissions_password: Some("owner".into()), ..Protection::default() });
        let (s, id) = resolved(Some(protect));
        files.push(("a password", s.save_bytes(id).unwrap()));
        for (way, file) in &files {
            assert_clean(&format!("{done}: {way}"), file);
        }
        if let Some(dir) = std::env::var_os("KEEP_FILES") {
            for (way, file) in files {
                std::fs::write(std::path::Path::new(&dir).join(format!("{done}, {way}.pdf")), file.as_slice()).unwrap();
            }
        }
    }
    // Printed without having done anything about it: a print is not refused.
    let (s, id) = open(&copy, None);
    let settings = print::Settings { pages: vec![0, 1, 2], ..Default::default() };
    assert_eq!(marks_in(&s.print_pdf(id, &settings).unwrap()), [""; 0]);
}

/// Files to combine are asked about one by one, and named.
#[test]
fn combining_whole_files_asks_about_each_with_missing_pages() {
    let (bytes, sound) = (damaged(), Arc::new(pdf::pages(1, "")));
    let mut s = Session::new();
    let combine = |s: &Session| -> Vec<(&str, Written)> {
        let sources = [("a.pdf".to_string(), sound.clone(), None), ("b.pdf".to_string(), bytes.clone(), None)];
        let runs = [("b.pdf".to_string(), bytes.clone(), Some("2".to_string())), ("b.pdf".to_string(), bytes.clone(), Some("1".to_string()))];
        vec![
            ("combine", s.combine(&[("a.pdf".into(), sound.clone()), ("b.pdf".into(), bytes.clone())])),
            ("ranges", s.combine_ranges(&sources)),
            ("each", s.combine_each(sources.iter().cloned().map(Ok::<_, EditError>)).map(Option::unwrap)),
            ("all pages in two runs", s.combine_grouped(&runs, &[1, 1], &[])),
        ]
    };
    for (what, written) in combine(&s) {
        let why = PagesMissing { source: Some("b.pdf".into()), places: vec![missing(1, 2).into()], rest: Vec::new(), ordinary_save_keeps: true };
        assert!(why.to_string().starts_with("couldn't use b.pdf: Some pages can't be read"));
        assert_eq!(written, Err(EditError::MissingPages(why)), "{what}");
    }
    s.accept_missing_pages_in(&Arc::new(bytes.to_vec()));
    assert!(combine(&s).iter().all(|(_, written)| written.is_err()), "a yes for another file, even an equal one");
    s.accept_missing_pages_in(&bytes);
    for (what, written) in combine(&s) {
        let pages: &[&str] = if what.starts_with("all") { &["4", "6"] } else { &["4", "6", "Page 1"] };
        assert_complete(what, &written.unwrap(), pages);
    }
}

/// Inserting a file whole goes by the same question as combining it. A choice of its pages doesn't.
#[test]
fn inserting_a_whole_file_asks_about_its_missing_pages() {
    let bytes = damaged();
    let insert = |pages: Option<Vec<usize>>| Edit::InsertPagesFrom {
        name: "b.pdf".into(),
        bytes: bytes.clone(),
        pages,
        at: 1,
        field_conflicts: FieldConflicts::Rename,
    };
    let batch = |edit: Edit| Edit::Batch { label: "Two".into(), edits: vec![Edit::RotatePages { pages: vec![0], degrees: 90 }, edit] };
    let why = || {
        Err(EditError::MissingPages(PagesMissing {
            source: Some("b.pdf".into()),
            places: vec![missing(1, 2).into()],
            rest: Vec::new(),
            ordinary_save_keeps: true,
        }))
    };
    for whole in [insert(None), insert(Some(vec![0, 1])), batch(insert(None))] {
        let (mut s, id) = open(&Arc::new(pdf::pages(1, "")), None);
        assert_eq!(s.apply(id, whole.clone()), why(), "{whole:?}");
        assert_eq!((shown(&s, id), s.get(id).unwrap().dirty), (vec!["Page 1".to_string()], false), "the document is as it was");
        s.apply(id, insert(Some(vec![1]))).unwrap();
        assert_eq!(shown(&s, id), ["Page 1", "6"], "one page of it needs no yes");
        s.undo(id).unwrap();
        s.accept_missing_pages_in(&bytes);
        s.apply(id, whole).unwrap();
        assert_eq!(shown(&s, id), ["Page 1", "4", "6"]);
        assert_clean("inserted", &s.save_full_bytes(id).unwrap());
    }
}

/// A yes is for the version it was given for.
#[test]
fn a_file_read_again_from_disk_is_asked_about_again() {
    let (mut s, id) = open(&damaged(), None);
    s.accept_missing_pages(id);
    assert!(s.save_full_bytes(id).is_ok());
    s.reload(id, damaged()).unwrap();
    assert_eq!(s.save_full_bytes(id), Err(refusal(&[missing(1, 2)], true)));
}
