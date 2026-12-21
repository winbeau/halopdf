//! What the document information reports: custom properties, unreadable objects and the opening view.

use std::sync::Arc;

use halopdf_engine::{Edit, Session};
use halopdf_render::DestView;

use crate::support::pdf;

/// A one-page file whose document information dictionary (object 4) is `info`.
fn with_info(info: &str) -> Arc<Vec<u8>> {
    let bodies = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>",
        info,
    ];
    Arc::new(pdf::build(&bodies, "/Info 4 0 R"))
}

fn custom(s: &Session, id: halopdf_engine::DocId) -> Vec<(String, String)> {
    s.get(id).unwrap().info.custom.clone()
}

/// The custom list the document information shows when a file opens is the one it shows after an
/// unrelated edit: a name value, a blank or NUL-padded string and a number are judged the same way
/// by the open-time reader and by the engine's refresh.
#[test]
fn custom_document_properties_do_not_change_after_an_unrelated_edit() {
    let info = "<< /Producer (Test) /Project (Apollo) /Dept /RnD /Blank (   ) /Padded (Lab\\000\\000) /Revision 7 /Empty () /Mixed ( \\000Lab\\000 ) /Pad ( \\000 ) >>";
    let mut s = Session::new();
    let id = s.open("custom.pdf", None, with_info(info), None).unwrap();
    let opened = custom(&s, id);
    let names: Vec<&str> = opened.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["Project", "Padded", "Mixed"], "{opened:?}");
    assert_eq!(opened[1].1, "Lab", "{opened:?}");
    assert_eq!(opened[2].1, "Lab", "{opened:?}");
    s.apply(id, Edit::SetInfo { key: "Title".into(), value: "Report".into() }).unwrap();
    assert_eq!(custom(&s, id), opened);
    // The list the document's own reader gives for the edited file agrees.
    assert_eq!(s.get(id).unwrap().custom_info(), opened);
}

/// An unparseable `/Info` is listed with its number and why, the rest of the file reads, and
/// nothing is reported as repaired.
#[test]
fn an_object_that_could_not_be_read_is_listed_with_its_number() {
    let mut s = Session::new();
    let id = s.open("broken.pdf", None, with_info("<< /Title (Report) /Author ) >>"), None).unwrap();
    let doc = s.get(id).unwrap();
    let lines = doc.unreadable_objects();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].starts_with("object 4 0 could not be read: syntax error"), "{}", lines[0]);
    assert!(doc.repair_log().is_empty(), "nothing was repaired: {:?}", doc.repair_log());
    assert_eq!(doc.info.pages.len(), 1, "the rest of the file reads");

    let id = s.open("sound.pdf", None, with_info("<< /Title (Report) >>"), None).unwrap();
    let doc = s.get(id).unwrap();
    assert!(doc.unreadable_objects().is_empty(), "{:?}", doc.unreadable_objects());
    assert_eq!(doc.info.title.as_deref(), Some("Report"));
}

fn two_pages(catalog: &str) -> Arc<Vec<u8>> {
    let bodies = [
        format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>"),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 612 792] >>".into(),
        "<< /Type /Page /Parent 2 0 R >>".into(),
        "<< /Type /Page /Parent 2 0 R >>".into(),
    ];
    Arc::new(pdf::build(&bodies, ""))
}

/// The document says where it opens: the `/OpenAction` destination, a named one resolved (ISO
/// 32000-2 §12.3.2.4), as a page and a destination; the initial view reads the named
/// destination's page, and choosing page 1 replaces it (one undo step, kept by the save).
#[test]
fn the_open_destination_is_reported_replaced_and_saved() {
    let open = |s: &Session, id| s.get(id).unwrap().info.open_dest;
    let mut s = Session::new();
    let named = "/OpenAction << /S /GoTo /D /there >> /Dests << /there [4 0 R /XYZ 100 500 2] >>";
    let id = s.open("named.pdf", None, two_pages(named), None).unwrap();
    let (page, view) = open(&s, id).expect("the named destination is resolved");
    assert_eq!(page, 1);
    assert_eq!(view, DestView::Xyz { left: Some(100.0), top: Some(500.0), zoom: Some(2.0) });
    // y 500 is 292 points below the top of the 792-point page.
    let at = s.get(id).unwrap().info.pages[1].user_to_view(100.0, 500.0);
    assert_eq!(at, [100.0, 292.0]);

    let shown = |s: &Session, id| open(s, id).map(|(page, _)| page);
    assert_eq!(s.get(id).unwrap().initial_view().page, 1);
    let mut view = s.get(id).unwrap().initial_view();
    view.page = 0;
    s.apply(id, Edit::SetInitialView(Box::new(view))).unwrap();
    assert_eq!(shown(&s, id), Some(0));
    s.undo(id).unwrap();
    assert_eq!(shown(&s, id), Some(1));
    s.redo(id).unwrap();
    assert_eq!(shown(&s, id), Some(0));
    let saved = s.save_bytes(id).unwrap();
    let again = s.open("named-page1.pdf", None, saved, None).unwrap();
    assert_eq!(shown(&s, again), Some(0));

    // A script is not a place to open at.
    let id = s.open("script.pdf", None, two_pages("/OpenAction << /S /JavaScript /JS (1) >>"), None).unwrap();
    assert_eq!(open(&s, id), None);
}
