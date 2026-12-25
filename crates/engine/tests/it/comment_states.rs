//! Statuses and checkmarks belong to the annotation their `/IRT` names.

use std::collections::HashMap;
use std::sync::Arc;

use halopdf_engine::Session;
use halopdf_render::{Annotation, ReviewStates, thread_tops};

/// A comment, a reply, a checkmark and a status on the reply, and a status whose annotation
/// (object 9) doesn't exist.
const CHECKED: &[u8] = b"%PDF-1.7
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj
2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Annots [4 0 R 5 0 R 6 0 R 7 0 R 8 0 R] >> endobj
4 0 obj << /Type /Annot /Subtype /Text /Rect [100 100 120 120] /T (Alpha) /Contents (COMMENT) >> endobj
5 0 obj << /Type /Annot /Subtype /Text /Rect [100 60 120 80] /IRT 4 0 R /T (Beta) /Contents (REPLY) >> endobj
6 0 obj << /Type /Annot /Subtype /Text /Rect [100 60 120 80] /IRT 5 0 R /T (Beta) /StateModel /Marked /State /Marked >> endobj
7 0 obj << /Type /Annot /Subtype /Text /Rect [100 60 120 80] /IRT 5 0 R /T (Beta) /StateModel /Review /State /Accepted >> endobj
8 0 obj << /Type /Annot /Subtype /Text /Rect [200 20 220 40] /F 30 /IRT 9 0 R /T (Gamma) /StateModel /Review /State /Rejected >> endobj
trailer << /Root 1 0 R >>
%%EOF";

/// A status or checkmark belongs to the annotation its `/IRT` names: one set on a reply is not its
/// comment's, as the Comments panel shows it, and is reported on the reply. One whose annotation
/// can't be found is not a comment of its own.
#[test]
fn a_checkmark_on_a_reply_is_not_its_comments() {
    let mut s = Session::new();
    let id = s.open("checked.pdf", None, Arc::new(CHECKED.to_vec()), None).unwrap();
    let all: Vec<Annotation> = s.get(id).unwrap().info.annotations.to_vec();
    let comments: Vec<&Annotation> = all.iter().filter(|c| c.is_comment()).collect();
    assert_eq!(comments.len(), 1, "{comments:?}");
    let comment = comments[0];
    assert_eq!(comment.contents.as_deref(), Some("COMMENT"));

    // Every reply under the comment its thread starts from; status and checkmark replies are read
    // through the review states instead.
    let tops = thread_tops(&all);
    let mut threads: HashMap<(usize, usize), Vec<&Annotation>> = HashMap::new();
    for r in all.iter().filter(|r| r.state.is_none() && !r.is_group_member()) {
        let Some(&top) = tops.get(&(r.page, r.index)) else { continue };
        threads.entry(top).or_default().push(r);
    }
    let replies = threads.get(&(comment.page, comment.index)).map(Vec::as_slice).unwrap_or(&[]);
    assert_eq!(replies.len(), 1, "the reply, not its states: {replies:?}");
    assert_eq!(replies[0].contents.as_deref(), Some("REPLY"));

    let review = ReviewStates::new(&all);
    assert_eq!((review.marked(comment).is_empty(), review.latest_status(comment)), (true, None), "the comment has neither");
    assert_eq!((review.marked(replies[0]), review.latest_status(replies[0])), (vec!["Beta"], Some("Accepted")), "the reply has both");
}
