//! Names that content takes from a second resource dictionary: a form without `/Resources`, drawn by a form that has some, has the
//! page's names too, and a page with an empty dictionary has the pictures of the page tree. What the page shows by such a name must
//! go under a mark like the rest, and must stay everywhere else.

use super::*;
use halopdf_content::settle;
use halopdf_render::{PageRenderer, RenderConfig, RenderRequest};

/// Who lists a name, and the colour of what it stands for there.
const PAGE: (usize, &str) = (0, "1 0 0");
const OUTER: (usize, &str) = (1, "0 0 1");
/// The choices of who lists a name, as bits.
const LISTS: std::ops::Range<usize> = 1..4;

/// The kinds of names, each with the operators that paint a square 20 points wide by it, and what it stands for in a colour.
type Kind = (&'static str, fn(&str) -> String, fn(&str) -> String);
const KINDS: [Kind; 6] = [
    ("XObject", |n| format!("/{n} Do"), |c| form("/Resources << >>", &format!("{c} rg 0 0 20 20 re f"))),
    (
        "Font",
        |n| format!("BT /{n} 20 Tf (A) Tj ET"),
        |c| {
            format!(
                "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1 1] /FontMatrix [1 0 0 1 0 0] /FirstChar 65 /LastChar 65 /Widths [1] \
             /Encoding << /Differences [65 /A] >> /CharProcs << /A {} 0 R >> /Resources << >> >>",
                if c == PAGE.1 { 32 } else { 33 }
            )
        },
    ),
    (
        "ColorSpace",
        |n| format!("/{n} cs 1 scn 0 0 20 20 re f"),
        |c| format!("[/Separation /Ink /DeviceRGB << /FunctionType 2 /Domain [0 1] /C0 [1 1 1] /C1 [{c}] /N 1 >>]"),
    ),
    (
        "Pattern",
        |n| format!("/Pattern cs /{n} scn 0 0 20 20 re f"),
        |c| {
            let cell = format!("{c} rg 0 0 300 300 re f");
            raw("/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 300 300] /XStep 300 /YStep 300 /Resources << >>", &cell)
        },
    ),
    (
        "Shading",
        |n| format!("0 0 20 20 re W n /{n} sh"),
        |c| {
            format!(
                "<< /ShadingType 2 /ColorSpace /DeviceRGB /Coords [0 0 1 0] /Extend [true true] \
             /Function << /FunctionType 2 /Domain [0 1] /C0 [{c}] /C1 [{c}] /N 1 >> >>"
            )
        },
    ),
    // A layer: off where the page lists it, and on in the outer form.
    (
        "Properties",
        |n| format!("/OC /{n} BDC 0 0 0 rg 0 0 20 20 re f EMC"),
        |c| format!("<< /Type /OCG /Name ({}) >>", if c == PAGE.1 { "off" } else { "on" }),
    ),
];

fn raw(dict: &str, body: &str) -> String {
    String::from_utf8(stream(dict, body.as_bytes())).unwrap()
}

fn form(entries: &str, body: &str) -> String {
    raw(&format!("/Type /XObject /Subtype /Form /BBox [0 0 300 300] {entries}"), body)
}

/// The lower left corner of the square painted by a name of `KINDS[kind]` that those in the bits of `by` list.
fn corner(kind: usize, by: usize) -> [f64; 2] {
    [10.0 + 40.0 * by as f64, 10.0 + 40.0 * kind as f64]
}

/// Two pages alike, but for where their resources are: the first's are its own, and the second has an empty dictionary, with all
/// the first's in the page tree. Each page paints a grey square and draws a form, which draws one without resources, which paints a
/// square by each kind of name listed by each choice of the page and the outer form.
fn fixture() -> Document {
    // Object 20 + 2 * kind + who is what the kind's names stand for there; 32 and 33 are glyphs.
    let listed = |who: usize, form: &str| -> String {
        let of = |(k, kind): (usize, &Kind)| {
            let names: String = LISTS.filter(|by| by >> who & 1 == 1).map(|by| format!("/N{by} {} 0 R ", 20 + 2 * k + who)).collect();
            format!("/{} << {}{names}>> ", kind.0, if kind.0 == "XObject" { form } else { "" })
        };
        KINDS.iter().enumerate().map(of).collect()
    };
    let squares: String = (0..KINDS.len())
        .flat_map(|kind| LISTS.map(move |by| (kind, by)))
        .map(|(kind, by)| {
            let [x, y] = corner(kind, by);
            format!("q 1 0 0 1 {x} {y} cm {} Q\n", KINDS[kind].1(&format!("N{by}")))
        })
        .collect();
    let page = |resources: &str| format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 5 0 R /Resources << {resources}>> >>");
    let outer = |inner: &str| form(&format!("/Resources << {}>>", listed(OUTER.0, inner)), "/Inner Do");
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [30 0 R 31 0 R] /D << /OFF [30 0 R] >> >> >>".into(),
        format!("<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /Resources << {}>> >>", listed(PAGE.0, "/Outer 8 0 R ")),
        page(&listed(PAGE.0, "/Outer 6 0 R ")),
        page(""),
        raw("", "0.5 g 10 260 20 20 re f /Outer Do"),
        outer("/Inner 7 0 R "),
        form("", &squares),
        outer("/Inner 9 0 R "),
        form("", &squares),
    ];
    objects.resize(19, "null".into());
    for kind in &KINDS {
        objects.extend([PAGE, OUTER].map(|(_, colour)| kind.2(colour)));
    }
    objects.extend([PAGE, OUTER].map(|(_, colour)| raw("", &format!("1 0 d0 {colour} rg 0 0 1 1 re f"))));
    pdf(objects.into_iter().map(String::into_bytes).collect())
}

