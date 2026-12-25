//! The comments, links and form fields of a page go with its content when a header shrinks that to make room, and are back
//! where they were, to the point, when it goes.
use super::{cx, fixture, map_point, reopen, shrinking};
use crate::shrink::MOVED_KEY;
use crate::*;

/// Numbers of the entry `key` of object `num`, those of lists in it one after another.
fn numbers(doc: &Document, num: u32, key: &[u8]) -> Vec<f64> {
    fn all(doc: &Document, o: &Object, out: &mut Vec<f64>) {
        match &*doc.resolve(o) {
            Object::Array(items) => items.iter().for_each(|item| all(doc, item, out)),
            other => out.extend(other.as_f64()),
        }
    }
    let mut out = Vec::new();
    let held = doc.get(ObjRef::new(num, 0));
    all(doc, held.as_dict().unwrap().get(key).unwrap_or_else(|| panic!("no {}", String::from_utf8_lossy(key))), &mut out);
    out
}

fn string(doc: &Document, num: u32, key: &[u8]) -> String {
    doc.get(ObjRef::new(num, 0)).as_dict().unwrap().get(key).unwrap().as_string().unwrap().to_text()
}

/// `annotations` as objects from 100 on, all on the pages `pages` of the fixture.
fn with(annotations: &[&str], pages: &[u32]) -> Document {
    let mut doc = fixture();
    for (i, text) in annotations.iter().enumerate() {
        let file = format!("%PDF-1.7\n1 0 obj\n{text}\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n");
        let parsed = Document::open(std::sync::Arc::new(file.into_bytes())).unwrap().get(ObjRef::new(1, 0));
        doc.set(ObjRef::new(100 + i as u32, 0), (*parsed).clone());
    }
    let list: Vec<Object> = (0..annotations.len()).map(|i| Object::Ref(ObjRef::new(100 + i as u32, 0))).collect();
    for page in pages {
        doc.update_dict(ObjRef::new(*page, 0), |d| d.set(b"Annots".to_vec(), Object::Array(list.clone()))).unwrap();
    }
    reopen(&doc)
}

/// What the shrinks of page `page`, 0-based, made of a point of its content.
fn content_goes(doc: &Document, page: usize, at: [f64; 2]) -> [f64; 2] {
    let page = &halopdf_model::pages(doc)[page];
    let list = page.dict.get(b"Contents").map(|c| doc.resolve(c)).unwrap();
    let matrices = list.as_array().unwrap().iter().filter_map(|o| {
        let stream = doc.resolve(o);
        let m: Vec<f64> = stream.as_dict()?.get(MOVED_KEY)?.as_array()?.iter().filter_map(Object::as_f64).collect();
        <[f64; 6]>::try_from(m).ok()
    });
    let (x, y) = matrices.collect::<Vec<_>>().into_iter().rev().fold((at[0], at[1]), |(x, y), m| map_point(m, x, y));
    [x, y]
}

fn assert_near(what: &str, a: &[f64], b: &[f64]) {
    assert!(a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6), "{what}: {a:?} is not {b:?}");
}

/// Points of the entries that are places, as [`numbers`] gives them.
const PLACES: [(u32, &[u8]); 7] =
    [(100, b"Rect"), (100, b"QuadPoints"), (101, b"Rect"), (101, b"Vertices"), (102, b"InkList"), (103, b"Rect"), (104, b"Rect")];

fn annotated(pages: &[u32]) -> Document {
    with(
        &[
            "<< /Type /Annot /Subtype /Highlight /Rect [100 700 200 720] /QuadPoints [100 720 200 720 100 700 200 700] >>",
            "<< /Type /Annot /Subtype /Polygon /Rect [50 50 150 160] /Vertices [51 51 149 51 100 159] /BS << /W 2 /S /D /D [4 2] >> /RD [1 1 1 1] >>",
            "<< /Type /Annot /Subtype /Ink /Rect [300 300 400 380] /InkList [[301 301 399 379] [350 301 351 302 353 304]] /Border [0 0 3] >>",
            "<< /Type /Annot /Subtype /Link /Rect [72 72 172 92] /A << /S /URI /URI (https://example.org) >> >>",
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (Name) /Rect [200 500 400 520] /DA (/Helv 12 Tf 0 g) /MK << /BC [0] >> >>",
            "<< /Type /Annot /Subtype /Text /Rect [500 600 520 620] /Popup 106 0 R /Contents (Note) >>",
            "<< /Type /Annot /Subtype /Popup /Rect [520 500 720 620] /Parent 105 0 R >>",
            "<< /Type /Annot /Subtype /FreeText /Rect [100 400 300 440] /DA (0 g /Helv 10 Tf) /DS (font: Helvetica 10pt) /RC (<p style=\"font-size:10pt\">at 10pt</p>) >>",
        ],
        pages,
    )
}

