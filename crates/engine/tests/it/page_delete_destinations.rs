//! Deleting a page from a file with very many (or very deeply nested) named destinations:
//! the destinations of the deleted page go, the others stay in order, and undo, redo, a full
//! save, an incremental save and a reopen all agree.

use std::sync::Arc;

use halopdf_cos::{Dict, Document, Object, PdfString, SaveOptions};
use halopdf_engine::{DocId, Edit, Session};

use crate::support::pdf;

/// A three-page file with `depth` single-child nodes above one leaf of `count` destinations;
/// destination `i` is on the first page when `i` is even, else on the last.
fn destination_graph(depth: usize, count: usize) -> Vec<u8> {
    let mut doc = Document::open(Arc::new(pdf::pages(3, ""))).unwrap();
    let pages = halopdf_organize::pages(&doc).unwrap();
    let pairs = (0..count)
        .flat_map(|i| {
            let page = if i % 2 == 0 { pages[0].obj } else { pages[2].obj };
            [Object::String(PdfString::text(&format!("dest-{i:05}"))), Object::Array(vec![Object::Ref(page), Object::name("Fit")])]
        })
        .collect();
    let mut leaf = Dict::new();
    leaf.set(b"Names".to_vec(), Object::Array(pairs));
    let mut tree = doc.add(leaf);
    for _ in 0..depth {
        let mut node = Dict::new();
        node.set(b"Kids".to_vec(), Object::Array(vec![Object::Ref(tree)]));
        tree = doc.add(node);
    }
    let mut names = Dict::new();
    names.set(b"Dests".to_vec(), Object::Ref(tree));
    doc.update_dict(doc.root().unwrap(), |d| d.set(b"Names".to_vec(), Object::Dict(names))).unwrap();
    halopdf_cos::write_incremental(&doc, &SaveOptions::default()).unwrap()
}

/// The document's own bytes, not just page counts or history labels. The fixture has exactly
/// `depth` single-child nodes, so its leaf is reached without a general walker.
fn assert_destinations(s: &Session, id: DocId, depth: usize, count: usize, deleted: bool) {
    let parsed = Document::open(s.get(id).unwrap().bytes.clone()).unwrap();
    let pages = halopdf_organize::pages(&parsed).unwrap();
    assert_eq!(pages.len(), if deleted { 2 } else { 3 });
    let catalog = parsed.get(parsed.root().unwrap());
    let names = parsed.resolve(catalog.as_dict().unwrap().get(b"Names").unwrap());
    let mut node = parsed.resolve(names.as_dict().unwrap().get(b"Dests").unwrap());
    for _ in 0..depth {
        let kids = node.as_dict().unwrap().get(b"Kids").unwrap().as_array().unwrap();
        assert_eq!(kids.len(), 1);
        let child = kids[0].clone();
        node = parsed.resolve(&child);
    }
    let pairs = node.as_dict().unwrap().get(b"Names").and_then(Object::as_array).unwrap();
    assert_eq!(pairs.len(), if deleted { count / 2 * 2 } else { count * 2 });
    let expected = (0..count).filter(|i| !deleted || i % 2 == 1);
    for (pair, i) in pairs.as_chunks::<2>().0.iter().zip(expected) {
        assert_eq!(pair[0].as_string().unwrap().to_text(), format!("dest-{i:05}"));
        let target = if i % 2 == 0 { pages[0].obj } else { pages.last().unwrap().obj };
        assert_eq!(pair[1].as_array().unwrap()[0].as_ref(), Some(target), "destination {i}");
    }
}

fn texts(s: &Session, id: DocId) -> Vec<String> {
    let bytes = s.get(id).unwrap().bytes.clone();
    (0..s.get(id).unwrap().info.pages.len()).map(|p| pdf::text(&bytes, p)).collect()
}

fn page(s: &Session, id: DocId, page: usize) -> (u32, u32, Vec<u8>) {
    pdf::render(&s.get(id).unwrap().bytes.clone(), page, 1.0)
}

fn delete_destination_tree(depth: usize, count: usize) {
    let original = destination_graph(depth, count);
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let id = s.open("source.pdf", None, Arc::new(original.clone()), None).unwrap();
    assert_destinations(&s, id, depth, count, false);
    // The second page, which becomes the first.
    let render = page(&s, id, 1);
    s.apply(id, Edit::SetInfo { key: "Title".into(), value: "Unsaved work".into() }).unwrap();
    s.apply(id, Edit::DeletePages { pages: vec![0] }).unwrap();
    assert_destinations(&s, id, depth, count, true);
    assert_eq!(texts(&s, id), ["Page 2", "Page 3"]);
    assert_eq!(page(&s, id, 0), render, "the page after the deleted one is drawn as it was");
    s.undo(id).unwrap();
    assert_destinations(&s, id, depth, count, false);
    assert_eq!(texts(&s, id), ["Page 1", "Page 2", "Page 3"]);
    assert_eq!(s.get(id).unwrap().info.title.as_deref(), Some("Unsaved work"));
    s.redo(id).unwrap();
    assert_destinations(&s, id, depth, count, true);
    assert_eq!(texts(&s, id), ["Page 2", "Page 3"]);
    assert_eq!(s.get(id).unwrap().info.title.as_deref(), Some("Unsaved work"));

    // A full copy, then an incremental update of that copy.
    let full = s.save_full_bytes(id).unwrap();
    let mut b = Session::new().with_clock(|| 1_700_000_000);
    let reopened = b.open("saved.pdf", None, full.clone(), None).unwrap();
    assert_destinations(&b, reopened, depth, count, true);
    assert_eq!(page(&b, reopened, 0), render);
    assert_eq!(b.get(reopened).unwrap().info.title.as_deref(), Some("Unsaved work"));
    b.apply(reopened, Edit::SetInfo { key: "Author".into(), value: "Incremental probe".into() }).unwrap();
    let incremental = b.save_bytes(reopened).unwrap();
    assert!(incremental.len() > full.len() && incremental.starts_with(&full));

    let mut c = Session::new();
    let last = c.open("saved.pdf", None, incremental, None).unwrap();
    assert_destinations(&c, last, depth, count, true);
    assert_eq!(texts(&c, last), ["Page 2", "Page 3"]);
    assert_eq!(page(&c, last, 0), render);
    let info = &c.get(last).unwrap().info;
    assert_eq!((info.title.as_deref(), info.author.as_deref()), (Some("Unsaved work"), Some("Incremental probe")));
}

#[test]
fn page_delete_handles_deep_destination_trees_with_history_and_reopen() {
    delete_destination_tree(16_384, 2);
}

#[test]
fn page_delete_handles_sixty_thousand_destinations_with_history_and_reopen() {
    delete_destination_tree(0, 60_000);
}
