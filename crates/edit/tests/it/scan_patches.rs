//! Pictures laid over a scan where its words were changed: changed again, one takes the place of the last,
//! and the page looks as if they lay on one another.

use std::sync::Arc;

use halopdf_cos::{Document, Object, SaveOptions, write_full};
use halopdf_edit::text::lay_scan_patch;
use halopdf_render::{PageRenderer, RenderRequest};

/// A picture: where its left bottom corner is on the page (points), its size in pixels, the size of a
/// pixel in points, and a shade that tells it from others.
#[derive(Clone, Copy)]
struct Picture(f64, f64, usize, usize, f64, u8);

impl Picture {
    fn rgb(&self) -> Vec<u8> {
        (0..self.2 * self.3).flat_map(|i| [self.5, 40 + (i % self.2) as u8, 160 - (i / self.2) as u8]).collect()
    }

    fn matrix(&self) -> [f64; 6] {
        [self.2 as f64 * self.4, 0.0, 0.0, self.3 as f64 * self.4, self.0, self.1]
    }
}

/// A page, 120 points square, painted grey, with `pictures` over one another; `after` is painted last.
fn page(pictures: &[Picture], after: &str) -> Vec<u8> {
    let mut content = String::from("0.8 0.9 0.7 rg 0 0 120 120 re f\n");
    let mut names = String::new();
    let mut objects: Vec<Vec<u8>> =
        vec![b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(), b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(), Vec::new(), Vec::new()];
    for (i, picture) in pictures.iter().enumerate() {
        let [a, _, _, d, e, f] = picture.matrix();
        content.push_str(&format!("q {a} 0 0 {d} {e} {f} cm /Im{i} Do Q\n"));
        names.push_str(&format!("/Im{i} {} 0 R ", objects.len() + 1));
        let rgb = picture.rgb();
        let head = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Length {} >>\nstream\n",
            picture.2,
            picture.3,
            rgb.len()
        );
        objects.push([head.as_bytes(), &rgb, b"\nendstream"].concat());
    }
    content.push_str(after);
    objects[2] =
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 120 120] /Contents 4 0 R /Resources << /XObject << {names}>> >> >>").into_bytes();
    objects[3] = format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()).into_bytes();
    let (mut out, mut offsets) = (b"%PDF-1.7\n".to_vec(), Vec::new());
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(&[format!("{} 0 obj\n", i + 1).as_bytes(), body, b"\nendobj\n"].concat());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    offsets.iter().for_each(|o| out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes()));
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
    out
}

fn shown(bytes: &Arc<Vec<u8>>, scale: f32) -> Vec<u8> {
    PageRenderer::new(bytes.clone(), Default::default()).render(RenderRequest { page: 0, scale, ..Default::default() }).rgba.to_vec()
}

/// Lays `pictures` over an empty page one after the other, and compares it at several sizes with a page
/// that has them all. Returns how many pictures the page is left with.
fn laid(pictures: &[Picture]) -> usize {
    let mut doc = Document::open(Arc::new(page(&[], ""))).unwrap();
    for (count, picture) in pictures.iter().enumerate() {
        lay_scan_patch(&mut doc, 0, (picture.2 as u32, picture.3 as u32), &picture.rgb(), picture.matrix()).unwrap();
        let (is, wanted) = (Arc::new(write_full(&doc, &SaveOptions::default()).unwrap()), Arc::new(page(&pictures[..=count], "")));
        for scale in [1.0, 2.0, 4.0, 0.7, 3.1] {
            let (a, b) = (shown(&is, scale), shown(&wanted, scale));
            let side = (120.0 * scale).ceil() as usize;
            assert_eq!(a.len(), side * side * 4);
            // At a size where an edge of a picture falls inside a pixel, that pixel is of either side.
            let on_edge = |i: usize| {
                let (x, y) = (((i % side) as f64 + 0.5) / f64::from(scale), 120.0 - ((i / side) as f64 + 0.5) / f64::from(scale));
                scale.fract() != 0.0
                    && pictures.iter().any(|p| {
                        let [a, _, _, d, e, f] = p.matrix();
                        [e, e + a].iter().any(|edge| (x - edge).abs() < 1.0 / f64::from(scale))
                            || [f, f + d].iter().any(|edge| (y - edge).abs() < 1.0 / f64::from(scale))
                    })
            };
            let other = a
                .as_chunks::<4>()
                .0
                .iter()
                .zip(b.as_chunks::<4>().0)
                .enumerate()
                .filter(|(i, (a, b))| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > if scale.fract() == 0.0 { 0 } else { 2 }) && !on_edge(*i));
            assert_eq!(other.count(), 0, "{count} at {scale}");
        }
    }
    let page = halopdf_model::pages(&doc).swap_remove(0);
    let images = page.dict.get(b"Resources").and_then(|r| doc.dict(r)).and_then(|r| doc.dict(r.get(b"XObject")?)).unwrap();
    let streams = page.dict.get(b"Contents").map(|c| doc.resolve(c).as_array().map_or(1, Vec::len)).unwrap();
    assert_eq!(streams, 3 + images.iter().count(), "the page's own, two that keep its state to itself, and one for each picture");
    images.iter().count()
}