#[test]
fn annotations_go_with_the_content_a_header_shrinks_and_come_back_with_it() {
    for (page, object) in [(0, 3), (1, 4)] {
        let mut doc = annotated(&[object]);
        let before = doc.clone();
        add_header_footer(&mut doc, &[page], &shrinking("Top", "Bottom"), false, &cx()).unwrap();
        let doc = &mut reopen(&doc);
        assert!(annotations_moved(&before, doc));
        for (num, key) in PLACES {
            let went = numbers(&before, num, key).as_chunks::<2>().0.iter().flat_map(|at| content_goes(doc, page, *at)).collect::<Vec<_>>();
            assert_near(&format!("page {page}: {num} {}", String::from_utf8_lossy(key)), &numbers(doc, num, key), &went);
        }
        let scale = content_goes(doc, page, [1.0, 0.0])[0] - content_goes(doc, page, [0.0, 0.0])[0];
        assert!(scale > 0.8 && scale < 0.95, "{scale}");
        for (num, key) in [(101, b"RD".as_slice()), (102, b"Border")] {
            assert_near("lengths", &numbers(doc, num, key), &numbers(&before, num, key).iter().map(|v| v * scale).collect::<Vec<_>>());
        }
        let size = |text: String, before: &str, after: &str| -> f64 {
            text.strip_prefix(before).and_then(|text| text.strip_suffix(after)).unwrap_or_else(|| panic!("{text}")).parse().unwrap()
        };
        assert!((size(string(doc, 104, b"DA"), "/Helv ", " Tf 0 g") - 12.0 * scale).abs() < 1e-3);
        assert!((size(string(doc, 107, b"RC"), "<p style=\"font-size:", "pt\">at 10pt</p>") - 10.0 * scale).abs() < 1e-3);
        // An icon and a window are as large as before, where the corner of their place went.
        for num in [105, 106] {
            let ([x0, _, _, y1], now) = (<[f64; 4]>::try_from(numbers(&before, num, b"Rect")).unwrap(), numbers(doc, num, b"Rect"));
            let [left, top] = content_goes(doc, page, [x0, y1]);
            assert_near("corner", &[now[0], now[3]], &[left, top]);
            let old = numbers(&before, num, b"Rect");
            assert_near("size", &[now[2] - now[0], now[3] - now[1]], &[old[2] - old[0], old[3] - old[1]]);
        }

        // Another header instead, one more on top, and that one away again: they are where the content is every time.
        let follows = |doc: &Document, what: &str| {
            for (num, key) in PLACES {
                let went = numbers(&before, num, key).as_chunks::<2>().0.iter().flat_map(|at| content_goes(doc, page, *at)).collect::<Vec<_>>();
                assert_near(&format!("{what}: {num}"), &numbers(doc, num, key), &went);
            }
        };
        let (first, larger) = (shrinking("Top", "Bottom"), HeaderFooter { font_size: 30.0, ..shrinking("Large", "") });
        update_header_footer(doc, &first, &[page], &larger, &cx()).unwrap();
        follows(doc, "updated");
        add_header_footer(doc, &[page], &shrinking("Second", ""), false, &cx()).unwrap();
        follows(doc, "a second one");
        remove_header_footer(doc, &larger).unwrap();
        follows(doc, "the first one gone");
        let doc = &mut reopen(doc);
        remove_marks(doc, &[page], MarkKind::HeaderFooter).unwrap();
        for (num, key) in PLACES.into_iter().chain([(101, b"RD".as_slice()), (102, b"Border"), (105, b"Rect"), (106, b"Rect")]) {
            assert_near("back", &numbers(doc, num, key), &numbers(&before, num, key));
        }
        for (num, key) in [(104, b"DA"), (107, b"DA"), (107, b"DS"), (107, b"RC")] {
            assert_eq!(string(doc, num, key), string(&before, num, key));
        }
        let widths = |doc: &Document| {
            doc.get(ObjRef::new(101, 0)).as_dict().unwrap().get(b"BS").unwrap().as_dict().unwrap().get(b"W").unwrap().as_f64().unwrap()
        };
        assert!((widths(doc) - widths(&before)).abs() < 1e-9);
    }
}