/// Page `page` as shown, a pixel to a point, by rows from the top.
fn shown(doc: &Document, page: usize) -> Vec<[u8; 4]> {
    let bytes = write_full(doc, &SaveOptions::default()).unwrap();
    let mut renderer = PageRenderer::new(Arc::new(bytes), RenderConfig::default());
    let image = renderer.render(RenderRequest { page, scale: 1.0, ..Default::default() });
    assert!(image.error.is_none(), "{:?}", image.error);
    assert_eq!((image.width, image.height), (300, 300));
    image.rgba.as_chunks::<4>().0.to_vec()
}

/// The pixel in the middle of the square at `corner`.
fn middle(shown: &[[u8; 4]], [x, y]: [f64; 2]) -> [u8; 3] {
    let [r, g, b, _] = shown[(299 - (y as usize + 10)) * 300 + x as usize + 10];
    [r, g, b]
}

const WHITE: [u8; 3] = [255; 3];

#[test]
fn a_name_is_the_outer_forms_and_else_the_pages() {
    let pages = [shown(&fixture(), 0), shown(&fixture(), 1)];
    for (kind, (name, ..)) in KINDS.iter().enumerate() {
        for by in LISTS {
            let (on_page, on_outer) = (by >> PAGE.0 & 1 == 1, by >> OUTER.0 & 1 == 1);
            let at = corner(kind, by);
            let want = match *name {
                // A layer is the page's first, and off there.
                "Properties" if on_page => WHITE,
                "Properties" => [0; 3],
                _ if on_outer => [0, 0, 255],
                _ => [255, 0, 0],
            };
            assert_eq!(middle(&pages[0], at), want, "{name} listed by {by:02b}");
            // Of what the page tree lists, the second page has the pictures.
            match *name {
                "Properties" => assert_eq!(middle(&pages[1], at), [0; 3], "{name} listed by {by:02b}, page 2"),
                _ if on_outer || *name == "XObject" => assert_eq!(middle(&pages[1], at), want, "{name} listed by {by:02b}, page 2"),
                _ => {}
            }
        }
    }
}

#[test]
fn settling_what_names_stand_for_draws_nothing_differently() {
    let before = fixture();
    let mut after = before.clone();
    settle(&mut after, None).unwrap();
    assert_ne!(after.modified_objects(), before.modified_objects());
    for page in 0..2 {
        assert!(shown(&before, page) == shown(&after, page), "page {}", page + 1);
    }
    // All is said once: there is nothing left to settle.
    let mut again = after.clone();
    settle(&mut again, None).unwrap();
    assert_eq!(write_full(&again, &SaveOptions::default()).unwrap(), write_full(&after, &SaveOptions::default()).unwrap());
}