const LINE: Picture = Picture(10.0, 50.0, 80, 24, 0.5, 200);

#[test]
fn a_picture_over_the_last_takes_its_place() {
    // Over all of it, over a part, sticking out to one side and to two, and off a corner of the last.
    for over in [
        Picture(9.0, 49.0, 90, 30, 0.5, 90),
        Picture(20.0, 52.0, 20, 10, 0.5, 90),
        Picture(30.0, 50.0, 100, 24, 0.5, 90),
        Picture(0.0, 45.0, 60, 20, 0.5, 90),
        Picture(40.0, 45.0, 60, 40, 0.5, 90),
    ] {
        assert_eq!(laid(&[LINE, over]), 1);
        assert_eq!(laid(&[LINE, over, Picture(25.0, 48.0, 40, 40, 0.5, 30), LINE]), 1);
    }
}

#[test]
fn a_picture_elsewhere_or_with_other_pixels_is_left_alone() {
    let (above, finer, shifted) = (Picture(10.0, 80.0, 80, 24, 0.5, 90), Picture(20.0, 52.0, 30, 12, 0.25, 90), Picture(20.2, 52.1, 20, 10, 0.5, 90));
    assert_eq!(laid(&[LINE, above]), 2);
    assert_eq!(laid(&[LINE, above, Picture(20.0, 52.0, 90, 10, 0.5, 30)]), 2, "the one it touches is replaced");
    assert_eq!(laid(&[LINE, finer]), 2);
    assert_eq!(laid(&[LINE, shifted]), 2);
    assert_eq!(laid(&[LINE, finer, Picture(5.0, 45.0, 100, 40, 0.5, 30)]), 1, "one that hides both replaces both");
    // It reaches down to the first only past one that stays above it, so it lies over both.
    assert_eq!(laid(&[LINE, finer, Picture(24.0, 51.0, 20, 14, 0.5, 30)]), 3);
}

/// What is painted over a picture after it was laid stays over it.
#[test]
fn a_picture_under_something_else_stays_under_it() {
    let bytes = {
        let mut doc = Document::open(Arc::new(page(&[], ""))).unwrap();
        lay_scan_patch(&mut doc, 0, (80, 24), &LINE.rgb(), LINE.matrix()).unwrap();
        let stroke = halopdf_cos::Stream::flate(Default::default(), b"q 1 0 0 rg 0 55 120 2 re f Q");
        let stroke = doc.add(Object::Stream(stroke));
        let at = halopdf_model::pages(&doc)[0].obj;
        let mut list = halopdf_model::pages(&doc)[0].dict.get(b"Contents").map(|c| doc.resolve(c).as_array().cloned()).unwrap().unwrap();
        list.push(Object::Ref(stroke));
        doc.update_dict(at, |d| d.set(b"Contents".to_vec(), Object::Array(list))).unwrap();
        write_full(&doc, &SaveOptions::default()).unwrap()
    };
    let over = Picture(20.0, 52.0, 20, 10, 0.5, 90);
    let mut doc = Document::open(Arc::new(bytes.clone())).unwrap();
    lay_scan_patch(&mut doc, 0, (20, 10), &over.rgb(), over.matrix()).unwrap();
    let (was, is) = (shown(&Arc::new(bytes), 2.0), shown(&Arc::new(write_full(&doc, &SaveOptions::default()).unwrap()), 2.0));
    // Only where the new one is.
    let inside = |i: usize| (40..60).contains(&(i / 4 % 240)) && (240 - 124..240 - 104).contains(&(i / 4 / 240));
    assert!(was.iter().zip(&is).enumerate().all(|(i, (a, b))| a == b || inside(i)));
    assert_ne!(was, is);
}

