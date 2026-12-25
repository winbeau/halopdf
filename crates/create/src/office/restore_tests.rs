//! Pictures put back into a stand-in for PowerPoint's own PDF: made here, with the pictures made
//! smaller as PowerPoint makes them.

use std::sync::Arc;

use halopdf_content::ops;
use halopdf_cos::{Dict, Document, ObjRef, Object, SaveOptions, Stream, write_full};
use halopdf_image_codecs::{ChannelLayout, EncodeOptions, Format, Image};
use halopdf_zip::{Compression, Writer};

use super::check::{Replaced, check};
use super::package::{Package, needs_password, plain_copy};
use super::pictures::{Pixels, Stored, native_pixels, picture_in_place, same_picture};
use super::restore::{Restored, restore};
use super::*;

const NS: &str = r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006""#;
const GO_ON: &dyn Fn() -> bool = &|| false;

fn rgb(width: u32, height: u32, at: impl Fn(u32, u32) -> [u8; 3]) -> Pixels {
    let data = (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).flat_map(|(x, y)| at(x, y)).collect();
    Pixels { width, height, components: 3, data }
}

/// Something like a photograph: smooth, with grain and many colours. `seed` moves its parts.
fn photo(width: u32, height: u32, seed: u32) -> Pixels {
    let mut state = u64::from(seed) + 1;
    let grain: Vec<u8> = (0..width * height)
        .map(|_| {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            ((state >> 60) & 7) as u8
        })
        .collect();
    rgb(width, height, |x, y| {
        let g = grain[(y * width + x) as usize];
        let (u, v) = (f64::from(x) / f64::from(width), f64::from(y) / f64::from(height));
        let hill = 0.5 + 0.2 * (u * 6.0 + f64::from(seed)).sin();
        if v < hill { [80 + g, 120 + (v * 120.0) as u8 + g, 200 + g] } else { [60 + (u * 150.0) as u8 + g, 110 + g, 40 + (v * 60.0) as u8 + g] }
    })
}

/// `picture` at another size, as PowerPoint makes it for the PDF.
fn resized(picture: &Pixels, width: u32, height: u32) -> Pixels {
    let image = image::RgbImage::from_raw(picture.width, picture.height, picture.data.clone()).unwrap();
    let data = image::imageops::resize(&image, width, height, image::imageops::FilterType::Triangle).into_raw();
    Pixels { width, height, components: 3, data }
}

fn png(layout: ChannelLayout, width: u32, height: u32, data: Vec<u8>) -> Vec<u8> {
    halopdf_image_codecs::encode(&Image::from_u8(width, height, layout, data).unwrap(), Format::Png, &EncodeOptions::default()).unwrap()
}

fn as_png(p: &Pixels) -> Vec<u8> {
    png(ChannelLayout::Rgb, p.width, p.height, p.data.clone())
}

fn as_jpeg(p: &Pixels, quality: u8, segments: &[(u8, Vec<u8>)]) -> Vec<u8> {
    halopdf_jpeg::encode_baseline(&p.data, p.width as usize, p.height as usize, 3, quality, halopdf_jpeg::ChromaSubsampling::S420, segments).unwrap()
}