#[test]
fn a_mark_removes_what_is_shown_by_a_borrowed_name_and_nothing_else() {
    let before = fixture();
    let pages = [shown(&before, 0), shown(&before, 1)];
    let squares = (0..KINDS.len()).flat_map(|kind| LISTS.map(move |by| corner(kind, by))).chain([[10.0, 260.0]]);
    for (page, [x, y]) in squares.flat_map(|at| [(0, at), (1, at)]) {
        let mut doc = before.clone();
        mark(&mut doc, page, &[[x - 2.0, y - 2.0, x + 22.0, y + 22.0]], "");
        let snapshot = Snapshot::capture(&doc, None).unwrap();
        let report = apply(&mut doc, None).unwrap_or_else(|e| panic!("page {page}, at {x} {y}: {e}"));
        // The box drawn over the region would hide what is left under it: look without it.
        for r in &report.overlays {
            doc.set(*r, Object::Stream(Stream::from_raw(Dict::new(), Vec::new())));
        }
        let proof = snapshot.prove(&doc, None, &ProofOptions::default());
        assert!(proof.passed(), "page {page}, at {x} {y}: {}", proof.to_text());
        for (i, (now, was)) in shown(&doc, page).iter().zip(&pages[page]).enumerate() {
            let (px, py) = ((i % 300) as f64, (299 - i / 300) as f64);
            let under = px >= x - 2.0 && px < x + 22.0 && py >= y - 2.0 && py < y + 22.0;
            let want = if under { [255; 4] } else { *was };
            assert_eq!(*now, want, "page {page} at {px} {py}, with the square at {x} {y} marked");
        }
        assert!(shown(&doc, 1 - page) == pages[1 - page], "the other page, with the square at {x} {y} of page {page} marked");
    }
}

/// The image the borrowed name stands for leaves the file with what drew it, and stays while something else shows it.
#[test]
fn an_image_shown_by_a_borrowed_name_leaves_the_file() {
    for second in ["", "q 50 0 0 50 200 20 cm /Im1 Do Q"] {
        let image = "/Type /XObject /Subtype /Image /Width 16 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8";
        let mut doc = one_page(
            format!("/Outer Do {second}").as_bytes(),
            "/XObject << /Outer 7 0 R /Im1 9 0 R >>",
            vec![
                stream("/Type /XObject /Subtype /Form /BBox [0 0 300 300] /Resources << /XObject << /Inner 8 0 R >> >>", b"/Inner Do"),
                stream("/Type /XObject /Subtype /Form /BBox [0 0 300 300]", b"q 50 0 0 50 20 230 cm /Im1 Do Q"),
                stream(image, b"REDIMGONECOVERED"),
            ],
        );
        mark(&mut doc, 0, &[[0.0, 200.0, 300.0, 300.0]], "");
        let report = apply(&mut doc, None).unwrap();
        assert_eq!(report.images_removed, 1, "{report:?}");
        let bytes = write_full(&doc, &SaveOptions::default()).unwrap();
        let kept = bytes.windows(16).any(|w| w == b"REDIMGONECOVERED");
        assert_eq!(kept, !second.is_empty());
        assert_eq!(named_image(&Document::open(Arc::new(bytes)).unwrap(), 0, b"Im1").is_some(), kept);
    }
}

/// An image that a form takes from the page, away from the mark, stays though the page itself no longer shows it.
#[test]
fn an_image_a_nested_form_still_takes_from_the_page_is_kept() {
    let image = "/Type /XObject /Subtype /Image /Width 16 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8";
    let mut doc = one_page(
        b"q 50 0 0 50 20 230 cm /Im1 Do Q /Outer Do",
        "/XObject << /Outer 7 0 R /Im1 9 0 R >>",
        vec![
            stream("/Type /XObject /Subtype /Form /BBox [0 0 300 300] /Resources << /XObject << /Inner 8 0 R >> >>", b"/Inner Do"),
            stream("/Type /XObject /Subtype /Form /BBox [0 0 300 300]", b"q 50 0 0 50 20 20 cm /Im1 Do Q"),
            stream(image, b"PUBIMGSHOWNAGAIN"),
        ],
    );
    let picture = |doc: &Document| -> Vec<[u8; 4]> {
        let bytes = write_full(doc, &SaveOptions::default()).unwrap();
        let mut renderer = PageRenderer::new(Arc::new(bytes), RenderConfig::default());
        let image = renderer.render(RenderRequest { page: 0, scale: 1.0, ..Default::default() });
        image.rgba.as_chunks::<4>().0[200 * 300..].to_vec()
    };
    let before = picture(&doc);
    assert!(before.iter().any(|p| p[..3] != WHITE));
    mark(&mut doc, 0, &[[0.0, 200.0, 300.0, 300.0]], "");
    apply(&mut doc, None).unwrap();
    assert!(picture(&doc) == before);
}