/// A picture along a slanted line covers only what is on the line: the page shows everywhere else, also after the line was
/// changed again and again, and what is under the rest of the picture isn't kept in the file.
#[test]
fn a_picture_that_shows_in_places_leaves_the_rest_of_the_page_alone() {
    let (w, h) = (160usize, 128usize);
    let matrix = [80.0, 0.0, 0.0, 64.0, 16.0, 32.0];
    // A band that falls from the top left to the bottom right, `wide` pixels across.
    let on = |x: usize, y: usize, from: usize, to: usize, wide: f64| {
        (from..to).contains(&x) && (y as f64 - 0.7 * x as f64 - 6.0).abs() < 0.5 * wide
    };
    let band = |from: usize, to: usize, wide: f64, shade: u8| -> Vec<u8> {
        let pixel = |i: usize| {
            let (x, y) = (i % w, i / w);
            if on(x, y, from, to, wide) { [shade, 40, 90, 255] } else { [1, 2, 3, 0] }
        };
        (0..w * h).flat_map(pixel).collect()
    };
    let mut doc = Document::open(Arc::new(page(&[], ""))).unwrap();
    let bare = shown(&Arc::new(write_full(&doc, &SaveOptions::default()).unwrap()), 2.0);
    let mut count = 0;
    for (from, to, wide, shade) in [(0, 160, 20.0, 200), (30, 90, 16.0, 120), (0, 160, 20.0, 60), (70, 130, 24.0, 220)] {
        lay_scan_patch(&mut doc, 0, (w as u32, h as u32), &band(from, to, wide, shade), matrix).unwrap();
        let now = shown(&Arc::new(write_full(&doc, &SaveOptions::default()).unwrap()), 2.0);
        for i in 0..w * h {
            let (x, y) = (i % w, i / w);
            // The picture starts at 16 points across and ends 96 up: 120 - 96 = 24 down.
            let at = ((y + 48) * 240 + x + 32) * 4;
            if on(x, y, from, to, wide) {
                assert_eq!(now[at..at + 3], [shade, 40, 90], "{x}, {y}");
            } else if (y as f64 - 0.7 * x as f64 - 6.0).abs() > 40.0 {
                assert_eq!(now[at..at + 3], bare[at..at + 3], "{x}, {y} is far from the line");
            }
        }
        let page = halopdf_model::pages(&doc).swap_remove(0);
        let images = page.dict.get(b"Resources").and_then(|r| doc.dict(r)).and_then(|r| doc.dict(r.get(b"XObject")?)).unwrap();
        count = images.iter().count();
        let Some((_, Object::Ref(at))) = images.iter().next() else { panic!("a picture") };
        let Object::Stream(image) = &*doc.get(*at) else { panic!("a picture") };
        let pixels = image.decoded().unwrap();
        assert!(!pixels.as_chunks::<3>().0.contains(&[0, 0, 0]), "nothing is left empty");
    }
    assert_eq!(count, 1, "each takes the place of the last");
    let now = shown(&Arc::new(write_full(&doc, &SaveOptions::default()).unwrap()), 2.0);
    let beside = (0..240 * 240).filter(|i| i % 240 < 30 || i % 240 > 196).map(|i| i * 4);
    assert!(beside.into_iter().all(|at| now[at..at + 3] == bare[at..at + 3]), "beside the picture the page is as it was");
    // Nothing to show is no picture.
    let none = vec![0; w * h * 4];
    lay_scan_patch(&mut doc, 0, (w as u32, h as u32), &none, matrix).unwrap();
    assert!(lay_scan_patch(&mut doc, 0, (w as u32, h as u32), &none[1..], matrix).is_err());
}
