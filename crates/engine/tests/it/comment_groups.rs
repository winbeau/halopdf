//! Comment groups (`/RT /Group`) and the pages they may span.

use std::sync::Arc;

use halopdf_engine::{Edit, NewAnnotation, NoteIcon, Session, Shape, Style};
use halopdf_render::{Annotation, group_primaries, thread_tops};

const SPREAD_GROUP: &[u8] = b"%PDF-1.7
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj
2 0 obj << /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >> endobj
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Annots [5 0 R] >> endobj
4 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Annots [6 0 R] >> endobj
5 0 obj << /Type /Annot /Subtype /Square /Rect [20 20 100 80] /NM (sq-primary) /T (Alice) /Contents (Primary) /C [1 0 0] >> endobj
6 0 obj << /Type /Annot /Subtype /Circle /Rect [180 120 260 180] /NM (circ-other-page) /T (Bob) /Contents (Member on page 2) /C [0 0 1] /IRT 5 0 R /RT /Group >> endobj
trailer << /Root 1 0 R >>
%%EOF";

fn named<'a>(all: &'a [Annotation], name: &str) -> &'a Annotation {
    all.iter().find(|a| a.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no comment {name}"))
}

/// The two comments as the Comments list shows them: each a comment of its own, the Square with
/// no group members and no replies.
fn check_listed(all: &[Annotation], when: &str) {
    let comments: Vec<&Annotation> = all.iter().filter(|a| a.is_comment() && a.name.is_some()).collect();
    assert_eq!(comments.len(), 2, "{when}: the Square and the Circle, each a comment");
    let circle = named(all, "circ-other-page");
    assert!(circle.is_comment() && !circle.is_group_member(), "{when}: the Circle is not part of a group");
    assert_eq!((circle.author.as_deref(), circle.contents.as_deref()), (Some("Bob"), Some("Member on page 2")), "{when}");
    let square = named(all, "sq-primary");
    let primaries = group_primaries(all);
    let at = |a: &Annotation| all.iter().position(|b| (b.page, b.index) == (a.page, a.index)).unwrap();
    assert!(primaries.iter().all(|p| *p != Some(at(square))), "{when}: no group member under the Square");
    let tops = thread_tops(all);
    let mut replies =
        all.iter().filter(|r| r.state.is_none() && !r.is_group_member() && tops.get(&(r.page, r.index)) == Some(&(square.page, square.index)));
    assert!(replies.find(|r| (r.page, r.index) != (square.page, square.index)).is_none(), "{when}: no replies under the Square");
}

/// A group is one page's, as Acrobat reads it: a subordinate whose primary is on another page
/// lists as a comment of its own, with its own author and text, not as part of the group or a
/// reply, and deleting the primary leaves it. ISO 32000-2 §12.5.6.2 doesn't limit a group to a
/// page; Acrobat (desktop and iPad) and PDF-XChange all delete the primary without such a
/// subordinate, and Acrobat desktop lists it on its own.
#[test]
fn a_group_member_on_another_page_is_a_comment_of_its_own() {
    let mut s = Session::new();
    let id = s.open("group.pdf", None, Arc::new(SPREAD_GROUP.to_vec()), None).unwrap();
    check_listed(&s.get(id).unwrap().info.annotations, "opened");

    let shape = Shape::Note { at: [280.0, 180.0], icon: NoteIcon::Note };
    let note = NewAnnotation { page: 0, shape, style: Style::default(), contents: "Other".into(), author: "Ada".into() };
    s.apply(id, Edit::AddAnnotation(note)).unwrap();
    let kept: Vec<Annotation> = s.get(id).unwrap().info.annotations.iter().filter(|a| a.contents.as_deref() != Some("Other")).cloned().collect();
    check_listed(&kept, "edited");

    let square = named(&s.get(id).unwrap().info.annotations, "sq-primary").clone();
    s.apply(id, Edit::DeleteAnnotation { page: square.page, index: square.index }).unwrap();
    let left = &s.get(id).unwrap().info.annotations;
    assert!(left.iter().any(|a| a.name.as_deref() == Some("circ-other-page")), "deleting the primary leaves the Circle on page 2");
    assert!(left.iter().all(|a| a.name.as_deref() != Some("sq-primary")));
}
