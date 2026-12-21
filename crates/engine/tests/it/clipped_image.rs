//! An image drawn through a clip it shares with other content: what shows of it, what moving it
//! does, and that editing the text beside it leaves it alone.

use std::sync::Arc;

use halopdf_engine::{BlockStyle, Edit, ImageEdit, Session};

use crate::support::pdf;

/// A 200 × 300 page whose content clips to the box (30, 170)–(160, 250), shared by a caption and a
/// one-colour image that covers far more than the clip, and then draws a second caption.
fn clipped() -> Vec<u8> {
    let content = "q 30 170 130 80 re W* n q 800 0 0 900 -300 -400 cm /Im0 Do Q BT /F1 12 Tf 30 195 Td (Shared caption) Tj ET Q \
                   BT /F1 12 Tf 30 130 Td (Editable caption) Tj ET";
    let bodies = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [4 0 R] /Count 1 /MediaBox [0 0 200 300] >>".to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Resources << /Font << /F1 3 0 R >> /XObject << /Im0 6 0 R >> >> >>".to_vec(),
        pdf::stream("", content),
        pdf::stream("/Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceRGB", [220u8, 235, 245]),
    ];
    pdf::build(&bodies, "")
}

/// A clipped image reports the part that shows apart from its raw placement; moving it leaves a
/// clip it shares with the caption where it is (#1049 moves only an image's own clip); the page
/// looks the same, saved and opened again, and after an undo; and a text edit beside it keeps the
/// image's placement and clip through a save.
#[test]
fn clipped_image_bounds_and_text_edit_save_reopen() {
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let id = s.open("clipped.pdf", None, Arc::new(clipped()), None).unwrap();
    let render = |s: &Session| pdf::render(&s.get(id).unwrap().bytes, 0, 1.0);
    let pixels = render(&s);
    let images = s.get(id).unwrap().page_images(0);
    assert_eq!(images.len(), 1);
    // What shows is the clip, in user space; the raw placement stays available for transforms.
    let shown = [30.0, 170.0, 160.0, 250.0];
    assert_eq!(images[0].visible_rect, Some(shown));
    assert_eq!(images[0].rect, [-300.0, -400.0, 500.0, 500.0], "raw placement remains available for transforms");
    // A point (50, 60) from the top left is on it, (20, 60) is not.
    let on = |x: f64, y_from_top: f64| {
        let y = 300.0 - y_from_top;
        x >= shown[0] && x <= shown[2] && y >= shown[1] && y <= shown[3]
    };
    assert!(on(50.0, 60.0) && !on(20.0, 60.0));
    // The object list reports what shows too.
    let objects = s.get(id).unwrap().editable_objects(0).unwrap();
    let object = objects.iter().find(|o| o.content_type == "image").expect("the image is listed");
    assert_eq!(Some(object.rect), images[0].visible_rect);
    assert_eq!(render(&s), pixels, "inventory does not change rendering");

    let labels: Vec<_> = s.get(id).unwrap().text_blocks(0).iter().map(|b| (b.text.clone(), b.rect)).collect();
    assert_eq!(labels.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(), ["Shared caption", "Editable caption"]);
    s.apply(id, Edit::EditPageImage { page: 0, index: 0, change: ImageEdit::Move([-432.0, -660.0, 688.0, 600.0]) }).unwrap();
    let resized = s.get(id).unwrap().page_images(0);
    assert_eq!(resized[0].visible_rect, Some(shown), "a clip shared with the caption stays where it is");
    assert_ne!(resized[0].rect, images[0].rect, "the image itself moved");
    assert_eq!(s.get(id).unwrap().text_blocks(0).iter().map(|b| (b.text.clone(), b.rect)).collect::<Vec<_>>(), labels);
    // The one-colour image still fills the fixed shared clip, so the page looks the same.
    let resized_pixels = render(&s);
    assert_eq!(resized_pixels, pixels);
    let saved = s.save_bytes(id).unwrap();
    let mut again = Session::new();
    let resized_re = again.open("resized.pdf", None, saved.clone(), None).unwrap();
    assert_eq!(again.get(resized_re).unwrap().page_images(0)[0].visible_rect, resized[0].visible_rect);
    assert_eq!(again.get(resized_re).unwrap().page_images(0)[0].rect, resized[0].rect);
    assert_eq!(pdf::render(&saved, 0, 1.0), resized_pixels);
    s.undo(id).unwrap();
    assert_eq!(render(&s), pixels);
    assert_eq!(s.get(id).unwrap().page_images(0)[0].rect, images[0].rect);

    s.apply(id, Edit::EditTextBlock { page: 0, block: 1, text: "Edited caption".into(), style: BlockStyle::default() }).unwrap();
    let saved = s.save_bytes(id).unwrap();
    let re = again.open("edited.pdf", None, saved, None).unwrap();
    let doc = again.get(re).unwrap();
    assert_eq!(doc.text_blocks(0)[1].editor_text, "Edited caption");
    let kept = &doc.page_images(0)[0];
    assert_eq!((kept.rect, kept.visible_rect), (images[0].rect, images[0].visible_rect), "image placement and crop survive text editing");
    s.undo(id).unwrap();
    assert_eq!(render(&s), pixels);
}