/// A form without resources that both the page and another form draw stands for something else in each: the other form gets a copy.
#[test]
fn a_form_two_things_lend_to_keeps_both_meanings() {
    let square = |colour: &str| form("/Resources << >>", &format!("{colour} rg 0 0 40 40 re f")).into_bytes();
    let mut doc = one_page(
        b"/Bare Do q 1 0 0 1 100 0 cm /Outer Do Q",
        "/XObject << /Outer 7 0 R /Bare 8 0 R /A 9 0 R /B 11 0 R >>",
        vec![
            stream("/Type /XObject /Subtype /Form /BBox [0 0 300 300] /Resources << /XObject << /In 8 0 R /A 10 0 R >> >>", b"/In Do"),
            stream("/Type /XObject /Subtype /Form /BBox [0 0 300 300]", b"/A Do q 1 0 0 1 0 100 cm /B Do Q"),
            square("1 0 0"),
            square("0 0 1"),
            square("0 1 0"),
        ],
    );
    let picture = |doc: &Document| -> Vec<[u8; 4]> {
        let bytes = write_full(doc, &SaveOptions::default()).unwrap();
        let mut renderer = PageRenderer::new(Arc::new(bytes), RenderConfig::default());
        renderer.render(RenderRequest { page: 0, scale: 1.0, ..Default::default() }).rgba.as_chunks::<4>().0.to_vec()
    };
    let before = picture(&doc);
    let at = |x: usize, y: usize| before[(299 - y) * 300 + x][..3].to_vec();
    assert_eq!([at(20, 20), at(20, 120), at(120, 20), at(120, 120)], [[255, 0, 0], [0, 255, 0], [0, 0, 255], [0, 255, 0]]);
    settle(&mut doc, None).unwrap();
    assert!(picture(&doc) == before);
    assert!(!doc.get(ObjRef::new(8, 0)).as_dict().unwrap().contains(b"Resources"), "the page's stays as it is");
}

/// Two pages that draw one form with a nested one may lend it the same thing, but not each its own: that is refused, and nothing
/// is changed.
#[test]
fn a_form_two_pages_lend_different_things_is_refused() {
    for (second, refused) in [("9 0 R", false), ("10 0 R", true)] {
        let page = |x: &str, contents: u32| {
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents {contents} 0 R /Resources << /XObject << /Outer 7 0 R /X {x} >> >> >>"
            )
            .into_bytes()
        };
        let square = |colour: &str| form("/Resources << >>", &format!("{colour} rg 0 0 40 40 re f")).into_bytes();
        let mut doc = pdf(vec![
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_vec(),
            page("9 0 R", 5),
            page(second, 6),
            stream("", b"/Outer Do 0 0 0 rg 200 200 20 20 re f"),
            stream("", b"/Outer Do"),
            stream("/Type /XObject /Subtype /Form /BBox [0 0 300 300] /Resources << /XObject << /Inner 8 0 R >> >>", b"/Inner Do"),
            stream("/Type /XObject /Subtype /Form /BBox [0 0 300 300]", b"/X Do"),
            square("1 0 0"),
            square("0 0 1"),
        ]);
        mark(&mut doc, 0, &[[190.0, 190.0, 230.0, 230.0]], "");
        let before = write_full(&doc, &SaveOptions::default()).unwrap();
        let applied = apply(&mut doc, None);
        assert_eq!(matches!(&applied, Err(RedactError::Refused(why)) if why.contains("page 2 draws a form")), refused, "{applied:?}");
        assert_eq!(applied.is_err(), refused, "{applied:?}");
        assert!(!refused || write_full(&doc, &SaveOptions::default()).unwrap() == before);
    }
}

/// A document where every name is in the one dictionary it belongs in is left as it is.
#[test]
fn a_document_without_borrowed_names_is_not_changed() {
    let mut doc = one_page(
        b"/Outer Do /Bare Do",
        "/XObject << /Outer 7 0 R /Bare 8 0 R >>",
        vec![
            stream(
                "/Type /XObject /Subtype /Form /BBox [0 0 300 300] /Resources << /XObject << /Bare 8 0 R >> /Font << /F1 5 0 R >> >>",
                b"/Bare Do",
            ),
            stream("/Type /XObject /Subtype /Form /BBox [0 0 300 300]", b"BT /F1 10 Tf 10 10 Td (text) Tj ET"),
        ],
    );
    let before = doc.modified_objects();
    settle(&mut doc, None).unwrap();
    assert_eq!(doc.modified_objects(), before);
}

