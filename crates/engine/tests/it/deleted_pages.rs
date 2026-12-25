//! After pages were deleted every save writes the file anew, so that nothing of them stays in it. The copies the application
//! keeps for itself, which each edit writes, are appended to as ever: writing a book anew for every letter typed took
//! seconds. Nothing of the pages may get from there into a file of the user's.

use std::sync::Arc;

use halopdf_engine::{DocId, Edit, FieldConflicts, Session, SplitBy, print};

use crate::support::pdf;

fn open(bytes: &Arc<Vec<u8>>) -> (Session, DocId) {
    let mut s = Session::new().with_clock(|| 1_800_000_000);
    let id = s.open("a.pdf", None, bytes.clone(), None).unwrap();
    (s, id)
}

/// Four pages, the third of which holds what nobody is to see: every stream is written as it is, so it can be looked for.
fn document() -> Arc<Vec<u8>> {
    Arc::new(pdf::pages(4, ""))
}

const SECRET: &str = "Page 3";

fn holds(file: &[u8], text: &str) -> bool {
    file.windows(text.len()).any(|w| w == text.as_bytes())
}

/// `file` shows `pages` and holds nothing of the deleted one, nor our note about it.
fn assert_clean(what: &str, file: &Arc<Vec<u8>>, pages: &[&str]) {
    assert!(!holds(file, SECRET), "{what}: the deleted page is still in the file");
    assert!(!holds(file, "HaloPDFRewrite"), "{what}: our note is in the file");
    let count = halopdf_render::inspect(file.clone(), None).unwrap().pages.len();
    assert_eq!((0..count).map(|p| pdf::text(file, p)).collect::<Vec<_>>(), pages, "{what}");
}

fn turn() -> Edit {
    Edit::RotatePages { pages: vec![0], degrees: 90 }
}

#[test]
fn edits_after_a_deletion_append_to_the_working_file_and_a_save_writes_anew() {
    let original = document();
    let (mut s, id) = open(&original);
    s.apply(id, Edit::DeletePages { pages: vec![2] }).unwrap();
    let left = ["Page 1", "Page 2", "Page 4"];
    for edit in [turn(), Edit::SetInfo { key: "Title".into(), value: "T".into() }, Edit::MovePages { pages: vec![2], to: 2 }] {
        assert!(s.get(id).unwrap().bytes.starts_with(&original), "the working file is appended to");
        assert_clean("save", &s.save_bytes(id).unwrap(), &left);
        s.apply(id, edit).unwrap();
    }
    let all = [0, 1, 2];
    let working = s.get(id).unwrap().bytes.clone();
    let whole = Edit::InsertPagesFrom { name: "a.pdf".into(), bytes: working.clone(), pages: None, at: 0, field_conflicts: FieldConflicts::Rename };
    let (mut into, dest) = open(&Arc::new(pdf::pages(1, "")));
    into.apply(dest, whole).unwrap();
    for (what, file) in [
        ("save", s.save_bytes(id).unwrap()),
        ("save as", s.save_full_bytes(id).unwrap()),
        ("extract", s.extract(id, &all).unwrap()),
        ("split", s.split(id, &SplitBy::PageCount(9)).unwrap()[0].2.clone()),
        ("combine", s.combine(&[("a.pdf".into(), working)]).unwrap()),
        ("print", Arc::new(s.print_pdf(id, &print::Settings { pages: all.to_vec(), ..Default::default() }).unwrap())),
    ] {
        assert_clean(what, &file, &left);
    }
    assert_clean("insert", &into.save_bytes(dest).unwrap(), &["Page 1", "Page 2", "Page 4", "Page 1"]);
    // Saved, the document goes on from the new file: a save appends again.
    let saved = s.save_bytes(id).unwrap();
    s.mark_saved(id, saved.clone(), Some("/docs/a.pdf".into())).unwrap();
    s.apply(id, turn()).unwrap();
    let again = s.save_bytes(id).unwrap();
    assert!(again.starts_with(&saved));
    assert_clean("save again", &again, &left);
}

/// The copy kept for a crash holds the page, in the part that the deletion is appended to. Saving what is recovered, changed or
/// not, through a second crash too, writes the file without it.
#[test]
fn a_recovered_copy_is_never_saved_as_it_is() {
    let (mut s, id) = open(&document());
    s.apply(id, Edit::DeletePages { pages: vec![2] }).unwrap();
    let left = ["Page 1", "Page 2", "Page 4"];
    let first = s.recovery_snapshot(id).unwrap().bytes;
    assert!(holds(&first, SECRET) && holds(&first, "HaloPDFRewrite"));
    let (mut s, id) = open(&first);
    s.mark_recovered(id, Some("/docs/a.pdf".into()));
    assert_clean("recovered", &s.save_bytes(id).unwrap(), &left);
    let unchanged = s.recovery_snapshot(id).unwrap().bytes;
    s.apply(id, turn()).unwrap();
    assert_clean("recovered and changed", &s.save_bytes(id).unwrap(), &left);
    for (what, copy) in [("unchanged", unchanged), ("changed", s.recovery_snapshot(id).unwrap().bytes)] {
        let (mut s, id) = open(&copy);
        s.mark_recovered(id, Some("/docs/a.pdf".into()));
        assert_clean(what, &s.save_bytes(id).unwrap(), &left);
        assert_clean(what, &s.save_full_bytes(id).unwrap(), &left);
        s.revert(id).unwrap();
        assert_clean(what, &s.save_bytes(id).unwrap(), &left);
    }
}

/// What the user takes back is there again, and a file with it is appended to the original like before.
#[test]
fn a_deletion_taken_back_leaves_no_trace() {
    let original = document();
    let (mut s, id) = open(&original);
    s.apply(id, turn()).unwrap();
    let before = s.save_bytes(id).unwrap();
    s.apply(id, Edit::DeletePages { pages: vec![2] }).unwrap();
    s.undo(id).unwrap();
    assert_eq!(s.save_bytes(id).unwrap(), before);
    s.redo(id).unwrap();
    assert_clean("redone", &s.save_bytes(id).unwrap(), &["Page 1", "Page 2", "Page 4"]);
}

/// What redaction takes out may not even stay in the copies the application keeps for itself.
#[test]
fn a_redaction_after_a_deletion_leaves_nothing_in_the_working_file() {
    let (mut s, id) = open(&document());
    s.apply(id, Edit::DeletePages { pages: vec![2] }).unwrap();
    s.apply(id, Edit::Sanitize).unwrap();
    let working = s.get(id).unwrap().bytes.clone();
    assert!(!holds(&working, SECRET) && !holds(&working, "HaloPDFRewrite"));
    s.apply(id, turn()).unwrap();
    assert!(!holds(&s.recovery_snapshot(id).unwrap().bytes, SECRET));
}
