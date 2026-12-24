//! Image signatures and initials: placed with their transparency, resized, saved, previewed.

use std::sync::Arc;

use halopdf_engine::signature_image::SignatureImage;
use halopdf_engine::{DocId, Edit, Protection, Session};
use halopdf_render::PageInfo;

use crate::support::pdf;

/// A 120 × 40 PNG, transparent except for an ink block at x 40..80, y 10..30 coloured `ink`.
fn signature_png(ink: [u8; 4]) -> Vec<u8> {
    let rgba: Vec<u8> =
        (0..40).flat_map(|y| (0..120).flat_map(move |x| if (40..80).contains(&x) && (10..30).contains(&y) { ink } else { [0, 0, 0, 0] })).collect();
    let image = halopdf_image_codecs::Image::from_u8(120, 40, halopdf_image_codecs::ChannelLayout::Rgba, rgba).unwrap();
    halopdf_image_codecs::encode(&image, halopdf_image_codecs::Format::Png, &halopdf_image_codecs::EncodeOptions::default()).unwrap()
}

/// The user-space point under the view point (x, y) of a page.
fn user(info: &PageInfo, x: f64, y: f64) -> [f64; 2] {
    info.view_to_user(x as f32, y as f32).map(f64::from)
}

fn user_rect(info: &PageInfo, r: [f64; 4]) -> [f64; 4] {
    let (a, b) = (user(info, r[0], r[1]), user(info, r[2], r[3]));
    [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])]
}

fn place(s: &mut Session, id: DocId, image: &SignatureImage, at: [f64; 2], initials: bool) {
    let info = s.get(id).unwrap().info.pages[0].clone();
    s.apply(id, image.edit(0, &info, user(&info, at[0], at[1]), initials, "Ada").unwrap()).unwrap();
}

fn drawn(s: &Session, id: DocId) -> (u32, Vec<u8>) {
    let (width, _, pixels) = pdf::render(&s.get(id).unwrap().display.clone(), 0, 1.0);
    (width, pixels)
}

fn at(width: u32, pixels: &[u8], x: u32, y: u32) -> [u8; 4] {
    let at = ((y * width + x) * 4) as usize;
    pixels[at..at + 4].try_into().unwrap()
}

fn comments(s: &Session, id: DocId) -> usize {
    s.get(id).unwrap().info.annotations.iter().filter(|a| a.subtype != "Popup").count()
}

/// An image signature keeps its transparency (the margin shows the page, the ink is embedded),
/// can be resized with the edit the selection handles use (refused when the box is invalid or the
/// comment locked), undoes and redoes by name, and the resized look survives a save.
#[test]
fn image_signatures_preserve_transparency_resize_and_survive_save() {
    let image = SignatureImage::from_bytes(&signature_png([0, 0, 0, 255])).unwrap();
    assert!(SignatureImage::from_bytes(b"broken").is_err());
    let mut s = Session::new();
    let blank = s.create_blank(200.0, 300.0, 1).unwrap();
    let id = s.open("signature.pdf", None, blank, None).unwrap();
    place(&mut s, id, &image, [20.0, 60.0], false);
    place(&mut s, id, &image, [20.0, 120.0], true);

    let (width, before) = drawn(&s, id);
    assert_eq!(at(width, &before, 25, 60), [255, 255, 255, 255], "transparent margin exposes the page");
    assert_eq!(at(width, &before, 65, 60), [0, 0, 0, 255], "signature ink is embedded");
    assert_eq!(s.get(id).unwrap().can_undo(), Some("Add initials"));
    s.undo(id).unwrap();
    assert_eq!(comments(&s, id), 1);
    s.redo(id).unwrap();

    // The same resize edit the selection handles use must keep the imported appearance.
    let info = s.get(id).unwrap().info.pages[0].clone();
    for rect in [[20.0, 40.0, 20.0, 88.0], [20.0, 40.0, 100000000.0, 88.0]] {
        let resize = Edit::ResizeAnnotation { page: 0, index: 0, rect: user_rect(&info, rect) };
        assert!(s.apply(id, resize).is_err(), "{rect:?}");
    }
    let resize = |s: &mut Session| s.apply(id, Edit::ResizeAnnotation { page: 0, index: 0, rect: user_rect(&info, [20.0, 40.0, 164.0, 88.0]) });
    s.apply(id, Edit::LockAnnotation { page: 0, index: 0, locked: true }).unwrap();
    assert!(resize(&mut s).is_err(), "a locked comment is not resized");
    s.apply(id, Edit::LockAnnotation { page: 0, index: 0, locked: false }).unwrap();
    assert_eq!(drawn(&s, id).1, before, "invalid and locked resizes leave the image intact");

    resize(&mut s).unwrap();
    let (width, resized) = drawn(&s, id);
    assert_eq!(at(width, &resized, 110, 64), [0, 0, 0, 255], "resizing scales the original ink");
    assert_eq!(at(width, &resized, 25, 64), [255, 255, 255, 255], "resizing retains alpha");
    assert_eq!(s.get(id).unwrap().can_undo(), Some("Resize comment"));
    s.undo(id).unwrap();
    assert_eq!(drawn(&s, id).1, before);
    s.redo(id).unwrap();
    assert_eq!(drawn(&s, id).1, resized);

    let saved = s.save_bytes(id).unwrap();
    let mut again = Session::new();
    let reopened = again.open("signed.pdf", None, saved, None).unwrap();
    assert_eq!(comments(&again, reopened), 2);
    assert_eq!(drawn(&again, reopened).1, resized, "resized appearances retain alpha and geometry after save");
    assert_eq!(comments(&s, id), 2);
}