/// Hidden layers are those the page does not show: the page's name for one is looked at first, and then the outer form's.
#[test]
fn a_layer_a_nested_form_takes_from_the_page_is_removed_when_it_is_off() {
    for (page, outer, gone) in [("9 0 R", "", true), ("9 0 R", "/O 10 0 R", true), ("10 0 R", "/O 9 0 R", false), ("", "/O 9 0 R", true)] {
        let named = if page.is_empty() { String::new() } else { format!("/O {page}") };
        let mut doc = one_page(
            b"/Outer Do",
            &format!("/XObject << /Outer 7 0 R >> /Properties << {named} >>"),
            vec![
                stream(
                    &format!("/Type /XObject /Subtype /Form /BBox [0 0 300 300] /Resources << /XObject << /In 8 0 R >> /Properties << {outer} >> >>"),
                    b"/In Do",
                ),
                stream("/Type /XObject /Subtype /Form /BBox [0 0 300 300]", b"/OC /O BDC 1 0 0 rg 10 10 77 77 re f EMC 0 0 1 rg 200 200 20 20 re f"),
                b"<< /Type /OCG /Name (Off) >>".to_vec(),
                b"<< /Type /OCG /Name (On) >>".to_vec(),
            ],
        );
        doc.update_dict(ObjRef::new(1, 0), |d| {
            let list = |nums: &[u32]| Object::Array(nums.iter().map(|n| Object::Ref(ObjRef::new(*n, 0))).collect());
            let config = Dict::from_iter([(b"OFF".to_vec(), list(&[9]))]);
            let layers = Dict::from_iter([(b"OCGs".to_vec(), list(&[9, 10])), (b"D".to_vec(), Object::Dict(config))]);
            d.set(b"OCProperties".to_vec(), Object::Dict(layers));
        })
        .unwrap();
        sanitize::remove_hidden(&mut doc, &[sanitize::Hidden::HiddenLayers]).unwrap();
        let bytes = write_full(&doc, &SaveOptions::default()).unwrap();
        let saved = Document::open(Arc::new(bytes)).unwrap();
        let has = |needle: &[u8]| {
            saved
                .scan_objects()
                .any(|(_, o)| matches!(&*o, Object::Stream(s) if s.decoded().is_ok_and(|d| d.windows(needle.len()).any(|w| w == needle))))
        };
        assert_eq!(has(b"77 77 re"), !gone, "page {page:?}, outer form {outer:?}");
        assert!(has(b"200 200 20 20 re"));
    }
}

/// A page left without resources does not take up pictures of the page tree that it did not show.
#[test]
fn a_page_left_with_no_resources_shows_no_more_than_before() {
    let mut doc = pdf(vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 /Resources << /XObject << /X 6 0 R >> >> >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R /Resources << /Pattern << /P 5 0 R >> >> >>".to_vec(),
        stream("", b"/X Do q /Pattern cs /P scn 100 200 40 40 re f Q"),
        stream(
            "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 9 9] /XStep 9 /YStep 9 /Resources << >>",
            b"1 0 0 rg 0 0 9 9 re f",
        ),
        form("/Resources << >>", "0 0 1 rg 0 0 40 40 re f").into_bytes(),
    ]);
    assert_eq!(middle(&shown(&doc, 0), [10.0, 10.0]), WHITE, "the page has resources of its own, and no such picture");
    mark(&mut doc, 0, &[[90.0, 190.0, 150.0, 250.0]], "");
    assert_eq!(apply(&mut doc, None).unwrap().patterns_removed, 1);
    assert_eq!(middle(&shown(&doc, 0), [10.0, 10.0]), WHITE);
}

/// An entry that is null, or an object the file does not have, is no `/Resources`: what the page then lends is shown, and goes
/// under a mark.
#[test]
fn a_form_whose_resources_are_null_takes_the_pages() {
    for resources in ["", "/Resources null", "/Resources 99 0 R"] {
        let mut doc = pdf(vec![
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R /Resources << /XObject << /Outer 5 0 R /X 7 0 R >> >> >>".to_vec(),
            stream("", b"/Outer Do"),
            form("/Resources << /XObject << /Inner 6 0 R >> >>", "/Inner Do").into_bytes(),
            form(resources, "q 1 0 0 1 100 100 cm /X Do Q").into_bytes(),
            form("/Resources << >>", "1 0 0 rg 0 0 20 20 re f").into_bytes(),
        ]);
        assert_eq!(middle(&shown(&doc, 0), [100.0, 100.0]), [255, 0, 0], "{resources}: shown");
        mark(&mut doc, 0, &[[90.0, 90.0, 130.0, 130.0]], "");
        let snapshot = Snapshot::capture(&doc, None).unwrap();
        let report = apply(&mut doc, None).unwrap();
        for r in &report.overlays {
            doc.set(*r, Object::Stream(Stream::from_raw(Dict::new(), Vec::new())));
        }
        let proof = snapshot.prove(&doc, None, &ProofOptions::default());
        assert!(proof.passed(), "{resources}: {}", proof.to_text());
        assert_eq!(middle(&shown(&doc, 0), [100.0, 100.0]), WHITE, "{resources}: redacted");
    }
}
