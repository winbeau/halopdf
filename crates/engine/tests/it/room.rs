//! Room below a paragraph that gets longer: what is under it goes down with it, the links there too, as one step.

use std::sync::Arc;

use halopdf_engine::{BlockStyle, DocId, Edit, Grown, Session};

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

/// A title of one row keeps its baseline when it is set larger, so its letters reach up over the row above: with room it goes down
/// itself, and what is below it as well. What is above stays.
#[test]
fn a_title_that_reaches_up_goes_down_itself() {
    let row = |font: &str, y: f64, text: &str| format!("BT /{font} 12 Tf 30 {y} Td ({text}) Tj ET\n");
    let content = [row("F2", 270.0, "Stands above it"), row("F1", 252.0, "A short title"), row("F2", 230.0, "Below it")].concat();
    let bytes = halopdf_testkit::Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 400 300] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> >>")
        .stream("", content.as_bytes())
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman >>")
        .build();
    let mut session = Session::new();
    let id = session.open("a.pdf", None, Arc::new(bytes), None).unwrap();
    // The top, or the bottom, of the paragraph that begins with `start`.
    let edge = |session: &Session, start: &str, side: usize| {
        let blocks = session.get(id).unwrap().text_blocks(0);
        blocks.iter().find(|b| b.editor_text.starts_with(start)).unwrap_or_else(|| panic!("no {start:?}")).rect[side]
    };
    let above = edge(&session, "Stands", 1);
    let blocks = session.get(id).unwrap().text_blocks(0);
    let block = blocks.iter().position(|b| b.editor_text.starts_with("A short")).unwrap();
    let style = BlockStyle { size: Some(24.0), ..BlockStyle::default() };
    let edit = Edit::EditTextBlock { page: 0, block, text: blocks[block].editor_text.clone(), style };
    session.apply(id, edit.clone()).unwrap();
    assert!(edge(&session, "A short", 3) > above + 1.0, "it reaches up");
    let room = session.get(id).unwrap().with_room(vec![(edit, Grown::default())]).unwrap();
    session.undo(id).unwrap();
    session.apply(id, room).unwrap();
    assert_eq!(edge(&session, "Stands", 1), above);
    assert!(edge(&session, "A short", 3) < above + 1.0 && edge(&session, "Below", 3) < edge(&session, "A short", 1) + 1.0);
}
