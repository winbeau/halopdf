//! Optimize across content stream boundaries (the Merge image fragments option): a page whose
//! content is split in pieces keeps its text, its drawing and its images' order.

use std::sync::Arc;

use halopdf_cos::{Dict, Document, Object, SaveOptions, Stream, write_full};
use halopdf_engine::Session;
use halopdf_engine::optimize::Preset;

use crate::support::pdf;

const COLORS: [[u8; 3]; 4] = [[220, 30, 40], [20, 190, 60], [30, 60, 220], [230, 190, 20]];

fn fixture(ending: &str, split_operands: bool) -> Vec<u8> {
    let mut doc = Document::new_empty();
    let pages = doc.get(doc.root().unwrap()).as_dict().unwrap().reference(b"Pages").unwrap();
    let font = doc.add(Object::Dict(Dict::from_iter([
        (b"Type".to_vec(), Object::name("Font")),
        (b"Subtype".to_vec(), Object::name("Type1")),
        (b"BaseFont".to_vec(), Object::name("Helvetica")),
    ])));
    let mut xobjects = Dict::new();
    for (i, color) in COLORS.iter().enumerate() {
        let dict = Dict::from_iter([
            (b"Type".to_vec(), Object::name("XObject")),
            (b"Subtype".to_vec(), Object::name("Image")),
            (b"Width".to_vec(), 20.into()),
            (b"Height".to_vec(), 5.into()),
            (b"BitsPerComponent".to_vec(), 8.into()),
            (b"ColorSpace".to_vec(), Object::name("DeviceRGB")),
        ]);
        let image = doc.add(Object::Stream(Stream::flate(dict, &color.repeat(100))));
        xobjects.set(format!("Im{i}").into_bytes(), Object::Ref(image));
    }
    // q and the translation stay active across both pieces. The optional split places
    // the final two cm operands and its operator in the next stream.
    let first = if split_operands {
        "q 1 0 0 1".to_string()
    } else {
        format!("q 1 0 0 1 10 0 cm\nBT /F1 20 Tf 30 730 Td (FIRST) Tj ET\n% trailing comment{ending}")
    };
    let mut second = if split_operands {
        "10 0 cm\nBT /F1 20 Tf 30 730 Td (FIRST) Tj ET\n".to_string()
    } else {
        "BT /F1 20 Tf 30 400 Td (HIDDEN) Tj ET\n".to_string()
    };
    for i in 0..4 {
        second.push_str(&format!("q 20 0 0 5 100 {} cm /Im{i} Do Q\n", 200 + (3 - i) * 5));
    }
    second.push_str("BT /F1 20 Tf 30 100 Td (LAST) Tj ET\nQ\n");
    let contents: Vec<Object> =
        [first, second].into_iter().map(|piece| Object::Ref(doc.add(Object::Stream(Stream::from_raw(Dict::new(), piece.into_bytes()))))).collect();
    let resources = Dict::from_iter([
        (b"Font".to_vec(), Object::Dict(Dict::from_iter([(b"F1".to_vec(), Object::Ref(font))]))),
        (b"XObject".to_vec(), Object::Dict(xobjects)),
    ]);
    let page = doc.add(Object::Dict(Dict::from_iter([
        (b"Type".to_vec(), Object::name("Page")),
        (b"Parent".to_vec(), Object::Ref(pages)),
        (b"MediaBox".to_vec(), Object::Array(vec![0.into(), 0.into(), 600.into(), 800.into()])),
        (b"Resources".to_vec(), Object::Dict(resources)),
        (b"Contents".to_vec(), Object::Array(contents)),
    ])));
    doc.update_dict(pages, |dict| {
        dict.set(b"Kids".to_vec(), Object::Array(vec![Object::Ref(page)]));
        dict.set(b"Count".to_vec(), Object::Int(1));
    })
    .unwrap();
    write_full(&doc, &SaveOptions::default()).unwrap()
}

