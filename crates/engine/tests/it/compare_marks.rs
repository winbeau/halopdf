//! Marking the differences of two versions as comments in the newer one.

use halopdf_engine::{DocId, Session};

/// Two documents from text, one page per form feed.
fn pair(old: &str, new: &str) -> (Session, DocId, DocId) {
    let mut s = Session::new();
    let (old, new) = (s.create_from_text("old", old).unwrap(), s.create_from_text("new", new).unwrap());
    let (old, new) = (s.open("old.pdf", None, old, None).unwrap(), s.open("new.pdf", None, new, None).unwrap());
    (s, old, new)
}

fn comment_pages(s: &Session, id: DocId) -> Vec<usize> {
    let mut pages: Vec<usize> = s.get(id).unwrap().info.annotations.iter().filter(|a| a.subtype != "Popup").map(|a| a.page).collect();
    pages.sort_unstable();
    pages
}

/// Changes on two pages are marked on their own pages, one comment each, in one undo step; asking
/// for every page in one call and for all of them at once give the same marks.
#[test]
fn doc_compare_mark_places_marks_on_their_pages() {
    let (mut s, old, new) = pair("alpha beta\x0Cgamma delta", "alpha one\x0Ctwo delta");
    assert_eq!(s.mark_differences(old, new).unwrap(), 2);
    assert_eq!(comment_pages(&s, new), [0, 1]);
    s.undo(new).unwrap();
    assert!(comment_pages(&s, new).is_empty(), "one undo step takes all the marks back");

    assert_eq!(s.mark_differences_of(old, new, &[0, 1]).unwrap(), 2);
    assert_eq!(comment_pages(&s, new), [0, 1], "every page in one call");
}

/// Text that repeats on an earlier page is not where a change is marked: page 2 changes from
/// "other" to "same", which page 1 also says, and the one comment goes on page 2 only.
#[test]
fn doc_compare_mark_does_not_place_repeated_text_on_an_earlier_page() {
    let (mut s, old, new) = pair("same\x0Cother", "same\x0Csame");
    assert_eq!(s.mark_differences(old, new).unwrap(), 1);
    assert_eq!(comment_pages(&s, new), [1]);
    s.undo(new).unwrap();
    assert_eq!(s.mark_differences_of(old, new, &[0, 1]).unwrap(), 1, "every page in one call, as the Compare dialog asks");
    assert_eq!(comment_pages(&s, new), [1]);
}