/// Versions before this one shrank the content alone. Their header leaves the annotations where they are when it goes, too.
#[test]
fn a_header_that_left_the_annotations_leaves_them_when_it_goes() {
    let mut doc = annotated(&[3]);
    let before = doc.clone();
    add_header_footer(&mut doc, &[0], &shrinking("Old", ""), false, &cx()).unwrap();
    let list = halopdf_model::pages(&doc)[0].dict.get(b"Contents").unwrap().as_array().unwrap().clone();
    for r in list.iter().filter_map(Object::as_ref) {
        doc.update_dict(r, |d| {
            d.remove(MOVED_KEY);
        })
        .unwrap();
    }
    for num in 100..108 {
        doc.set(ObjRef::new(num, 0), (*before.get(ObjRef::new(num, 0))).clone());
    }
    let places = |doc: &Document| PLACES.map(|(num, key)| numbers(doc, num, key));
    let old = shrinking("Old", "");
    // A new one beside it takes them along, and back.
    add_header_footer(&mut doc, &[0], &shrinking("New", ""), false, &cx()).unwrap();
    assert_ne!(places(&doc), places(&before));
    remove_header_footer(&mut doc, &shrinking("New", "")).unwrap();
    PLACES.iter().for_each(|(num, key)| assert_near("the new one gone", &numbers(&doc, *num, key), &numbers(&before, *num, key)));
    let without = doc.clone();
    remove_header_footer(&mut doc, &old).unwrap();
    assert!(!annotations_moved(&without, &doc));
    assert_eq!(places(&doc), places(&without));
}

#[test]
fn nothing_goes_where_the_content_stays() {
    let mut doc = annotated(&[3, 5]);
    let before = doc.clone();
    let plain = HeaderFooter { shrink: false, ..shrinking("Top", "") };
    add_header_footer(&mut doc, &[0], &plain, false, &cx()).unwrap();
    assert!(!annotations_moved(&before, &doc));
    // The third page has no content that could be shrunk.
    add_header_footer(&mut doc, &[2], &shrinking("Top", ""), false, &cx()).unwrap();
    assert!(!annotations_moved(&before, &doc));
    assert_eq!(numbers(&doc, 100, b"Rect"), numbers(&before, 100, b"Rect"));
    // A signature that isn't shown has no place to go to.
    let mut doc = with(&["<< /Type /Annot /Subtype /Widget /FT /Sig /T (S) /Rect [0 0 0 0] >>"], &[3]);
    add_header_footer(&mut doc, &[0, 1], &shrinking("Top", ""), false, &cx()).unwrap();
    assert_eq!(numbers(&doc, 100, b"Rect"), [0.0; 4]);
}

/// Lengths on the drawing stay what they are: a point of the page stands for as much more as the drawing got smaller.
#[test]
fn what_is_measured_stays_the_same() {
    let scale = "/Measure << /Type /Measure /Subtype /RL /R (1 in = 1 m) /X [<< /U (m) /C 0.01 >>] /D [<< /U (m) /C 1 >>] /A [<< /U (m2) /C 1 >>] >>";
    let line = format!("<< /Type /Annot /Subtype /Line /IT /LineDimension /Rect [90 90 310 110] /L [100 100 300 100] {scale} >>");
    let mut doc = with(&[&line], &[3]);
    let area = format!("<< /Type /Viewport /BBox [0 0 600 800] {scale} >>");
    let area = Document::open(std::sync::Arc::new(format!("%PDF-1.7\n1 0 obj\n{area}\nendobj\ntrailer\n<< /Root 1 0 R >>\n").into_bytes())).unwrap();
    let area = (*area.get(ObjRef::new(1, 0))).clone();
    doc.update_dict(ObjRef::new(3, 0), |d| d.set(b"VP".to_vec(), Object::Array(vec![area]))).unwrap();
    let factor = |measured: &Dict| {
        let measure = measured.get(b"Measure").unwrap().as_dict().unwrap().clone();
        measure.get(b"X").unwrap().as_array().unwrap()[0].as_dict().unwrap().get(b"C").unwrap().as_f64().unwrap()
    };
    let read = |doc: &Document| {
        let line = doc.get(ObjRef::new(100, 0)).as_dict().unwrap().clone();
        let area = doc.get(ObjRef::new(3, 0)).as_dict().unwrap().get(b"VP").unwrap().as_array().unwrap()[0].as_dict().unwrap().clone();
        let l = numbers(doc, 100, b"L");
        let b: Vec<f64> = area.get(b"BBox").unwrap().as_array().unwrap().iter().filter_map(Object::as_f64).collect();
        [(l[2] - l[0]) * factor(&line), (b[2] - b[0]) * factor(&area), (b[3] - b[1]) * factor(&area)]
    };
    assert_near("before", &read(&doc), &[2.0, 6.0, 8.0]);
    add_header_footer(&mut doc, &[0], &shrinking("Top", ""), false, &cx()).unwrap();
    assert!((numbers(&doc, 100, b"L")[0] - 100.0).abs() > 1.0, "it went along");
    assert_near("shrunk", &read(&doc), &[2.0, 6.0, 8.0]);
}
