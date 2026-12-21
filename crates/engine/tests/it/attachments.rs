//! Document attachments next to the paper-clip comments of a page.

use std::sync::Arc;

use halopdf_engine::{AttachIcon, Edit, NewAnnotation, Session, Shape, Style};
use halopdf_render::AttachmentSource;

/// A document-level attachment is listed under its own key. A paper-clip comment on a page with
/// the same file name is not it: the first attachment keeps its plain name and a second is numbered.
#[test]
fn attachment_add_reports_its_own_key_when_a_page_comment_has_the_same_file_name() {
    let mut s = Session::new();
    let bytes = s.create_blank(300.0, 400.0, 1).unwrap();
    let id = s.open("a.pdf", None, bytes, None).unwrap();
    let shape = Shape::Attachment { at: [20.0, 300.0], icon: AttachIcon::Paperclip, file: "notes.txt".into(), data: b"on the page".to_vec() };
    s.apply(id, Edit::AddAnnotation(NewAnnotation { page: 0, shape, style: Style::default(), contents: String::new(), author: "Ada".into() }))
        .unwrap();
    // The file as saved and reopened, as a tool would read it from disk.
    let saved = s.save_bytes(id).unwrap();
    let id = s.open("a.pdf", None, saved, None).unwrap();

    // Only the document-level keys: a comment's attachment of the same name is not the new one.
    let keys = |s: &Session| -> Vec<String> {
        s.get(id)
            .unwrap()
            .info
            .attachments
            .iter()
            .filter_map(|a| match &a.source {
                AttachmentSource::Document { key } => Some(key.clone()),
                AttachmentSource::Annotation { .. } => None,
            })
            .collect()
    };
    assert!(keys(&s).is_empty());
    let add = |s: &mut Session| {
        s.apply(id, Edit::AddAttachment { name: "notes.txt".into(), bytes: b"for the document".to_vec(), description: None, mime: None }).unwrap();
    };
    add(&mut s);
    assert_eq!(keys(&s), ["notes.txt"]);
    add(&mut s);
    assert_eq!(keys(&s), ["notes.txt", "notes.txt (2)"]);
    // The comment's file is still listed, by its page.
    let doc = s.get(id).unwrap();
    assert_eq!(doc.info.attachments.iter().filter(|a| matches!(a.source, AttachmentSource::Annotation { page: 0, .. })).count(), 1);
}

/// An attachment is listed under the name its file specification shows (`/UF`, `/F`) and edited
/// under its key in the name tree, which may differ: editing by the key changes the right entry,
/// leaves the key as it was in a saved file, and a key that is not there is refused.
#[test]
fn attachment_edit_resolves_the_key_apart_from_the_listed_name() {
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let blank = s.create_blank(300.0, 400.0, 1).unwrap();
    let id = s.open("a.pdf", None, blank, None).unwrap();
    s.apply(id, Edit::AddAttachment { name: "storage-key.txt".into(), bytes: b"payload".to_vec(), description: None, mime: None }).unwrap();

    // The file specification names its file differently from the key it is stored under.
    let mut source = halopdf_cos::Document::open(s.save_full_bytes(id).unwrap()).unwrap();
    let catalog = source.get(source.root().unwrap()).as_dict().unwrap().clone();
    let names = source.resolve(catalog.get(b"Names").unwrap()).as_dict().unwrap().clone();
    let tree = source.resolve(names.get(b"EmbeddedFiles").unwrap()).as_dict().unwrap().clone();
    let pairs = source.resolve(tree.get(b"Names").unwrap()).as_array().unwrap().clone();
    let spec = pairs.get(1).and_then(halopdf_cos::Object::as_ref).unwrap();
    source
        .update_dict(spec, |dict| {
            let name = halopdf_cos::Object::String(halopdf_cos::PdfString::text("visible-name.txt"));
            dict.set(b"F".to_vec(), name.clone());
            dict.set(b"UF".to_vec(), name);
        })
        .unwrap();
    let bytes = halopdf_cos::write_full(&source, &halopdf_cos::SaveOptions::default()).unwrap();
    let id = s.open("named.pdf", None, Arc::new(bytes), None).unwrap();

    let listed = s.get(id).unwrap().info.attachments[0].clone();
    assert_eq!(listed.name, "visible-name.txt");
    assert_eq!(listed.source, AttachmentSource::Document { key: "storage-key.txt".into() });
    s.apply(id, Edit::EditAttachmentDescription { key: "storage-key.txt".into(), description: Some("Updated".into()) }).unwrap();
    assert_eq!(s.get(id).unwrap().info.attachments[0].description.as_deref(), Some("Updated"));
    // The listed name is not a key.
    let before = s.get(id).unwrap().bytes.clone();
    assert!(s.apply(id, Edit::EditAttachmentDescription { key: "missing.txt".into(), description: Some("x".into()) }).is_err());
    assert!(s.apply(id, Edit::EditAttachmentDescription { key: "visible-name.txt".into(), description: Some("x".into()) }).is_err());
    assert!(Arc::ptr_eq(&s.get(id).unwrap().bytes, &before), "a key that is not there changes nothing");

    let saved = halopdf_cos::Document::open(s.save_full_bytes(id).unwrap()).unwrap();
    let catalog = saved.get(saved.root().unwrap()).as_dict().unwrap().clone();
    let names = saved.resolve(catalog.get(b"Names").unwrap()).as_dict().unwrap().clone();
    let tree = saved.resolve(names.get(b"EmbeddedFiles").unwrap()).as_dict().unwrap().clone();
    let pairs = saved.resolve(tree.get(b"Names").unwrap()).as_array().unwrap().clone();
    assert_eq!(pairs.first().and_then(halopdf_cos::Object::as_string).map(halopdf_cos::PdfString::to_text).as_deref(), Some("storage-key.txt"));
}
