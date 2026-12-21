//! The page beneath an inline text editor: the editor's own text is taken off a copy, and the
//! document it came from is not touched.

use std::sync::Arc;

use halopdf_engine::{AddedText, DocId, Edit, Session};

use crate::support::pdf;

fn open(n: usize) -> (Session, DocId) {
    let mut s = Session::new();
    let id = s.open("text-preview.pdf", None, Arc::new(pdf::pages(n, "")), None).unwrap();
    (s, id)
}

/// What a preview must leave as it was: the bytes, the unsaved mark, the undo step and the added items.
fn state(s: &Session, id: DocId) -> (Arc<Vec<u8>>, bool, Option<String>, usize) {
    let doc = s.get(id).unwrap();
    (doc.bytes.clone(), doc.dirty, doc.can_undo().map(str::to_owned), doc.added().len())
}

fn drawn(s: &Session, id: DocId) -> Vec<u8> {
    pdf::render(&s.get(id).unwrap().display.clone(), 0, 1.0).2
}

#[test]
fn text_editor_background_is_read_only_and_removes_source_glyphs() {
    let (s, id) = open(2);
    let before = drawn(&s, id);
    let state_before = state(&s, id);
    let doc = s.get(id).unwrap();

    let preview = doc.text_edit_preview(0, 0).unwrap().render_background(1.0).unwrap();
    assert_ne!(preview.rgba.to_vec(), before);
    assert!(preview.rgba.iter().all(|b| *b == 255), "no source glyphs remain on the white page");
    assert_eq!(drawn(&s, id), before, "the page itself still shows its text");
    assert_eq!(state(&s, id), state_before);
    assert_eq!(pdf::text(&doc.display.clone(), 0), "Page 1");
    assert_eq!(pdf::text(&doc.display.clone(), 1), "Page 2");
    // A paragraph the page does not have.
    for block in [1, 2, usize::MAX] {
        assert!(doc.text_edit_preview(0, block).is_err(), "paragraph {block}");
    }
}

#[test]
fn added_text_editor_background_hides_only_the_item_without_editing() {
    let (mut s, id) = open(3);
    let before = drawn(&s, id);
    let added = AddedText { rect: [20.0, 262.0, 180.0, 282.0], text: "Retype this label".into(), ..AddedText::default() };
    s.apply(id, Edit::AddText { page: 0, text: added }).unwrap();
    let with_label = drawn(&s, id);
    assert_ne!(with_label, before);
    let state_before = state(&s, id);

    let preview = s.get(id).unwrap().added_text_preview(0, 0).unwrap().render_background(1.0).unwrap();
    assert_eq!(preview.rgba.to_vec(), before, "native text and the page background stay intact");
    assert_eq!(drawn(&s, id), with_label);
    assert_eq!(state(&s, id), state_before);
    // An item the page does not have.
    for index in [1, 2, usize::MAX] {
        assert!(s.get(id).unwrap().added_text_preview(0, index).is_err(), "item {index}");
    }
}