fn check_page(bytes: &Arc<Vec<u8>>, hidden: bool, phase: &str) {
    let words: Vec<String> = pdf::text(bytes, 0).split_whitespace().map(str::to_owned).collect();
    assert_eq!(words, if hidden { vec!["FIRST", "HIDDEN", "LAST"] } else { vec!["FIRST", "LAST"] }, "{phase} text");
    let (width, height, rgba) = pdf::render(bytes, 0, 1.0);
    assert_eq!((width, height), (600, 800));
    let pixel = |x: usize, y: usize| &rgba[(y * 600 + x) * 4..(y * 600 + x) * 4 + 3];
    let dark = |left, top, right, bottom| {
        (top..bottom).flat_map(|y| (left..right).map(move |x| (x, y))).filter(|&(x, y)| pixel(x, y).iter().any(|v| *v < 128)).count()
    };
    assert!(dark(35, 45, 130, 75) > 30, "{phase}: FIRST must draw at its translated position");
    assert!(dark(35, 675, 130, 705) > 30, "{phase}: LAST must draw at its translated position");
    assert_eq!(dark(35, 375, 150, 405) > 0, hidden, "{phase}: HIDDEN region must match the real comment ending");
    for (row, color) in COLORS.iter().enumerate() {
        for y in 581 + row * 5..584 + row * 5 {
            for x in 112..128 {
                assert_eq!(pixel(x, y), color, "{phase}: strip {row}, pixel {x},{y}");
            }
        }
    }
    assert_eq!(pixel(105, 590), [255, 255, 255], "{phase}: the cross-piece translation stays active");
}

fn check_saved_images(bytes: &Arc<Vec<u8>>, merged: bool) {
    let doc = Document::open(bytes.clone()).unwrap();
    let root = doc.get(doc.root().unwrap());
    let pages = doc.get(root.as_dict().unwrap().reference(b"Pages").unwrap());
    let kids = pages.as_dict().unwrap().get(b"Kids").unwrap().as_array().unwrap();
    let page = doc.resolve(&kids[0]);
    let resources = doc.resolve(page.as_dict().unwrap().get(b"Resources").unwrap());
    let xobjects = doc.resolve(resources.as_dict().unwrap().get(b"XObject").unwrap());
    let images: Vec<_> = xobjects.as_dict().unwrap().iter().map(|(_, value)| doc.resolve(value)).collect();
    assert_eq!(images.len(), if merged { 1 } else { 4 });
    if merged {
        let Object::Stream(image) = &*images[0] else { panic!("expected saved image") };
        assert_eq!((image.dict.int(b"Width"), image.dict.int(b"Height")), (Some(20), Some(20)));
        let expected: Vec<_> = COLORS.iter().flat_map(|color| color.repeat(100)).collect();
        assert_eq!(image.decoded().unwrap(), expected, "saved RGB rows keep their strip order");
    }
}

fn roundtrip(ending: &str, split_operands: bool, merge: bool) {
    let mut s = Session::new();
    let input = Arc::new(fixture(ending, split_operands));
    let id = s.open("input.pdf", None, input.clone(), None).unwrap();
    let hidden = !ending.is_empty() && !split_operands;
    check_page(&input, hidden, "original");
    let mut settings = Preset::Standard.settings();
    settings.merge_fragments = merge;
    for images in [&mut settings.color, &mut settings.gray] {
        images.downsample = false;
        images.compression = halopdf_engine::optimize::Compression::Retain;
    }
    let (output, report) = s.optimized_bytes(id, &settings, &[]).unwrap();
    assert_eq!(report.optimize.fragments_merged, if merge { 4 } else { 0 });
    assert_eq!(report.optimize.merged_images, usize::from(merge));
    let reopened = s.open("output.pdf", None, output.clone(), None).unwrap();
    assert_eq!(s.get(reopened).unwrap().info.pages.len(), 1);
    check_page(&output, hidden, "reopened");
    check_saved_images(&output, merge);
}

/// An optimized copy of a page whose content is two pieces keeps the comment at the end of the
/// first piece from swallowing the second's first line, merges the four image strips into one
/// image and leaves the page as it was.
#[test]
fn fragment_merge_preserves_a_comment_across_content_pieces() {
    roundtrip("", false, true);
}

/// A comment ends at a line feed, a carriage return or both: where the piece ends with a real
/// ending, the first line of the next piece stays its own.
#[test]
fn fragment_merge_preserves_explicit_comment_line_endings() {
    for ending in ["\n", "\r", "\r\n"] {
        roundtrip(ending, false, true);
    }
}

/// Operands of an operator split over two pieces, and the graphics state across them, survive.
#[test]
fn fragment_merge_preserves_split_operands_and_graphics_state() {
    roundtrip("", true, true);
}

/// With the option off, nothing is merged and the pieces stay as they are.
#[test]
fn disabled_fragment_merge_preserves_content_pieces() {
    roundtrip("", false, false);
}