/// The layers of a live signature gesture — the page without the signature, and its embedded
/// image with alpha — are read-only, on a turned page, with an opacity, and after an encrypted
/// save and reopen; a preview of what is not an image signature is refused or empty.
#[test]
fn image_signature_preview_layers_are_read_only_and_survive_encrypted_save() {
    let image = SignatureImage::from_bytes(&signature_png([20, 40, 60, 128])).unwrap();
    let mut s = Session::new();
    let id = s.open("form.pdf", None, Arc::new(pdf::pages(1, "")), None).unwrap();
    s.apply(id, Edit::RotatePages { pages: vec![0], degrees: 90 }).unwrap();
    place(&mut s, id, &image, [20.0, 40.0], true);
    let (_, expected) = drawn(&s, id);
    place(&mut s, id, &image, [120.0, 100.0], false);
    s.apply(id, Edit::StyleAnnotation { page: 0, index: 1, color: None, opacity: Some(0.5), width: None, endings: None }).unwrap();
    s.apply(id, Edit::Protect(Protection { open_password: Some("preview-test".into()), ..Protection::default() })).unwrap();
    let saved = s.save_bytes(id).unwrap();
    let reopened = s.open("signed.pdf", None, saved, Some("preview-test")).unwrap();

    for doc_id in [id, reopened] {
        let doc = s.get(doc_id).unwrap();
        let (generation, bytes, undo) = (doc.edit_generation(), doc.bytes.clone(), doc.can_undo().map(str::to_owned));
        let preview = doc.image_signature_preview(0, 1).unwrap().expect("an image signature");
        assert_eq!(doc.info.pages[0].rotation, 90);
        assert_eq!((i64::from(doc.info.pages[0].rotation) - preview.turn).rem_euclid(360), 0, "placed upright as displayed on the turned page");
        assert_eq!(preview.opacity, 0.5);
        assert_eq!(preview.image.size(), [120, 40]);
        assert_eq!(preview.render_background(1.0).unwrap().rgba.to_vec(), expected, "page text and the other signature remain");
        let rgba = preview.image.rgba();
        assert_eq!(rgba[(20 * 120 + 5) * 4 + 3], 0);
        assert_eq!(rgba[(20 * 120 + 60) * 4..][..4], [20, 40, 60, 128], "embedded alpha and colour survive reopen");
        // Read-only: the document is as it was.
        assert_eq!(doc.edit_generation(), generation);
        assert!(Arc::ptr_eq(&bytes, &doc.bytes));
        assert_eq!(doc.can_undo().map(str::to_owned), undo);
        assert!(preview.render_background(f32::NAN).is_err());
        assert!(doc.image_signature_preview(0, 999).is_err());
    }

    // A comment that is not an image signature has no image to preview.
    let shape = halopdf_engine::Shape::Mark { rect: [10.0, 10.0, 30.0, 30.0], mark: halopdf_engine::FillMark::Check };
    let style = halopdf_engine::Style::default_for(&shape);
    s.apply(reopened, Edit::AddAnnotation(halopdf_engine::NewAnnotation { page: 0, shape, style, contents: String::new(), author: "Ada".into() }))
        .unwrap();
    assert!(!matches!(s.get(reopened).unwrap().image_signature_preview(0, 2), Ok(Some(_))));
}
