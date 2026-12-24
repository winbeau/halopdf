//! Room below a paragraph that gets longer: what is under it goes down with it, the links there too, as one step.

use std::sync::Arc;

use halopdf_engine::{BlockStyle, DocId, Edit, Session};

const FIRST: [&str; 2] = ["The first paragraph is as wide as this row of it is,", "and it ends here."];

/// A page of 400 × 400 points with a paragraph at the top, `below` under it, and a link on the row at 283.
fn opened(below: &str) -> (Session, DocId) {
    let text = |x: f64, y: f64, text: &str| format!("BT /F1 10 Tf {x} {y} Td ({text}) Tj ET\n");
    let content = [text(40.0, 340.0, FIRST[0]), text(40.0, 328.0, FIRST[1]), text(40.0, 283.0, "A link stands here"), below.to_owned()].concat();
    let bytes = halopdf_testkit::Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 400 400] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Annots [6 0 R] /Resources << /Font << /F1 5 0 R >> >> >>")
        .stream("", content.as_bytes())
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        .obj("<< /Type /Annot /Subtype /Link /Rect [40 280 120 292] /Border [0 0 0] /A << /S /URI /URI (https://example.org) >> >>")
        .build();
    let mut session = Session::new();
    let id = session.open("a.pdf", None, Arc::new(bytes), None).unwrap();
    (session, id)
}

/// Where the page's link is, from its bottom to its top.
fn link(session: &Session, id: DocId) -> [f32; 2] {
    let links = &session.get(id).unwrap().info.links;
    assert_eq!(links.len(), 1);
    [links[0].rect[1], links[0].rect[3]]
}

/// The link is where its words are once these went down, for whoever clicks it next, and after a step back.
#[test]
fn a_link_that_went_down_is_known_there() {
    let (mut session, id) = opened("");
    let was = link(&session, id);
    let block = session.get(id).unwrap().text_blocks(0).into_iter().position(|b| b.editor_text.starts_with("The first")).unwrap();
    let text = session.get(id).unwrap().text_blocks(0)[block].editor_text.replace("here.", &"on for some more rows of it, ".repeat(5));
    let style = BlockStyle { room: true, ..BlockStyle::default() };
    session.apply(id, Edit::EditTextBlock { page: 0, block, text, style }).unwrap();
    let now = link(&session, id);
    assert!((now[0] - was[0]).abs() > 10.0, "{was:?} to {now:?}");
    session.undo(id).unwrap();
    assert_eq!(link(&session, id), was);
}