/// The same page with the clip, the grey fill and the image's `Do` spread over three content
/// streams, so the image's own crop (its clip, which only it uses) is in a state that carries
/// from one piece to the next.
fn nested() -> Vec<u8> {
    let bodies = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [4 0 R] /Count 1 /MediaBox [0 0 200 300] >>".to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Contents [5 0 R 6 0 R 7 0 R] /Resources << /Font << /F1 3 0 R >> /XObject << /Im0 8 0 R >> >> >>".to_vec(),
        pdf::stream("", "q 30 170 130 80 re W*"),
        pdf::stream("", "n 0.5 g q 800 0 0 900 -300 -400 cm /Im0 Do"),
        pdf::stream("", "Q Q BT /F1 12 Tf 30 130 Td (Neighbour caption) Tj ET"),
        pdf::stream("/Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceRGB", [220u8, 235, 245]),
    ];
    pdf::build(&bodies, "")
}

/// Moving a cropped image whose crop and drawing are in different content streams resizes the
/// crop with it, about the crop's upper left corner: the pixels stay the same, the neighbouring
/// text does not move, and the result is the same saved and opened again, and after an undo.
#[test]
fn private_crops_with_nested_state_resize_save_reopen_and_undo() {
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let id = s.open("crop.pdf", None, Arc::new(nested()), None).unwrap();
    let render = |s: &Session| pdf::render(&s.get(id).unwrap().bytes, 0, 1.0);
    let original = s.get(id).unwrap().page_images(0);
    let labels: Vec<_> = s.get(id).unwrap().text_blocks(0).iter().map(|b| (b.text.clone(), b.rect)).collect();
    assert_eq!(labels.len(), 1);
    let pixels = render(&s);
    assert_eq!(original[0].visible_rect, Some([30.0, 170.0, 160.0, 250.0]));
    for factor in [1.2, 0.7] {
        // The image's box grows or shrinks about the upper left corner of what shows.
        let rect =
            [30.0 + (-300.0 - 30.0) * factor, 250.0 + (-400.0 - 250.0) * factor, 30.0 + (500.0 - 30.0) * factor, 250.0 + (500.0 - 250.0) * factor];
        s.apply(id, Edit::EditPageImage { page: 0, index: 0, change: ImageEdit::Move(rect) }).unwrap();
        let images = s.get(id).unwrap().page_images(0);
        let expected = [30.0, 250.0 - 80.0 * factor, 30.0 + 130.0 * factor, 250.0];
        let visible = images[0].visible_rect.expect("still cropped");
        assert!(visible.iter().zip(expected).all(|(a, b)| (a - b).abs() < 0.01), "{visible:?} vs {expected:?}");
        assert_eq!((images[0].width, images[0].height, images[0].object), (original[0].width, original[0].height, original[0].object));
        assert_eq!(s.get(id).unwrap().text_blocks(0).iter().map(|b| (b.text.clone(), b.rect)).collect::<Vec<_>>(), labels);
        let resized = render(&s);
        assert_ne!(resized, pixels, "the actual crop changes size");
        let saved = s.save_bytes(id).unwrap();
        let mut again = Session::new();
        let re = again.open("resized.pdf", None, saved.clone(), None).unwrap();
        let reopened = again.get(re).unwrap().page_images(0);
        assert_eq!((reopened[0].rect, reopened[0].visible_rect), (images[0].rect, images[0].visible_rect));
        assert_eq!(pdf::render(&saved, 0, 1.0), resized);
        s.undo(id).unwrap();
        assert_eq!(render(&s), pixels);
        let back = s.get(id).unwrap().page_images(0);
        assert_eq!((back[0].rect, back[0].visible_rect), (original[0].rect, original[0].visible_rect));
    }
}