/// A slide's XML around its shapes, and its picture files by relationship.
#[derive(Default)]
struct SlideOf {
    shapes: String,
    pictures: Vec<(&'static str, Vec<u8>)>,
    hidden: bool,
}

/// `<p:pic>` of relationship `id` at `[left, top, width, height]` points, with `extra` in the blip and `crop`.
fn pic(id: &str, place: [f64; 4], effects: &str, crop: &str) -> String {
    let [x, y, w, h] = place.map(|v| (v * 12_700.0).round());
    format!(
        r#"<p:pic><p:nvPicPr><p:cNvPr id="2" name="Picture {id}"/></p:nvPicPr><p:blipFill><a:blip r:embed="{id}">{effects}</a:blip>{crop}</p:blipFill><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm></p:spPr></p:pic>"#
    )
}

fn slide(pictures: Vec<(&'static str, Vec<u8>)>, shapes: String) -> SlideOf {
    SlideOf { shapes, pictures, hidden: false }
}

fn zip(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Writer::new();
    for (name, data) in entries {
        out.add(name, data, Compression::Deflated).unwrap();
    }
    out.finish().unwrap()
}

/// A presentation of slides of `cx` × `cy` EMU.
fn pptx((cx, cy): (u32, u32), slides: &[SlideOf]) -> Vec<u8> {
    let rels =
        |items: String| format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{items}</Relationships>"#);
    let rel = |id: &str, kind: &str, target: &str| {
        format!(r#"<Relationship Id="{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}" Target="{target}"/>"#)
    };
    let ids: String = (1..=slides.len()).map(|i| format!(r#"<p:sldId id="{}" r:id="rId{i}"/>"#, 255 + i)).collect();
    let targets: String = (1..=slides.len()).map(|i| rel(&format!("rId{i}"), "slide", &format!("slides/slide{i}.xml"))).collect();
    let mut entries = vec![
        ("[Content_Types].xml".to_owned(), br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>"#.to_vec()),
        ("_rels/.rels".to_owned(), rels(rel("rId1", "officeDocument", "ppt/presentation.xml")).into_bytes()),
        (
            "ppt/presentation.xml".to_owned(),
            format!(r#"<p:presentation {NS}><p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx="{cx}" cy="{cy}"/></p:presentation>"#).into_bytes(),
        ),
        ("ppt/_rels/presentation.xml.rels".to_owned(), rels(targets).into_bytes()),
    ];
    let mut media: Vec<(String, Vec<u8>)> = Vec::new();
    for (i, slide) in slides.iter().enumerate() {
        let show = if slide.hidden { r#" show="0""# } else { "" };
        let xml = format!(r#"<p:sld {NS}{show}><p:cSld><p:spTree>{}</p:spTree></p:cSld></p:sld>"#, slide.shapes);
        entries.push((format!("ppt/slides/slide{}.xml", i + 1), xml.into_bytes()));
        let mut list = String::new();
        for (id, bytes) in &slide.pictures {
            let at = media.iter().position(|(_, b)| b == bytes).unwrap_or(media.len());
            if at == media.len() {
                media.push((format!("image{}.bin", at + 1), bytes.clone()));
            }
            list.push_str(&rel(id, "image", &format!("../media/image{}.bin", at + 1)));
        }
        entries.push((format!("ppt/slides/_rels/slide{}.xml.rels", i + 1), rels(list).into_bytes()));
    }
    entries.extend(media.into_iter().map(|(name, bytes)| (format!("ppt/media/{name}"), bytes)));
    zip(&entries)
}

/// A page of the stand-in: its pictures with their places from the top left, and more content.
struct PageOf {
    size: (f64, f64),
    pictures: Vec<(Pixels, [f64; 4])>,
}

fn image_stream(p: &Pixels) -> Stream {
    let mut d = Dict::new();
    for (key, value) in [("Type", "XObject"), ("Subtype", "Image"), ("ColorSpace", if p.components == 1 { "DeviceGray" } else { "DeviceRGB" })] {
        d.set(key.as_bytes().to_vec(), Object::name(value));
    }
    for (key, value) in [("Width", p.width), ("Height", p.height), ("BitsPerComponent", 8)] {
        d.set(key.as_bytes().to_vec(), Object::Int(i64::from(value)));
    }
    Stream::flate(d, &p.data)
}

/// The stand-in for PowerPoint's PDF: each page with its pictures, a line of text in an embedded
/// font, and a drawing in a form.
fn native_doc(pages: &[PageOf]) -> Document {
    let mut doc = crate::blank(pages[0].size.0, pages[0].size.1, pages.len()).unwrap();
    let mut file = Dict::new();
    file.set(b"Length1".to_vec(), Object::Int(9));
    let file = doc.add(Object::Stream(Stream::flate(file, b"font file")));
    let mut descriptor = Dict::new();
    descriptor.set(b"FontFile2".to_vec(), Object::Ref(file));
    let descriptor = doc.add(descriptor);
    let mut font = Dict::new();
    font.set(b"Type".to_vec(), Object::name("Font"));
    font.set(b"BaseFont".to_vec(), Object::name("ABCDEF+Songti"));
    font.set(b"FontDescriptor".to_vec(), Object::Ref(descriptor));
    let font = doc.add(font);
    for (made, page) in halopdf_model::pages(&doc).into_iter().zip(pages) {
        let mut objects = Dict::new();
        let mut content = b"q 0.5 0 0 0.5 10 10 cm /Fm0 Do Q\nBT /F1 12 Tf (Slide) Tj ET\n".to_vec();
        for (i, (picture, [x, y, w, h])) in page.pictures.iter().enumerate() {
            let image = doc.add(Object::Stream(image_stream(picture)));
            objects.set(format!("Im{i}").into_bytes(), Object::Ref(image));
            content.extend(format!("q {w} 0 0 {h} {x} {} cm /Im{i} Do Q\n", page.size.1 - y - h).into_bytes());
        }
        let mut form = Dict::new();
        form.set(b"Subtype".to_vec(), Object::name("Form"));
        let form = doc.add(Object::Stream(Stream::flate(form, b"0 0 50 50 re f")));
        objects.set(b"Fm0".to_vec(), Object::Ref(form));
        let mut fonts = Dict::new();
        fonts.set(b"F1".to_vec(), Object::Ref(font));
        let mut resources = Dict::new();
        resources.set(b"XObject".to_vec(), Object::Dict(objects));
        resources.set(b"Font".to_vec(), Object::Dict(fonts));
        let content = doc.add(Object::Stream(Stream::flate(Dict::new(), &content)));
        doc.update_dict(made.obj, |d| {
            d.set(b"Resources".to_vec(), Object::Dict(resources));
            d.set(b"Contents".to_vec(), Object::Ref(content));
        })
        .unwrap();
    }
    doc
}

fn bytes_of(doc: &Document) -> Arc<Vec<u8>> {
    Arc::new(write_full(doc, &SaveOptions::default()).unwrap())
}

fn native(pages: &[PageOf]) -> Arc<Vec<u8>> {
    bytes_of(&native_doc(pages))
}

/// Every picture in a PDF, whether a page uses it or not.
fn images_in(pdf: &[u8]) -> Vec<(ObjRef, Pixels, Option<Vec<u8>>)> {
    let doc = Document::open(Arc::new(pdf.to_vec())).unwrap();
    let mut budget = halopdf_cos::ImageBudget::new(&doc);
    doc.scan_objects()
        .filter_map(|(r, o)| match &*o {
            Object::Stream(s) if s.dict.name(b"Subtype") == Some(b"Image") => {
                Some((r, native_pixels(&doc, s, &mut budget).unwrap(), s.dict.name(b"Filter").map(<[u8]>::to_vec)))
            }
            _ => None,
        })
        .collect()
}

const SIZE: (u32, u32) = (6_400_800, 2_781_300);
const PAGE: (f64, f64) = (504.0, 219.0);
const PLACE: [f64; 4] = [20.0, 30.0, 200.0, 150.0];

/// One slide with one picture, and the PDF PowerPoint would make with it at a third of its size.
fn one(source: &Pixels, file: Vec<u8>) -> (Vec<u8>, Arc<Vec<u8>>) {
    let deck = pptx(SIZE, &[slide(vec![("rId1", file)], pic("rId1", PLACE, "", ""))]);
    let small = resized(source, source.width / 3, source.height / 3);
    (deck, native(&[PageOf { size: PAGE, pictures: vec![(small, PLACE)] }]))
}

fn run(deck: &[u8], pdf: &Arc<Vec<u8>>, mode: PictureMode) -> Restored {
    restore(deck, pdf, mode, GO_ON).unwrap()
}

#[test]
fn a_photo_comes_back_at_full_size_with_every_pixel_or_as_a_fine_jpeg() {
    let source = photo(600, 450, 1);
    let (deck, pdf) = one(&source, as_png(&source));
    let exact = run(&deck, &pdf, PictureMode::Lossless);
    assert_eq!(exact.pictures, Pictures { restored: 1, ..Pictures::default() });
    assert_eq!(exact.stored, [Stored::Lossless]);
    let [(_, pixels, filter)] = &images_in(&exact.pdf)[..] else { panic!("one picture, and the small one is gone") };
    assert!(*pixels == source && filter.as_deref() == Some(b"FlateDecode"));

    let compact = run(&deck, &pdf, PictureMode::Compact);
    assert_eq!(compact.stored, [Stored::Jpeg]);
    let [(_, pixels, filter)] = &images_in(&compact.pdf)[..] else { panic!("one picture") };
    assert_eq!((pixels.width, pixels.height, filter.as_deref()), (600, 450, Some(&b"DCTDecode"[..])));
    let worst = pixels.data.iter().zip(&source.data).map(|(a, b)| a.abs_diff(*b)).max();
    assert!(worst.is_some_and(|d| (1..24).contains(&d)), "a lossy copy, close to the source: {worst:?}");
    assert!(compact.pdf.len() < exact.pdf.len());
}

/// A form without `/Resources` that a form draws has the page's names too.
#[test]
fn a_picture_shown_by_a_name_a_form_borrows_comes_back() {
    let source = photo(600, 450, 1);
    let (deck, pdf) = one(&source, as_png(&source));
    let mut doc = Document::open(pdf).unwrap();
    let mut form = |resources: Option<(&str, ObjRef)>, content: &[u8]| {
        let mut dict = Dict::new();
        dict.set(b"Subtype".to_vec(), Object::name("Form"));
        if let Some((name, object)) = resources {
            let names = Dict::from_iter([(name.as_bytes().to_vec(), Object::Ref(object))]);
            dict.set(b"Resources".to_vec(), Object::Dict(Dict::from_iter([(b"XObject".to_vec(), Object::Dict(names))])));
        }
        doc.add(Object::Stream(Stream::flate(dict, content)))
    };
    let inner = form(None, b"q 200 0 0 150 20 39 cm /Im0 Do Q");
    let outer = form(Some(("Inner", inner)), b"/Inner Do");
    let page = halopdf_model::pages(&doc).remove(0);
    let mut resources = doc.dict(page.dict.get(b"Resources").unwrap()).unwrap();
    let mut objects = doc.dict(resources.get(b"XObject").unwrap()).unwrap();
    objects.set(b"Outer".to_vec(), Object::Ref(outer));
    resources.set(b"XObject".to_vec(), Object::Dict(objects));
    let content = doc.add(Object::Stream(Stream::flate(Dict::new(), b"/Outer Do")));
    doc.update_dict(page.obj, |d| {
        d.set(b"Resources".to_vec(), Object::Dict(resources));
        d.set(b"Contents".to_vec(), Object::Ref(content));
    })
    .unwrap();
    let made = run(&deck, &bytes_of(&doc), PictureMode::Lossless);
    assert_eq!(made.pictures, Pictures { restored: 1, ..Pictures::default() });
}

/// The JPEG of the presentation goes in as it is, in both modes: compressing it again would lose
/// quality for nothing. The camera's notes, with the place the photo was taken, stay out.
#[test]
fn a_jpeg_goes_in_unchanged_but_for_the_cameras_notes() {
    let source = photo(600, 450, 2);
    let file = as_jpeg(&source, 85, &[(0xE1, b"Exif\0\0GPS 31.2N 121.5E".to_vec())]);
    let mut trailing = file.clone();
    trailing.extend_from_slice(b"a second picture GPS");
    let (deck, pdf) = one(&source, trailing);
    for mode in [PictureMode::Compact, PictureMode::Lossless] {
        let made = run(&deck, &pdf, mode);
        assert_eq!(made.stored, [Stored::Original], "{mode:?}");
        let decoded = halopdf_jpeg::decode(&file, &halopdf_jpeg::Limits::default(), None).unwrap();
        let [(_, pixels, _)] = &images_in(&made.pdf)[..] else { panic!("one picture") };
        assert!(halopdf_jpeg::Samples::U8(pixels.data.clone()) == decoded.samples);
        assert!(!made.pdf.windows(3).any(|w| w == b"GPS"), "no notes, and nothing after the end of the picture");
        assert!(made.pdf.len() < file.len() + 4000);
    }
}

#[test]
fn a_chart_of_few_colours_stays_exact_in_compact_mode() {
    let chart = rgb(600, 450, |x, y| if y > 100 && (x / 60) % 2 == 0 { [68, 114, 196] } else { [255, 255, 255] });
    let (deck, pdf) = one(&chart, as_png(&chart));
    let made = run(&deck, &pdf, PictureMode::Compact);
    assert_eq!(made.stored, [Stored::Lossless]);
    assert!(images_in(&made.pdf)[0].1 == chart);
}

#[test]
fn a_grey_picture_drawn_in_colour_stays_a_colour_picture() {
    let grey: Vec<u8> = (0..300 * 200u32).map(|i| ((i % 300) / 2 + i / 300 / 2) as u8).collect();
    let as_rgb = Pixels { width: 300, height: 200, components: 3, data: grey.iter().flat_map(|v| [*v; 3]).collect() };
    let (deck, pdf) = one(&as_rgb, png(ChannelLayout::Gray, 300, 200, grey));
    let made = run(&deck, &pdf, PictureMode::Lossless);
    assert!(images_in(&made.pdf)[0].1 == as_rgb);
}

#[test]
fn pages_get_the_exact_size_of_a_slide() {
    let source = photo(300, 225, 3);
    let deck = pptx((6_395_720, 2_776_220), &[slide(vec![("rId1", as_png(&source))], pic("rId1", PLACE, "", ""))]);
    let pdf = native(&[PageOf { size: PAGE, pictures: vec![(resized(&source, 100, 75), PLACE)] }]);
    let made = run(&deck, &pdf, PictureMode::Compact);
    let doc = Document::open(Arc::new(made.pdf)).unwrap();
    let page = &halopdf_model::pages(&doc)[0];
    let sides: Vec<f64> = page.dict.get(b"MediaBox").unwrap().as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    // The slide's top left corner is the page's: what was rounded up goes from the right and below.
    for (side, exact) in sides.iter().zip([0.0, 219.0 - 218.6, 503.6, 219.0]) {
        assert!((side - exact).abs() < 1e-6, "{sides:?}");
    }
}

/// The drawing commands of the pages and their forms, and the fonts, are PowerPoint's.
#[test]
fn everything_but_the_pictures_is_as_powerpoint_drew_it() {
    let source = photo(600, 450, 4);
    let (deck, pdf) = one(&source, as_png(&source));
    let made = run(&deck, &pdf, PictureMode::Compact);
    let streams = |bytes: &[u8]| {
        let doc = Document::open(Arc::new(bytes.to_vec())).unwrap();
        let mut found: Vec<Vec<u8>> = doc
            .scan_objects()
            .filter_map(|(_, o)| match &*o {
                Object::Stream(s) if s.dict.name(b"Subtype") != Some(b"Image") && s.dict.name(b"Type").is_none() => s.decoded().ok(),
                _ => None,
            })
            .collect();
        found.sort();
        found
    };
    assert_eq!(streams(&pdf), streams(&made.pdf));
    assert_eq!(streams(&pdf).iter().filter(|s| ops(s).any(|op| op.is("Tj"))).count(), 1);
}

/// One picture on two slides, at two sizes, is stored once.
#[test]
fn a_picture_used_again_is_stored_once() {
    let source = photo(600, 450, 5);
    let file = as_png(&source);
    let slides =
        [slide(vec![("rId1", file.clone())], pic("rId1", PLACE, "", "")), slide(vec![("rId7", file)], pic("rId7", [0.0, 0.0, 100.0, 75.0], "", ""))];
    let pdf = native(&[
        PageOf { size: PAGE, pictures: vec![(resized(&source, 300, 225), PLACE)] },
        PageOf { size: PAGE, pictures: vec![(resized(&source, 100, 75), [0.0, 0.0, 100.0, 75.0])] },
    ]);
    let made = run(&pptx(SIZE, &slides), &pdf, PictureMode::Lossless);
    assert_eq!((made.pictures.restored, made.stored.len()), (1, 2), "one picture, in two places");
    assert_eq!(images_in(&made.pdf).len(), 1);
}

#[test]
fn hidden_slides_that_were_left_out_dont_shift_the_others() {
    let (a, b) = (photo(600, 450, 6), photo(600, 450, 7));
    let mut slides = [slide(vec![("rId1", as_png(&a))], pic("rId1", PLACE, "", "")), slide(vec![("rId1", as_png(&b))], pic("rId1", PLACE, "", ""))];
    slides[0].hidden = true;
    let deck = pptx(SIZE, &slides);
    let page = |p: &Pixels| PageOf { size: PAGE, pictures: vec![(resized(p, 200, 150), PLACE)] };
    let left_out = run(&deck, &native(&[page(&b)]), PictureMode::Lossless);
    assert!(images_in(&left_out.pdf)[0].1 == b);
    let shown = run(&deck, &native(&[page(&a), page(&b)]), PictureMode::Lossless);
    assert_eq!(shown.pictures.restored, 2);
    let wrong = restore(&deck, &native(&[page(&a), page(&a), page(&b)]), PictureMode::Lossless, GO_ON);
    assert!(wrong.unwrap_err().contains("3 pages"));
}

/// Why each picture that isn't put back isn't, and that it is as PowerPoint drew it.
#[test]
fn pictures_that_cant_be_put_back_beyond_doubt_are_left_and_named() {
    let source = photo(600, 450, 8);
    let file = as_png(&source);
    let kept = |deck: &[u8], drawn: &Pixels| {
        let pdf = native(&[PageOf { size: PAGE, pictures: vec![(drawn.clone(), PLACE)] }]);
        let made = run(deck, &pdf, PictureMode::Lossless);
        assert!(made.pictures.restored == 0 && images_in(&made.pdf)[0].1 == *drawn);
        made.pictures.kept.into_iter().map(|k| (k.slide, k.name, k.why)).collect::<Vec<_>>()
    };
    let deck_of = |file: Vec<u8>, effects: &str, crop: &str| pptx(SIZE, &[slide(vec![("rId1", file)], pic("rId1", PLACE, effects, crop))]);
    let small = resized(&source, 200, 150);
    let name = || "image1.bin".to_owned();

    // Cropped: the PDF has the part that shows, which looks like the whole when the crop is slight.
    let part = rgb(588, 441, |x, y| std::array::from_fn(|c| source.data[(((y + 4) * 600 + x + 6) * 3) as usize + c]));
    let slight = deck_of(file.clone(), "", r#"<a:srcRect l="1000" t="1000" r="1000" b="1000"/>"#);
    assert_eq!(kept(&slight, &resized(&part, 196, 147)), [(1, name(), WhyKept::Cropped)]);
    // Recoloured, though it looks the same here.
    let faded = deck_of(file.clone(), r#"<a:lum bright="1000"/>"#, "");
    assert_eq!(kept(&faded, &small), [(1, name(), WhyKept::Effects)]);
    // The PDF's is larger than the source.
    let tiny = deck_of(as_png(&resized(&source, 120, 90)), "", "");
    assert_eq!(kept(&tiny, &small), [(1, name(), WhyKept::Smaller)]);
    // Another picture altogether.
    assert_eq!(kept(&deck_of(file.clone(), "", ""), &photo(200, 150, 1)), [(1, name(), WhyKept::NotFound)]);
    // See-through.
    let clear = png(ChannelLayout::Rgba, 2, 1, vec![9, 9, 9, 255, 9, 9, 9, 254]);
    assert_eq!(kept(&deck_of(clear, "", ""), &small), [(1, name(), WhyKept::Transparent)]);
    // A linked picture isn't in the file.
    let linked = pptx(
        SIZE,
        &[slide(
            vec![],
            r#"<p:pic><p:nvPicPr><p:cNvPr id="4" name="Logo"/></p:nvPicPr><p:blipFill><a:blip r:link="rId9"/></p:blipFill></p:pic>"#.into(),
        )],
    );
    assert_eq!(kept(&linked, &small), [(1, "Logo".to_owned(), WhyKept::Linked)]);
    // A vector drawing is one in the PDF too: nothing to say.
    assert_eq!(kept(&deck_of(b"<svg/>".to_vec(), "", ""), &small), []);
}

/// A soft mask that hides nothing is no reason to leave a picture; one that does is.
#[test]
fn a_picture_with_a_mask_is_put_back_only_when_all_of_it_shows() {
    let source = photo(300, 225, 15);
    let deck = pptx(SIZE, &[slide(vec![("rId1", as_png(&source))], pic("rId1", PLACE, "", ""))]);
    for (shown, odd, upside_down, restored) in [(255, 255, false, 1), (255, 254, false, 0), (0, 0, true, 1), (0, 255, true, 0), (0, 0, false, 0)] {
        let mut doc = native_doc(&[PageOf { size: PAGE, pictures: vec![(resized(&source, 100, 75), PLACE)] }]);
        let mut mask = Pixels { width: 100, height: 75, components: 1, data: vec![shown; 7500] };
        mask.data[40] = odd;
        let mut mask = image_stream(&mask);
        if upside_down {
            mask.dict.set(b"Decode".to_vec(), Object::Array(vec![Object::Int(1), Object::Int(0)]));
        }
        let mask = doc.add(Object::Stream(mask));
        let is_picture = |o: &Object| o.as_dict().is_some_and(|d| d.int(b"Width") == Some(100) && d.name(b"ColorSpace") == Some(b"DeviceRGB"));
        let (image, _) = doc.scan_objects().find(|(_, o)| is_picture(o)).unwrap();
        doc.update_dict(image, |d| d.set(b"SMask".to_vec(), Object::Ref(mask))).unwrap();
        let made = run(&deck, &bytes_of(&doc), PictureMode::Lossless);
        assert_eq!(made.pictures.restored, restored, "{shown} {odd} {upside_down}");
    }
}

/// Some writers list every picture of the document in the resources of each page, and store them as
/// JPEG: where a picture is drawn is what counts.
#[test]
fn a_picture_belongs_to_the_slides_that_draw_it() {
    let (a, b) = (photo(600, 450, 16), photo(600, 450, 17));
    let slides = [slide(vec![("rId1", as_png(&a))], pic("rId1", PLACE, "", "")), slide(vec![("rId1", as_png(&b))], pic("rId1", PLACE, "", ""))];
    let mut doc = native_doc(&[&a, &b].map(|p| PageOf { size: PAGE, pictures: vec![(resized(p, 200, 150), PLACE)] }));
    let pages = halopdf_model::pages(&doc);
    let objects = |doc: &Document, at: usize| {
        let resources = doc.dict(pages[at].dict.get(b"Resources").unwrap()).unwrap();
        doc.dict(resources.get(b"XObject").unwrap()).unwrap()
    };
    // Both pages list both, and draw their own; the pictures are JPEGs.
    let mut all = objects(&doc, 0);
    all.set(b"Im1".to_vec(), objects(&doc, 1).get(b"Im0").unwrap().clone());
    for (page, name) in pages.iter().zip(["Im0", "Im1"]) {
        let mut resources = doc.dict(page.dict.get(b"Resources").unwrap()).unwrap();
        resources.set(b"XObject".to_vec(), Object::Dict(all.clone()));
        let commands = doc.add(Object::Stream(Stream::flate(Dict::new(), format!("q 200 0 0 150 20 39 cm /{name} Do Q").as_bytes())));
        doc.update_dict(page.obj, |d| {
            d.set(b"Resources".to_vec(), Object::Dict(resources));
            d.set(b"Contents".to_vec(), Object::Ref(commands));
        })
        .unwrap();
    }
    for (name, picture) in [("Im0", &a), ("Im1", &b)] {
        let small = resized(picture, 200, 150);
        let mut stream = image_stream(&small);
        stream = Stream::from_raw(stream.dict, as_jpeg(&small, 90, &[]));
        stream.dict.set(b"Filter".to_vec(), Object::name("DCTDecode"));
        doc.set(all.reference(name.as_bytes()).unwrap(), Object::Stream(stream));
    }
    let made = run(&pptx(SIZE, &slides), &bytes_of(&doc), PictureMode::Lossless);
    assert_eq!(made.pictures, Pictures { restored: 2, ..Pictures::default() });
}

/// Two pictures that look alike are told apart by their places, or not at all.
#[test]
fn pictures_that_look_alike_are_not_guessed() {
    let one = photo(600, 450, 9);
    let mut other = one.clone();
    other.data[0] ^= 1;
    let (left, right) = ([0.0, 0.0, 100.0, 75.0], [200.0, 0.0, 100.0, 75.0]);
    let small = resized(&one, 100, 75);
    let pictures = || vec![("rId1", as_png(&one)), ("rId2", as_png(&other))];
    let shapes = pic("rId1", left, "", "") + &pic("rId2", right, "", "");
    let pdf = native(&[PageOf { size: PAGE, pictures: vec![(small.clone(), left)] }]);
    let made = run(&pptx(SIZE, &[slide(pictures(), shapes)]), &pdf, PictureMode::Lossless);
    assert!(images_in(&made.pdf)[0].1 == one, "the one that lies there");
    // Both in the same place: no telling.
    let shapes = pic("rId1", left, "", "") + &pic("rId2", left, "", "");
    let made = run(&pptx(SIZE, &[slide(pictures(), shapes)]), &pdf, PictureMode::Lossless);
    assert_eq!((made.pictures.restored, made.pictures.kept.len()), (0, 2));
}

#[test]
fn a_match_needs_the_same_shape_and_look() {
    let flat = |c: [u8; 3]| rgb(100, 80, move |_, _| c).thumbnail(None);
    let boxes = |c: [u8; 3], w: u32| rgb(w, 100, move |x, y| if (15..75).contains(&x) && y > 25 { [255; 3] } else { c });
    let (red, blue) = (boxes([255, 0, 0], 160), boxes([0, 0, 255], 160));
    let (r, b) = (red.thumbnail(None), blue.thumbnail(None));
    let small = resized(&red, 80, 50).thumbnail(None);
    assert_eq!(same_picture(&small, [(Some(1), &r), (Some(2), &b)].into_iter()).map(|m| m.0), Some(1));
    assert_eq!(same_picture(&r, [(Some(1), &r), (Some(2), &r)].into_iter()), None, "two that fit");
    let half = boxes([255, 0, 0], 80).thumbnail(None);
    assert_eq!(same_picture(&half, [(Some(1), &r)].into_iter()), None, "another shape");
    assert_eq!(same_picture(&r, [(None, &r), (Some(2), &b)].into_iter()), None, "the best fit must not be used");

    let (red, blue) = (flat([255, 0, 0]), flat([0, 0, 255]));
    let place = [10.0, 20.0, 50.0, 40.0];
    assert_eq!(picture_in_place(&red, &[place], &[(1, place, &red)]).map(|m| m.0), Some(1));
    assert_eq!(picture_in_place(&red, &[place], &[(1, place, &red), (2, place, &red)]), None, "two in one place");
    assert_eq!(picture_in_place(&blue, &[place], &[(1, place, &red)]), None, "looks different");
    assert_eq!(picture_in_place(&red, &[[0.0, 0.0, 50.0, 40.0]], &[(1, place, &red)]), None, "somewhere else");
    assert_eq!(picture_in_place(&red, &[], &[(1, place, &red)]), None, "drawn nowhere");
}

/// A change to what PowerPoint drew is noticed, wherever it is.
#[test]
fn the_check_finds_every_change() {
    let source = photo(90, 60, 10);
    let doc = native_doc(&[PageOf { size: PAGE, pictures: vec![(source.clone(), PLACE)] }]);
    let boxes = [[0.0, 0.0, PAGE.0, PAGE.1]];
    let found = |changed: &Document, replaced: &HashMapOf| check(&doc, &bytes_of(changed), replaced, &boxes);
    type HashMapOf = std::collections::HashMap<ObjRef, Replaced>;
    let none = HashMapOf::new();
    assert_eq!(found(&doc, &none), Ok(()));

    let edit = |wanted: &dyn Fn(&Object) -> bool, change: &dyn Fn(&mut Object)| {
        let mut other = doc.clone();
        let (reference, object) = doc.scan_objects().find(|(_, o)| wanted(o)).unwrap();
        let mut object = (*object).clone();
        change(&mut object);
        other.set(reference, object);
        other
    };
    let subtype = |o: &Object, name: &[u8]| o.as_dict().and_then(|d| d.name(b"Subtype")) == Some(name);
    let data = |o: &mut Object, new: &[u8]| {
        if let Object::Stream(s) = o {
            let mut dict = s.dict.clone();
            dict.remove(b"Filter");
            *s = Stream::flate(dict, new);
        }
    };
    let in_form = edit(&|o| subtype(o, b"Form"), &|o| data(o, b"0 0 50 51 re f"));
    assert!(found(&in_form, &none).is_err(), "a drawing inside a form");
    let on_page = edit(&|o| matches!(o, Object::Stream(s) if s.decoded().is_ok_and(|d| d.ends_with(b"Do Q\n"))), &|o| data(o, b"BT (Slide) Tj ET"));
    assert!(found(&on_page, &none).is_err(), "a page's drawing");
    let font_file = edit(&|o| o.as_dict().is_some_and(|d| d.contains(b"Length1")), &|o| data(o, b"font fil3"));
    assert!(found(&font_file, &none).is_err(), "an embedded font");
    let no_font = edit(&|o| o.as_dict().is_some_and(|d| d.contains(b"FontFile2")), &|o| {
        o.as_dict_mut().unwrap().remove(b"FontFile2");
    });
    assert!(found(&no_font, &none).is_err(), "a font no longer embedded");
    let picture = edit(&|o| subtype(o, b"Image"), &|o| *o = Object::Stream(image_stream(&photo(90, 60, 11))));
    assert!(found(&picture, &none).is_err(), "a picture that wasn't to change");

    let (reference, _) = doc.scan_objects().find(|(_, o)| subtype(o, b"Image")).unwrap();
    let meant = |p: &Pixels| HashMapOf::from([(reference, Replaced { digest: p.digest(), size: (p.width, p.height) })]);
    assert_eq!(found(&picture, &meant(&photo(90, 60, 11))), Ok(()));
    assert!(found(&picture, &meant(&source)).is_err(), "a picture that isn't its source");
    assert!(check(&doc, &bytes_of(&doc), &none, &[[0.0, 0.0, 100.0, 100.0]]).is_err(), "the size of a page");
}

fn convert(deck: &[u8], pdf: &Arc<Vec<u8>>, name: &str, cancelled: &dyn Fn() -> bool) -> Result<Converted, OfficeProblem> {
    let request = Request { name, bytes: deck, path: None, engine: Engine::Automatic, pictures: PictureMode::Compact };
    with_microsoft(Program::PowerPoint, &request, Follow { step: &|_| {}, cancelled }, &|_, _| Ok(pdf.to_vec()))
}

/// PowerPoint's PDF is good without the pictures: what can't be checked doesn't lose it.
#[test]
fn when_the_pictures_cant_be_checked_the_pdf_stays_as_powerpoint_made_it() {
    let source = photo(300, 225, 12);
    let (deck, _) = one(&source, as_png(&source));
    let pdf = native(&[PageOf { size: (400.0, 300.0), pictures: vec![(resized(&source, 100, 75), PLACE)] }]);
    let made = convert(&deck, &pdf, "talk.pptx", GO_ON).unwrap();
    assert!(made.pdf == *pdf && made.program == Program::PowerPoint);
    let pictures = made.pictures.unwrap();
    assert!(pictures.restored == 0 && pictures.unchecked.is_some_and(|why| why.contains("size")));
    // An old presentation has no package to read the pictures from.
    let old = convert(&[OLE, b"slides"].concat(), &pdf, "talk.ppt", GO_ON).unwrap();
    assert!(old.pdf == *pdf && old.pictures.is_none());
    assert_eq!(convert(&deck, &pdf, "talk.pptx", &|| true), Err(OfficeProblem::Cancelled));
}

/// Damaged and hostile packages are refused, quickly and without a panic.
#[test]
fn hostile_packages_are_refused() {
    let source = photo(90, 60, 13);
    let (deck, pdf) = one(&source, as_png(&source));
    for cut in [0, 4, 30, deck.len() / 2, deck.len() - 10] {
        assert!(restore(&deck[..cut], &pdf, PictureMode::Compact, GO_ON).is_err());
    }
    let with = |slide: String| {
        let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="slides/slide1.xml"/></Relationships>"#;
        let main =
            format!(r#"<p:presentation {NS}><p:sldIdLst><p:sldId r:id="rId1"/></p:sldIdLst><p:sldSz cx="6400800" cy="2781300"/></p:presentation>"#);
        zip(&[
            ("ppt/presentation.xml".into(), main.into_bytes()),
            ("ppt/_rels/presentation.xml.rels".into(), rels.as_bytes().to_vec()),
            ("ppt/slides/slide1.xml".into(), slide.into_bytes()),
        ])
    };
    assert!(restore(&with(format!("<p:sld {NS}/>")), &pdf, PictureMode::Compact, GO_ON).is_ok());
    let deep = format!("<p:sld {NS}>{}{}</p:sld>", "<p:grpSp>".repeat(100_000), "</p:grpSp>".repeat(100_000));
    assert!(restore(&with(deep), &pdf, PictureMode::Compact, GO_ON).is_err(), "nested without end");
    // A picture that says it is enormous, and one outside the package.
    let mut huge = as_png(&source);
    huge[16..24].copy_from_slice(&[0, 1, 0, 0, 0, 1, 0, 0]);
    let huge = pptx(SIZE, &[slide(vec![("rId1", huge)], pic("rId1", PLACE, "", ""))]);
    let kept = run(&huge, &pdf, PictureMode::Compact).pictures.kept;
    assert!(matches!(&kept[..], [KeptPicture { why: WhyKept::TooLarge | WhyKept::Unreadable, .. }]), "{kept:?}");
    let mut outside = Package::open(&deck).unwrap();
    assert!(outside.picture("../../etc/passwd").is_err());
}

#[test]
fn cancelling_stops_between_pictures() {
    let source = photo(300, 225, 14);
    let (deck, pdf) = one(&source, as_png(&source));
    assert_eq!(restore(&deck, &pdf, PictureMode::Compact, &|| true).map(|_| ()), Err("stopped".into()));
}

/// Macros don't reach the program, and a template or a show opens as a presentation.
#[test]
fn a_document_with_macros_is_opened_without_them() {
    let types = |main: &str| {
        format!(
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="bin" ContentType="application/vnd.ms-office.vbaProject"/><Override PartName="/ppt/presentation.xml" ContentType="{main}"/><Override PartName="/customUI/customUI.xml" ContentType="application/xml"/></Types>"#
        )
    };
    let rels =
        |inner: &str| format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{inner}</Relationships>"#);
    let main = "application/vnd.ms-powerpoint.presentation.macroEnabled.main+xml";
    let entries = |main: &str| {
        vec![
            ("[Content_Types].xml".to_owned(), types(main).into_bytes()),
            ("_rels/.rels".to_owned(), rels(r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/><Relationship Id="rId2" Type="http://schemas.microsoft.com/office/2006/relationships/ui/extensibility" Target="customUI/customUI.xml"/>"#).into_bytes()),
            ("ppt/presentation.xml".to_owned(), b"<p/>".to_vec()),
            ("ppt/_rels/presentation.xml.rels".to_owned(), rels(r#"<Relationship Id="rId1" Type="http://schemas.microsoft.com/office/2006/relationships/vbaProject" Target="vbaProject.bin"/>"#).into_bytes()),
            ("ppt/vbaProject.bin".to_owned(), b"Sub Auto_Open".to_vec()),
            ("customUI/customUI.xml".to_owned(), b"<customUI onLoad='Run'/>".to_vec()),
        ]
    };
    let plain = plain_copy(&zip(&entries(main))).unwrap().unwrap();
    let mut read = halopdf_zip::Archive::open(&plain, halopdf_zip::Limits { max_entries: 100, max_total_bytes: 1 << 20 }).unwrap();
    let names: Vec<String> = read.names().map(|n| n.into_owned()).collect();
    assert_eq!(names, ["[Content_Types].xml", "_rels/.rels", "ppt/presentation.xml", "ppt/_rels/presentation.xml.rels"]);
    let text = |bytes: Option<Vec<u8>>| String::from_utf8(bytes.unwrap()).unwrap();
    let list = text(read.read("[Content_Types].xml", 1 << 16).unwrap());
    assert!(list.contains("presentationml.presentation.main+xml") && !list.contains("macroEnabled") && !list.contains("customUI"), "{list}");
    assert!(text(read.read("_rels/.rels", 1 << 16).unwrap()).contains("officeDocument\""));
    assert!(!text(read.read("ppt/_rels/presentation.xml.rels", 1 << 16).unwrap()).contains("vba"));
    assert_eq!(plain_copy(&plain), Ok(None), "a plain one is left as it is");
    for kind in ["slideshow", "template"] {
        let main = format!("application/vnd.openxmlformats-officedocument.presentationml.{kind}.main+xml");
        assert!(plain_copy(&zip(&entries(&main)[..3])).unwrap().is_some(), "{kind}");
    }
}

#[test]
fn a_document_that_needs_a_password_is_known_by_its_streams() {
    let wide = |s: &str| s.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    let locked = [OLE, &[0; 64], &wide("EncryptedPackage")].concat();
    assert!(needs_password(&locked));
    assert!(!needs_password(&[OLE, &[0; 64], &wide("PowerPoint Document")].concat()));
    assert!(!needs_password(b"PK\x03\x04"));
    let request = Request { name: "talk.pptx", bytes: &locked, path: None, engine: Engine::Automatic, pictures: PictureMode::Compact };
    assert_eq!(convert_office(&request, Follow { step: &|_| {}, cancelled: GO_ON }), Err(OfficeProblem::Password));
}
