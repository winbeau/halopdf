//! Pictures and seals on pages: how large they are, that they are where they were put once saved and opened again, that a seal
//! over the edges of pages is whole when its strips meet, and that what is blacked out is gone from the file.

use std::sync::Arc;

use halopdf_cos::{Object, Stream};
use halopdf_engine::cutout::Picture;
use halopdf_engine::seal::{Across, MM, Mark, Side, Spot, png_of, stamp_pages, upright_box};
use halopdf_engine::{DocId, Edit, ImageEdit, MarkFile, Session, StampShape, optimize, rect_quad};
use halopdf_image_codecs::{ChannelLayout, EncodeOptions, Format, Image};

use crate::support::pdf;

/// Pages of the given sizes and turns, all white.
fn pages(of: &[(u32, u32, u32)]) -> Vec<u8> {
    let kids: String = (0..of.len()).map(|i| format!("{} 0 R ", i + 3)).collect();
    let mut bodies =
        vec![b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(), format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", of.len()).into_bytes()];
    bodies.extend(of.iter().map(|(w, h, turn)| format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Rotate {turn} >>").into_bytes()));
    pdf::build(&bodies, "")
}

fn open(bytes: Vec<u8>) -> (Session, DocId) {
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let id = s.open("pages.pdf", None, Arc::new(bytes), None).unwrap();
    (s, id)
}

fn reopen(s: &Session, id: DocId) -> (Session, DocId) {
    let saved = s.save_bytes(id).unwrap();
    let mut again = Session::new();
    let id = again.open("saved.pdf", None, saved, None).unwrap();
    (again, id)
}

/// A seal: a ring in two reds with a bar in it that only its left half has, clear between.
fn seal() -> Picture {
    let side = 210u32;
    let rgba = (0..side * side).flat_map(|i| {
        let (x, y) = (f64::from(i % side) + 0.5 - 105.0, f64::from(i / side) + 0.5 - 105.0);
        let far = x.hypot(y);
        let ring = (104.6 - far).clamp(0.0, 1.0) * (far - 90.0).clamp(0.0, 1.0);
        let bar = f64::from(u8::from(x < 0.0 && x > -70.0 && y.abs() < 12.0));
        [if y < 0.0 { 215 } else { 180 }, 25, 35, (ring.max(bar) * 255.0).round() as u8]
    });
    Picture::new(side, side, rgba.collect()).unwrap()
}

fn file_of(picture: &Picture) -> MarkFile {
    MarkFile { name: "seal.png".into(), bytes: Arc::new(png_of(picture).unwrap()), page: 0 }
}

/// Page `page` at `scale` pixels a point: its width and its RGBA.
fn drawn(s: &Session, id: DocId, page: usize, scale: f32) -> (usize, Vec<[u8; 4]>) {
    let out = halopdf_render::PageRenderer::new(s.get(id).unwrap().bytes.clone(), Default::default()).render(halopdf_render::RenderRequest {
        page,
        scale,
        ..Default::default()
    });
    assert!(out.error.is_none(), "{:?}", out.error);
    (out.width as usize, out.rgba.as_chunks::<4>().0.to_vec())
}

/// The box of what isn't white, in points from the top left corner.
fn inked(s: &Session, id: DocId, page: usize) -> [f64; 4] {
    let scale = 4.0;
    let (w, px) = drawn(s, id, page, scale);
    let marks = px.iter().enumerate().filter(|(_, p)| p[1] < 200).map(|(i, _)| (i % w, i / w));
    let (x0, y0, x1, y1) = marks.fold((usize::MAX, usize::MAX, 0, 0), |(a, b, c, d), (x, y)| (a.min(x), b.min(y), c.max(x + 1), d.max(y + 1)));
    [x0, y0, x1, y1].map(|v| v as f64 / f64::from(scale))
}

#[track_caller]
fn assert_near(got: [f64; 4], right: [f64; 4], off: f64) {
    assert!(got.iter().zip(right).all(|(a, b)| (a - b).abs() <= off), "{got:?}, not {right:?}");
}

/// The pictures of the document that a page or a stamp can draw, soft masks aside.
fn images(s: &Session, id: DocId) -> Vec<Stream> {
    let doc = halopdf_cos::Document::open(s.save_bytes(id).unwrap()).unwrap();
    let masks: Vec<_> = doc
        .scan_objects()
        .filter_map(|(_, o)| match &*o {
            Object::Stream(s) => s.dict.reference(b"SMask"),
            _ => None,
        })
        .collect();
    doc.scan_objects()
        .filter(|(r, _)| !masks.contains(r))
        .filter_map(|(_, o)| match &*o {
            Object::Stream(s) if s.dict.name(b"Subtype") == Some(b"Image") => Some(s.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_seal_is_as_large_as_it_is_on_pages_of_any_turn() {
    let (mut s, id) = open(pages(&[(595, 842, 0), (595, 842, 90), (842, 595, 180), (595, 842, 270)]));
    let (seal, size) = (seal(), (42.0 * MM, 42.0 * MM));
    let file = file_of(&seal);
    let info = s.get(id).unwrap().info.clone();
    // 100 points in from the right and up from the bottom.
    let first = &info.pages[0];
    let spot = Spot::of(first, [f64::from(first.width) - 100.0, f64::from(first.height) - 100.0]);
    let mark = Mark { name: "Company", file: &file, author: "Ada", ink: true };
    s.apply(id, stamp_pages(&info, &[0, 1, 2, 3], spot, size, mark).unwrap()).unwrap();
    assert_eq!(s.get(id).unwrap().can_undo(), Some("Add stamp"));
    assert_eq!(images(&s, id).len(), 1, "the picture is stored once");
    // Stamped again it is still there once.
    s.apply(id, stamp_pages(&info, &[1], Spot::of(&info.pages[1], [120.0, 120.0]), size, mark).unwrap()).unwrap();
    assert_eq!(images(&s, id).len(), 1);
    s.undo(id).unwrap();
    let (again, saved) = reopen(&s, id);
    for (page, p) in info.pages.iter().enumerate() {
        let (cx, cy, half) = (f64::from(p.width) - 100.0, f64::from(p.height) - 100.0, 21.0 * MM);
        assert_near(inked(&again, saved, page), [cx - half, cy - half, cx + half, cy + half], 0.6);
        // Upright: the bar is on the left of the middle.
        let (w, px) = drawn(&again, saved, page, 2.0);
        let red = |x: f64, y: f64| px[(y * 2.0) as usize * w + (x * 2.0) as usize][1] < 90;
        assert!(red(cx - 25.0, cy) && !red(cx + 25.0, cy) && !red(cx, cy - 25.0), "page {page} shows the seal upright");
    }
    s.undo(id).unwrap();
    assert!(s.get(id).unwrap().info.annotations.is_empty(), "one step takes them all away");
}

#[test]
fn a_seal_turns_and_grows_and_stays_so_when_saved() {
    let (mut s, id) = open(pages(&[(400, 400, 90)]));
    let seal = seal();
    let info = s.get(id).unwrap().info.clone();
    let place = upright_box(&info.pages[0], [200.0, 200.0], (100.0, 100.0));
    s.apply(id, Edit::StampPages { places: vec![(0, place)], name: "S".into(), file: file_of(&seal), author: "A".into(), ink: true }).unwrap();
    let shape = s.get(id).unwrap().stamp_shape(0, 0).unwrap();
    assert!((shape.width - 100.0).abs() < 0.01 && (shape.turn - 90.0).abs() < 0.01, "{shape:?}");
    // A quarter turn counterclockwise and half as large: the bar goes below the middle.
    s.apply(id, Edit::ShapeStamp { page: 0, index: 0, shape: StampShape { width: 50.0, height: 50.0, turn: shape.turn + 90.0 } }).unwrap();
    let (again, saved) = reopen(&s, id);
    assert_near(inked(&again, saved, 0), [175.0, 175.0, 225.0, 225.0], 0.6);
    let (w, px) = drawn(&again, saved, 0, 2.0);
    let red = |x: usize, y: usize| px[y * 2 * w + x * 2][1] < 90;
    assert!(red(200, 212) && !red(200, 188) && !red(188, 200), "turned a quarter counterclockwise as displayed");
}

/// A red square with a hole in the middle.
fn square() -> Picture {
    let square = (0..100u32 * 100).flat_map(|i| [200, 20, 30, if (40..60).contains(&(i % 100)) { 0 } else { 255 }]).collect();
    Picture::new(100, 100, square).unwrap()
}

/// A page with a black bar that, as displayed, runs through its middle.
fn barred(turn: u32) -> Vec<u8> {
    let bodies = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Rotate {turn} /Contents 4 0 R >>").into_bytes(),
        pdf::stream("", if turn == 90 { "0 g 95 0 10 200 re f" } else { "0 g 0 95 200 10 re f" }),
    ];
    pdf::build(&bodies, "")
}

/// The red and green of a [`barred`] page with a [`square`] in the middle: on the bar beside the hole, above the bar, in the
/// hole, and on paper.
fn look(s: &Session, id: DocId) -> [[u8; 2]; 4] {
    let (w, px) = drawn(s, id, 0, 1.0);
    [(70, 100), (70, 70), (100, 70), (30, 30)].map(|(x, y): (usize, usize)| [px[y * w + x][0], px[y * w + x][1]])
}

/// The seal and what it is stamped on both show.
const SHOWN_THROUGH: [[u8; 2]; 4] = [[0, 0], [200, 20], [255, 255], [255, 255]];

/// A certificate's signature with a seal as its picture lets the print show through too, and is valid. A picture with white
/// of its own, such as a logo, covers what is under it, and so does a seal that is set to.
#[test]
fn the_print_under_a_signature_shows_through_its_seal() {
    use halopdf_engine::sign;
    let p12 = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../sign/tests/data/ec-p256.p12")).unwrap();
    let digital_id = sign::pkcs12::open(&p12, "test").unwrap();
    let bare = sign::Appearance { name: false, date: false, reason: false, location: false, distinguished_name: false, labels: false };
    let mut logo = square().into_rgba();
    logo[..4 * 1500].fill(255);
    for turn in [0, 90] {
        for (picture, graphic_covers, on_the_bar) in
            [(square().into_rgba(), false, [0, 0]), (logo.clone(), false, [200, 20]), (square().into_rgba(), true, [200, 20])]
        {
            let mut s = Session::new().with_clock(|| 1_800_000_000);
            let id = s.open("pages.pdf", None, Arc::new(barred(turn)), None).unwrap();
            let rect = upright_box(&s.get(id).unwrap().info.pages[0], [100.0, 100.0], (112.0, 112.0));
            let graphic = Some(sign::Graphic::Image { width: 100, height: 100, rgba: Arc::new(picture) });
            let options = sign::SignOptions { page: 0, rect: Some(rect), graphic, graphic_covers, appearance: bare.clone(), ..Default::default() };
            let signed = s.sign(id, &digital_id, options).unwrap();
            let id = s.open("signed.pdf", None, signed, None).unwrap();
            let signature = &s.get(id).unwrap().signatures[0];
            assert_eq!((&signature.status, &signature.modification), (&sign::Status::Unknown, &sign::Modification::None), "{:?}", signature.details);
            let right = [on_the_bar, SHOWN_THROUGH[1], SHOWN_THROUGH[2], SHOWN_THROUGH[3]];
            assert_eq!(look(&s, id), right, "page turned by {turn}");
        }
    }
}

/// Real ink hides no print: a black bar under the seal stays black, whichever way the seal is stamped, turned, baked into the
/// page or partly blacked out. A seal that covers hides it.
#[test]
fn the_print_under_a_seal_shows_through_its_ink() {
    let (square, right) = (square(), SHOWN_THROUGH);
    for turn in [0, 90] {
        for ink in [true, false] {
            let (mut s, id) = open(barred(turn));
            let info = s.get(id).unwrap().info.clone();
            let place = upright_box(&info.pages[0], [100.0, 100.0], (100.0, 100.0));
            s.apply(id, Edit::StampPages { places: vec![(0, place)], name: "S".into(), file: file_of(&square), author: "A".into(), ink }).unwrap();
            if !ink {
                assert_eq!(look(&s, id)[0], [200, 20], "a seal that covers hides the bar");
                continue;
            }
            assert_eq!(look(&s, id), right, "stamped");
            // Turned half round it is drawn anew.
            let shape = s.get(id).unwrap().stamp_shape(0, 0).unwrap();
            s.apply(id, Edit::ShapeStamp { page: 0, index: 0, shape: StampShape { turn: shape.turn + 180.0, ..shape } }).unwrap();
            assert_eq!(look(&s, id), right, "turned");
            let (mut s, id) = reopen(&s, id);
            assert_eq!(look(&s, id), right, "saved and opened");
            s.apply(id, Edit::Flatten { comments: true, fields: false }).unwrap();
            assert!(s.get(id).unwrap().info.annotations.is_empty());
            assert_eq!(look(&s, id), right, "part of the page");
            // The right half blacked out, as displayed; the left half shows the bar still.
            let quad = rect_quad(upright_box(&info.pages[0], [135.0, 100.0], (50.0, 120.0)));
            let shape = halopdf_engine::Shape::Redact { quads: vec![quad], overlay: String::new(), look: Default::default() };
            let style = halopdf_engine::Style::default_for(&shape);
            let mark = halopdf_engine::NewAnnotation { page: 0, shape, style, contents: String::new(), author: String::new() };
            s.apply(id, Edit::AddAnnotation(mark)).unwrap();
            s.apply(id, Edit::ApplyRedactions { pages: None }).unwrap();
            assert_eq!(look(&s, id), right, "beside what is blacked out");
        }
    }
}

/// The strips of the pages laid side by side are the seal: first as the pictures in the file, pixel for pixel, then as the pages
/// show them.
#[test]
fn a_seal_over_page_edges_is_whole_when_the_pages_meet() {
    let seal = seal();
    for (side, per_seal, groups) in [(Side::Right, 20, 1), (Side::Left, 20, 1), (Side::Right, 3, 2)] {
        let (mut s, id) = open(pages(&[(300, 400, 0), (300, 400, 0), (400, 300, 90), (300, 400, 180), (300, 400, 0), (300, 400, 0)]));
        let info = s.get(id).unwrap().info.clone();
        let across = Across { pages: (0..6).collect(), side, down: 150.0, per_seal, size: (105.0, 105.0), ink: true };
        let strips = across.strips(&info, seal.width()).unwrap();
        s.apply(id, across.edit(&info, &seal, "Company", "Ada").unwrap()).unwrap();
        assert_eq!(s.get(id).unwrap().can_undo(), Some("Stamp over page edges"));
        let (again, saved) = reopen(&s, id);
        let doc = again.get(saved).unwrap();
        assert_eq!(doc.info.annotations.len(), 6);
        for group in 0..groups {
            let mut parts: Vec<_> = strips.iter().filter(|p| p.seal == group).collect();
            parts.sort_by_key(|p| p.part);
            // In the file.
            let columns: Vec<(u32, Vec<u8>)> = parts.iter().map(|p| strip_pixels(&again, saved, p.page)).collect();
            assert_eq!(columns.iter().map(|(w, _)| w).sum::<u32>(), seal.width(), "{side:?}: neither too much nor too little");
            let row = |(w, rgba): &(u32, Vec<u8>), y: usize| rgba[y * *w as usize * 4..(y + 1) * *w as usize * 4].to_vec();
            let joined: Vec<u8> = (0..seal.height() as usize).flat_map(|y| columns.iter().flat_map(|c| row(c, y)).collect::<Vec<_>>()).collect();
            let shown = |rgba: &[u8]| -> Vec<[u8; 4]> { rgba.as_chunks::<4>().0.iter().map(|p| if p[3] == 0 { [0; 4] } else { *p }).collect() };
            assert!(shown(&joined) == shown(seal.rgba()), "{side:?}: the strips of seal {group} are the seal, pixel for pixel");
            // On the pages, at 2 pixels of a page for each of the seal: 4 pixels a point.
            let mut whole = vec![[255u8; 3]; 420 * 420];
            let mut from = 0;
            for p in &parts {
                let (w, px) = drawn(&again, saved, p.page, 4.0);
                let wide = (p.columns.1 - p.columns.0) as usize * 2;
                let left = if side == Side::Right { w - wide } else { 0 };
                let top = (p.place[1] * 4.0).round() as usize;
                for y in 0..420 {
                    for x in 0..wide {
                        let [r, g, b, _] = px[(top + y) * w + left + x];
                        whole[y * 420 + from + x] = [r, g, b];
                    }
                }
                from += wide;
            }
            assert_eq!(from, 420);
            let mut worst = 0;
            for (i, c) in whole.iter().enumerate() {
                let p = &seal.rgba()[(i / 420 / 2 * 210 + i % 420 / 2) * 4..][..4];
                let over_white = |v: u8| (f64::from(v) * f64::from(p[3]) / 255.0 + 255.0 - f64::from(p[3])).round() as i32;
                worst = worst.max((0..3).map(|k| (i32::from(c[k]) - over_white(p[k])).abs()).max().unwrap_or(0));
            }
            assert!(worst <= 3, "{side:?}: the pages show the seal without a seam: off by {worst}");
        }
        s.undo(id).unwrap();
        assert!(s.get(id).unwrap().info.annotations.is_empty());
    }
}

/// The picture the only stamp of `page` draws, decoded with its transparency.
fn strip_pixels(s: &Session, id: DocId, page: usize) -> (u32, Vec<u8>) {
    let doc = halopdf_cos::Document::open(s.get(id).unwrap().bytes.clone()).unwrap();
    let picture = halopdf_annot::stamp_pictures(&doc);
    let pages = halopdf_annot::page_refs(&doc).unwrap();
    let annots = doc.get(pages[page]).as_dict().and_then(|d| d.get(b"Annots").cloned()).unwrap();
    let first = doc.resolve(&doc.resolve(&annots).as_array().unwrap()[0]).as_dict().unwrap().reference(b"PCPicture").unwrap();
    assert!(picture.contains(&first));
    let (_, png) = halopdf_create::image_file(&doc, first).unwrap();
    let image = halopdf_image_codecs::decode(&png).unwrap();
    (image.width(), image.to_rgba8())
}

fn photo(w: u32, h: u32) -> Vec<u8> {
    // The left half dark red, the right half blue, a white corner at the top left.
    let rgb = (0..w * h).flat_map(|i| {
        let (x, y) = (i % w, i / w);
        if x < w / 5 && y < h / 4 {
            [250, 250, 250]
        } else if x < w / 2 {
            [170, 30, 30]
        } else {
            [30, 40, 180]
        }
    });
    let image = Image::from_u8(w, h, ChannelLayout::Rgb, rgb.collect()).unwrap();
    halopdf_image_codecs::encode(&image, Format::Jpeg, &EncodeOptions::default()).unwrap()
}

fn held(jpeg: &[u8], orientation: u8) -> Vec<u8> {
    let mut exif = b"Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
    exif.extend_from_slice(&[orientation, 0, 0, 0, 0, 0, 0, 0]);
    let mut out = jpeg[..2].to_vec();
    out.extend_from_slice(&[0xff, 0xe1]);
    out.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(&exif);
    out.extend_from_slice(&jpeg[2..]);
    out
}

/// A photo is stored as it came, however the camera was held, and shown the way it was taken.
#[test]
fn a_photo_keeps_its_bytes_and_stands_upright() {
    let plain = photo(200, 120);
    for turn in [0, 90, 180, 270] {
        for orientation in 1..=8u8 {
            let taken = held(&plain, orientation);
            let (mut s, id) = open(pages(&[(600, 600, turn)]));
            s.apply(id, Edit::AddImage { page: 0, rect: None, name: "photo.jpg".into(), bytes: Arc::new(taken.clone()) }).unwrap();
            let stored = images(&s, id);
            assert_eq!(stored.len(), 1);
            assert!(stored[0].raw[..] == taken[..], "orientation {orientation}: not compressed again");
            let sideways = orientation > 4;
            let (w, h) = if sideways { (120.0, 200.0) } else { (200.0, 120.0) };
            let (left, top) = (300.0 - w / 2.0, 300.0 - h / 2.0);
            let (across, px) = drawn(&s, id, 0, 1.0);
            let at = |x: f64, y: f64| px[(top + y * h) as usize * across + (left + x * w) as usize];
            // Where the stored top left corner goes, and the stored right side.
            let (corner, right) = match orientation {
                1 => ((0.1, 0.1), (0.9, 0.5)),
                2 => ((0.9, 0.1), (0.1, 0.5)),
                3 => ((0.9, 0.9), (0.1, 0.5)),
                4 => ((0.1, 0.9), (0.9, 0.5)),
                5 => ((0.1, 0.1), (0.5, 0.9)),
                6 => ((0.9, 0.1), (0.5, 0.9)),
                7 => ((0.9, 0.9), (0.5, 0.1)),
                _ => ((0.1, 0.9), (0.5, 0.1)),
            };
            assert!(at(corner.0, corner.1)[1] > 200, "orientation {orientation} on a page turned {turn}: {:?}", at(corner.0, corner.1));
            assert!(at(right.0, right.1)[2] > 140, "orientation {orientation} on a page turned {turn}: {:?}", at(right.0, right.1));
        }
    }
}

/// A picture goes in as large as it is, never over half the page, where it was dropped, and never over the edge.
#[test]
fn a_picture_is_placed_at_its_size_and_at_most_half_the_page() {
    let (mut s, id) = open(pages(&[(600, 800, 0)]));
    let mut place = |bytes: Vec<u8>, rect: Option<[f64; 4]>| {
        s.apply(id, Edit::AddImage { page: 0, rect, name: "p".into(), bytes: Arc::new(bytes) }).unwrap();
        let got = s.get(id).unwrap().page_images(0)[0].rect;
        s.undo(id).unwrap();
        got
    };
    assert_near(place(photo(200, 120), None), [200.0, 340.0, 400.0, 460.0], 0.01);
    assert_near(place(photo(1200, 600), None), [150.0, 325.0, 450.0, 475.0], 0.01);
    assert_near(place(photo(200, 120), Some([450.0, 700.0, 450.0, 700.0])), [350.0, 640.0, 550.0, 760.0], 0.01);
    assert_near(place(photo(200, 120), Some([595.0, 5.0, 595.0, 5.0])), [400.0, 0.0, 600.0, 120.0], 0.01);
    assert_near(place(photo(200, 120), Some([10.0, 20.0, 90.0, 60.0])), [10.0, 20.0, 90.0, 60.0], 0.01);
    // The first page of a PDF, as it is drawn.
    let drawing = pdf::build(
        &[
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 200] /Rotate 90 /Contents 4 0 R >>".to_vec(),
            pdf::stream("", "0.1 0.2 0.9 rg 0 0 100 60 re f"),
        ],
        "",
    );
    assert_near(place(drawing.clone(), None), [200.0, 350.0, 400.0, 450.0], 0.01);
    s.apply(id, Edit::AddImage { page: 0, rect: None, name: "plan.pdf".into(), bytes: Arc::new(drawing) }).unwrap();
    let (w, px) = drawn(&s, id, 0, 1.0);
    // The bottom of the page, turned a quarter clockwise, is on the left.
    assert!(px[400 * w + 220][2] > 200 && px[400 * w + 220][0] < 60 && px[400 * w + 380] == [255; 4]);
}

#[test]
fn a_webp_picture_can_be_placed() {
    let image = Image::from_u8(40, 20, ChannelLayout::Rgba, [200u8, 30, 30, 128].repeat(800)).unwrap();
    let webp = halopdf_image_codecs::encode(&image, Format::WebP, &EncodeOptions::default()).unwrap();
    let (mut s, id) = open(pages(&[(200, 200, 0)]));
    s.apply(id, Edit::AddImage { page: 0, rect: None, name: "a.webp".into(), bytes: Arc::new(webp) }).unwrap();
    let (w, px) = drawn(&s, id, 0, 1.0);
    let [r, g, ..] = px[100 * w + 100];
    assert!((220..=235).contains(&r) && (135..=150).contains(&g), "half clear stays half clear: {r} {g}");
    let refused =
        s.apply(id, Edit::AddImage { page: 0, rect: None, name: "a.txt".into(), bytes: Arc::new(b"text".to_vec()) }).unwrap_err().to_string();
    assert!(refused.contains("PNG, JPEG"), "{refused}");
    assert!(halopdf_engine::ready_picture("a.txt", b"text".to_vec()).unwrap_err().contains("HEIC"));
}

#[cfg(target_os = "macos")]
#[test]
fn a_heic_photo_is_read_by_the_mac() {
    let folder = std::env::temp_dir().join(format!("halopdf-heic-test-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (jpeg, heic) = (folder.join("a.jpg"), folder.join("a.heic"));
    std::fs::write(&jpeg, held(&photo(200, 120), 6)).unwrap();
    let made = std::process::Command::new("/usr/bin/sips").args(["-s", "format", "heic"]).arg(&jpeg).arg("--out").arg(&heic).output().unwrap();
    assert!(made.status.success());
    let bytes = std::fs::read(&heic).unwrap();
    let ready = halopdf_engine::ready_picture("a.heic", bytes.clone()).unwrap();
    let read = halopdf_engine::seal::read_picture("a.heic", &bytes).unwrap();
    let _ = std::fs::remove_dir_all(&folder);
    assert!(ready.starts_with(&[0xff, 0xd8]));
    assert_eq!(halopdf_create::jpeg_exif_orientation(&ready), 6, "how the camera was held is kept");
    assert_eq!((read.width(), read.height()), (120, 200), "a seal's photo stands upright too");
}

#[test]
fn a_picture_fades_and_comes_back() {
    let (mut s, id) = open(pages(&[(200, 200, 0)]));
    let image = Image::from_u8(40, 40, ChannelLayout::Rgb, [200u8, 0, 0].repeat(1600)).unwrap();
    let png = halopdf_image_codecs::encode(&image, Format::Png, &EncodeOptions::default()).unwrap();
    s.apply(id, Edit::AddImage { page: 0, rect: None, name: "a.png".into(), bytes: Arc::new(png) }).unwrap();
    let green = |s: &Session, x: usize| drawn(s, id, 0, 1.0).1[100 * 200 + x][1];
    let change = |s: &mut Session, change: ImageEdit| s.apply(id, Edit::EditPageImage { page: 0, index: 0, change }).map(|_| ());
    let opacity = |s: &Session| s.get(id).unwrap().page_images(0)[0].opacity;
    assert_eq!((green(&s, 100), opacity(&s)), (0, 1.0));
    change(&mut s, ImageEdit::Fade(0.4)).unwrap();
    assert!((151..=155).contains(&green(&s, 100)) && opacity(&s) == 0.4, "{}", green(&s, 100));
    change(&mut s, ImageEdit::Fade(0.8)).unwrap();
    assert!((49..=53).contains(&green(&s, 100)) && opacity(&s) == 0.8, "{}", green(&s, 100));
    // It keeps it when it is moved, turned and saved.
    change(&mut s, ImageEdit::Move([120.0, 80.0, 160.0, 120.0])).unwrap();
    change(&mut s, ImageEdit::RotateBy(30.0)).unwrap();
    assert!((49..=53).contains(&green(&s, 140)) && green(&s, 100) == 255 && opacity(&s) == 0.8);
    let (again, saved) = reopen(&s, id);
    assert_eq!(again.get(saved).unwrap().page_images(0)[0].opacity, 0.8);
    change(&mut s, ImageEdit::Fade(1.0)).unwrap();
    assert_eq!((green(&s, 140), opacity(&s)), (0, 1.0));
    assert!(change(&mut s, ImageEdit::Fade(1.5)).is_err() && change(&mut s, ImageEdit::Fade(f64::NAN)).is_err());
}

/// Blacking out a seal takes its picture out of the file, not only out of sight.
#[test]
fn a_seal_that_is_blacked_out_is_gone() {
    let (mut s, id) = open(pages(&[(400, 400, 0), (400, 400, 0)]));
    let seal = seal();
    let across = Across { pages: vec![0, 1], side: Side::Right, down: 200.0, per_seal: 20, size: (100.0, 100.0), ink: true };
    let info = s.get(id).unwrap().info.clone();
    s.apply(id, across.edit(&info, &seal, "Company", "Ada").unwrap()).unwrap();
    let place = upright_box(&info.pages[0], [100.0, 100.0], (100.0, 100.0));
    s.apply(id, Edit::StampPages { places: vec![(0, place)], name: "Company".into(), file: file_of(&seal), author: "Ada".into(), ink: true })
        .unwrap();
    assert_eq!(images(&s, id).len(), 3);
    for quad in [rect_quad([40.0, 240.0, 160.0, 360.0]), rect_quad([330.0, 140.0, 400.0, 260.0])] {
        let shape = halopdf_engine::Shape::Redact { quads: vec![quad], overlay: String::new(), look: Default::default() };
        let style = halopdf_engine::Style::default_for(&shape);
        let mark = halopdf_engine::NewAnnotation { page: 0, shape, style, contents: String::new(), author: String::new() };
        s.apply(id, Edit::AddAnnotation(mark)).unwrap();
    }
    s.apply(id, Edit::ApplyRedactions { pages: None }).unwrap();
    let left = images(&s, id);
    assert_eq!(left.len(), 1, "only the strip on the other page is left");
    let (again, saved) = reopen(&s, id);
    assert!(again.get(saved).unwrap().info.annotations.iter().all(|a| a.page == 1));
    // The outermost column of the ring is almost clear.
    assert!((inked(&again, saved, 1)[2] - 400.0).abs() < 1.0);
}

/// Making the file smaller keeps a seal's clear parts clear and its colour red.
#[test]
fn a_smaller_file_keeps_the_clear_edges_of_a_seal() {
    let (mut s, id) = open(pages(&[(400, 400, 0)]));
    let seal = seal();
    let info = s.get(id).unwrap().info.clone();
    let place = upright_box(&info.pages[0], [200.0, 200.0], (42.0 * MM, 42.0 * MM));
    s.apply(id, Edit::StampPages { places: vec![(0, place)], name: "Company".into(), file: file_of(&seal), author: "Ada".into(), ink: true })
        .unwrap();
    let before = drawn(&s, id, 0, 3.0).1;
    for preset in [optimize::Preset::Standard, optimize::Preset::Mobile] {
        let (small, _) = s.optimized_bytes(id, &preset.settings(), &[]).unwrap();
        let mut again = Session::new();
        let small = again.open("small.pdf", None, small, None).unwrap();
        let after = drawn(&again, small, 0, 3.0).1;
        let off = |a: &[u8; 4], b: &[u8; 4]| (0..3).map(|k| i32::from(a[k]).abs_diff(i32::from(b[k]))).max().unwrap_or(0);
        let mean = before.iter().zip(&after).map(|(a, b)| off(a, b)).sum::<u32>() as f64 / before.len() as f64;
        let grey = after.iter().filter(|p| p[0] < 120).count();
        assert!(mean < 1.5 && grey == 0, "{preset:?}: off by {mean:.2} on average, {grey} dark pixels");
    }
}
