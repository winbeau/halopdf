//! #6020: an outline suggested for an untagged document from how its text looks, the tags used
//! once there are some, and a proposal that goes back in as bookmarks.

use std::sync::Arc;

use halopdf_engine::suggest_outline::OutlineSource;
use halopdf_engine::{Edit, Session};
use halopdf_render::{DestView, OutlineItem};

use crate::support::pdf;

const BODY: &str = "Body text runs on for a good many characters across the page.";

/// Two untagged pages drawing `page1` and `page2` with `/FB` (Helvetica-Bold) and `/FR` (Helvetica).
fn two_pages(page1: &str, page2: &str) -> Vec<u8> {
    let bodies = [
        "<< /Type /Catalog /Pages 2 0 R >>".as_bytes().to_vec(),
        b"<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 612 792] /Resources << /Font << /FB 7 0 R /FR 8 0 R >> >> >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Contents 6 0 R >>".to_vec(),
        pdf::stream("", page1),
        pdf::stream("", page2),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec(),
    ];
    pdf::build(&bodies, "")
}

/// A chapter heading (Helvetica-Bold 20) set on two lines, body text (Helvetica 11), a bold
/// caption, a section heading (Helvetica-Bold 14), and a second chapter on page 2.
fn report() -> Vec<u8> {
    let body = |y: u32| format!("BT /FR 11 Tf 72 {y} Td ({BODY}) Tj ET ");
    let page1 = format!(
        "BT /FB 20 Tf 72 740 Td (Getting started) Tj 0 -22 Td (with the toolkit) Tj ET {}{}\
         BT /FB 14 Tf 72 640 Td (Figure 1 The toolkit) Tj ET {}\
         BT /FB 14 Tf 72 590 Td (Installing) Tj ET {}{}",
        body(690),
        body(676),
        body(620),
        body(566),
        body(552)
    );
    let page2 = format!("BT /FB 20 Tf 72 740 Td (Reference) Tj ET {}{}", body(700), body(686));
    two_pages(&page1, &page2)
}

/// (title, page, children's titles) for each top-level bookmark.
fn outline(items: &[OutlineItem]) -> Vec<(String, usize, Vec<String>)> {
    items.iter().map(|n| (n.title.clone(), n.page.map_or(0, |p| p + 1), n.children.iter().map(|c| c.title.clone()).collect())).collect()
}

/// An untagged document gets an outline from its text: the caption is left out and the wrapped
/// heading is one bookmark. It changes nothing by itself; the reviewed list goes in as one
/// undoable step.
#[test]
fn suggest_from_layout_then_import_and_undo() {
    let mut s = Session::new();
    let id = s.open("report.pdf", None, Arc::new(report()), None).unwrap();
    let suggestion = s.get(id).unwrap().suggest_outline().expect("the document can be read");
    assert_eq!(suggestion.source, OutlineSource::Layout);
    assert!(!suggestion.truncated);
    assert_eq!((suggestion.entries.len(), suggestion.pages, suggestion.pages_read), (3, 2, 2));
    let tree = suggestion.tree();
    let titles: Vec<(String, usize, Vec<String>)> =
        tree.iter().map(|n| (n.title.clone(), n.page.map_or(0, |p| p + 1), n.children.iter().map(|c| c.title.clone()).collect())).collect();
    let expected =
        vec![("Getting started with the toolkit".to_string(), 1, vec!["Installing".to_string()]), ("Reference".to_string(), 2, Vec::new())];
    assert_eq!(titles, expected, "the caption is left out and the wrapped heading is one bookmark");
    // It goes to the top of the heading, at the reader's zoom.
    let (kind, values) = tree[0].view.clone().expect("a position");
    assert_eq!(kind, b"XYZ");
    assert_eq!(values[2], None, "the zoom is the reader's");
    assert!(values[1].is_some_and(|top| top > 740.0), "goes to the top of the heading: {values:?}");
    // It changed nothing.
    assert!(s.get(id).unwrap().info.outline.is_empty());
    s.apply(id, Edit::ImportBookmarks { parent: vec![], index: usize::MAX, bookmarks: tree, replace: true }).unwrap();
    assert_eq!(outline(&s.get(id).unwrap().info.outline), expected);
    assert!(matches!(s.get(id).unwrap().info.outline[0].view, DestView::Xyz { zoom: None, .. }));
    s.undo(id).unwrap();
    assert!(s.get(id).unwrap().info.outline.is_empty());
}

/// Once the document has tags, the suggestion is the tagged headings.
#[test]
fn suggest_uses_the_tags_once_there_are_some() {
    let mut s = Session::new();
    let id = s.open("report.pdf", None, Arc::new(report()), None).unwrap();
    s.apply(id, Edit::AutoTagText).unwrap();
    let suggestion = s.get(id).unwrap().suggest_outline().expect("the document can be read");
    assert_eq!(suggestion.source, OutlineSource::Structure);
    let tree = suggestion.tree();
    assert!(tree.first().is_some_and(|n| n.title.starts_with("Getting started")), "{:?}", tree.iter().map(|n| &n.title).collect::<Vec<_>>());
}

/// Text in one style has no headings to suggest: the suggestion is empty (the caller says so and
/// points to the text styles).
#[test]
fn text_in_one_style_gets_no_suggestion() {
    let page = format!("BT /FR 11 Tf 72 700 Td ({BODY}) Tj 0 -14 Td ({BODY}) Tj ET");
    let mut s = Session::new();
    let id = s.open("plain.pdf", None, Arc::new(two_pages(&page, &page)), None).unwrap();
    let suggestion = s.get(id).unwrap().suggest_outline().expect("the document can be read");
    assert_eq!((suggestion.source, suggestion.entries.len(), suggestion.tree().len()), (OutlineSource::Layout, 0, 0));
}
