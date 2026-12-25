//! What a page shows by a name from a second resource dictionary is there for all that works on the page: printed, moved, taken to
//! another file, read as text and edited. A form without `/Resources` has the names of the form that draws it and the page's; a page
//! with an empty dictionary has the pictures of the page tree. (Redaction has tests of its own.)

use std::sync::Arc;

use halopdf_cos::{Dict, Document, ObjRef, Object, SaveOptions, Stream, write_full};
use halopdf_edit::{ImageChange, change_image, page_images, reading_blocks, reading_images};
use halopdf_print::{Layout, Settings, SizeMode, impose};
use halopdf_render::{PageRenderer, RenderConfig, RenderRequest};

use crate::support::pdf;

const SIDE: usize = 200;
const WHITE: [u8; 3] = [255; 3];

/// Pages alike. Each draws a form that draws one without `/Resources`, and that shows a red picture and a word by names of the
/// page's, and a blue square by one of the outer form's. The last page's dictionary is empty: it has the pictures of the page tree,
/// and shows the word in a font that stands in.
const PAGES: usize = 3;

fn file() -> Vec<u8> {
    file_with("")
}

/// `resources` is what the innermost form has for an entry of its own.
fn file_with(resources: &str) -> Vec<u8> {
    let names = |outer: u32| format!("/XObject << /Outer {outer} 0 R /Red 9 0 R >> /Font << /F1 11 0 R >>");
    let page = |resources: &str| {
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 6 0 R /Resources << {resources} >> >>").into_bytes()
    };
    let form = "/Type /XObject /Subtype /Form /BBox [0 0 200 200]";
    let outer = || pdf::stream(&format!("{form} /Resources << /XObject << /Inner 8 0 R /Blue 10 0 R >> >>"), "/Inner Do");
    let bodies = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!("<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 /Resources << {} >> >>", names(12)).into_bytes(),
        page(&names(7)),
        page(&names(12)),
        page(""),
        pdf::stream("", "/Outer Do"),
        outer(),
        pdf::stream(
            &format!("{form} {resources}"),
            "q 40 0 0 40 20 140 cm /Red Do Q q 40 0 0 40 80 140 cm /Blue Do Q BT /F1 24 Tf 20 40 Td (Nested) Tj ET",
        ),
        pdf::stream("/Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceRGB", [255u8, 0, 0]),
        pdf::stream("/Type /XObject /Subtype /Form /BBox [0 0 1 1] /Resources << >>", "0 0 1 rg 0 0 1 1 re f"),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".to_vec(),
        outer(),
    ];
    pdf::build(&bodies, "")
}

fn open(bytes: Vec<u8>) -> Document {
    Document::open(Arc::new(bytes)).unwrap()
}

/// A page at one pixel to a point, by rows from the top.
fn shown(bytes: Vec<u8>, page: usize) -> Vec<[u8; 4]> {
    let image = PageRenderer::new(Arc::new(bytes), RenderConfig::default()).render(RenderRequest { page, scale: 1.0, ..Default::default() });
    assert!(image.error.is_none(), "{:?}", image.error);
    assert_eq!((image.width as usize, image.height as usize), (SIDE, SIDE));
    image.rgba.as_chunks::<4>().0.to_vec()
}

fn saved(doc: &Document, page: usize) -> Vec<[u8; 4]> {
    shown(write_full(doc, &SaveOptions::default()).unwrap(), page)
}

/// The middles of the two squares, and whether there is ink where the word is.
fn parts(page: &[[u8; 4]]) -> ([[u8; 3]; 2], bool) {
    let at = |x: usize, y: usize| [0, 1, 2].map(|channel| page[(SIDE - 1 - y) * SIDE + x][channel]);
    ([at(40, 160), at(100, 160)], (20..110).any(|x| (38..60).any(|y| at(x, y) != WHITE)))
}

const ALL: ([[u8; 3]; 2], bool) = ([[255, 0, 0], [0, 0, 255]], true);

#[test]
fn a_page_shows_and_prints_what_it_names_in_either_dictionary() {
    let doc = open(file());
    for page in 0..PAGES {
        assert_eq!(parts(&shown(file(), page)), ALL, "page {page}");
        let settings = Settings { layout: Layout::Size(SizeMode::Actual), pages: vec![page], paper: (200.0, 200.0), ..Settings::default() };
        assert_eq!(parts(&shown(impose(&doc, &settings).unwrap(), 0)), ALL, "page {page} printed");
    }
}

#[test]
fn a_page_keeps_it_when_pages_move_or_go_to_another_file() {
    let doc = open(file());
    let before: Vec<_> = (0..PAGES).map(|page| shown(file(), page)).collect();

    let mut moved = doc.clone();
    halopdf_organize::move_pages(&mut moved, &[1], 0).unwrap();
    assert!([1, 0, 2].into_iter().enumerate().all(|(at, page)| saved(&moved, at) == before[page]), "moved");

    let mut deleted = doc.clone();
    halopdf_organize::delete_pages(&mut deleted, &[0]).unwrap();
    assert!((1..PAGES).all(|page| saved(&deleted, page - 1) == before[page]), "the first page deleted");

    for page in 0..PAGES {
        assert_eq!(parts(&saved(&halopdf_organize::extract_pages(&doc, &[page]).unwrap(), 0)), ALL, "page {page} extracted");

        // As a picture on a page that has names of its own for the same things.
        let mut other = open(file());
        let (form, size) = halopdf_organize::page_as_form(&mut other, &doc, page).unwrap();
        assert_eq!(size, (200.0, 200.0));
        let blue = ObjRef::new(10, 0);
        let forms = [("Red", blue), ("F1", blue), ("Placed", form)].map(|(name, r)| (name.as_bytes().to_vec(), Object::Ref(r)));
        let resources = Dict::from_iter([(b"XObject".to_vec(), Object::Dict(Dict::from_iter(forms)))]);
        let contents = other.add(Object::Stream(Stream::flate(Dict::new(), b"/Placed Do")));
        let first = halopdf_organize::pages(&other).unwrap()[0].obj;
        other
            .update_dict(first, |d| {
                d.set(b"Contents".to_vec(), Object::Ref(contents));
                d.set(b"Resources".to_vec(), Object::Dict(resources));
            })
            .unwrap();
        assert_eq!(parts(&saved(&other, 0)), ALL, "page {page} placed on another");
    }
}

#[test]
fn text_and_pictures_with_borrowed_names_are_read_as_shown() {
    let doc = open(file());
    for page in 0..PAGES {
        let blocks = reading_blocks(&doc, page).unwrap();
        assert_eq!(blocks.iter().map(|block| block.text.as_str()).collect::<Vec<_>>(), ["Nested"], "page {page}");
        assert_eq!(blocks[0].base_font == "Courier", page < 2, "page {page}: {}", blocks[0].base_font);
        assert_eq!(reading_images(&doc, page).unwrap().iter().filter(|image| image.name == "Red").count(), 1, "page {page}");
    }
}

/// An entry that is null, or an object the file does not have, is no `/Resources`, for what is shown and all else.
#[test]
fn a_form_whose_resources_are_null_has_none() {
    for resources in ["/Resources null", "/Resources 99 0 R"] {
        let doc = open(file_with(resources));
        for page in 0..PAGES {
            assert!(shown(file_with(resources), page) == shown(file(), page), "{resources}, page {page}");
            let blocks = reading_blocks(&doc, page).unwrap();
            assert_eq!(blocks.iter().map(|block| block.text.as_str()).collect::<Vec<_>>(), ["Nested"], "{resources}, page {page}");
            assert_eq!(blocks[0].base_font == "Courier", page < 2, "{resources}, page {page}: {}", blocks[0].base_font);
            assert_eq!(parts(&saved(&halopdf_organize::extract_pages(&doc, &[page]).unwrap(), 0)), ALL, "{resources}, page {page} extracted");
        }
    }

    // Drawn by the page itself, it uses what the page lists: a page taken out keeps that.
    let form = "/Type /XObject /Subtype /Form /BBox [0 0 200 200]";
    let page_form = |resources: &str| {
        open(pdf::build(
            &[
                b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
                b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /XObject << /Form 5 0 R /Box 6 0 R /Unused 7 0 R >> >> >>".to_vec(),
                pdf::stream("", "/Form Do"),
                pdf::stream(&format!("{form} {resources}"), "/Box Do"),
                pdf::stream(&format!("{form} /Resources << >>"), "1 0 0 rg 20 140 40 40 re f"),
                pdf::stream(&format!("{form} /Resources << >>"), "0 1 0 rg 0 0 200 200 re f"),
            ],
            "",
        ))
    };
    for resources in ["", "/Resources null", "/Resources 99 0 R"] {
        let taken = halopdf_organize::extract_pages(&page_form(resources), &[0]).unwrap();
        assert_eq!(parts(&saved(&taken, 0)).0[0], [255, 0, 0], "{resources}");
    }
}

/// A form in it that has no resources would find the page's names, once these stand in for the group's.
#[test]
fn artwork_with_a_form_that_borrows_its_names_is_not_ungrouped_over_the_pages() {
    let form = "/Type /XObject /Subtype /Form /BBox [0 0 200 200]";
    for (resources, refused) in [("", true), ("/Resources null", true), ("/Resources << /XObject << /Box 7 0 R >> >>", false)] {
        let mut doc = open(pdf::build(
            &[
                b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
                b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /XObject << /Art 5 0 R /Box 8 0 R >> >> >>"
                    .to_vec(),
                pdf::stream("", "/Art Do"),
                pdf::stream(&format!("{form} /Resources << /XObject << /Inner 6 0 R /Box 7 0 R >> >>"), "/Inner Do"),
                pdf::stream(&format!("{form} {resources}"), "/Box Do"),
                pdf::stream(&format!("{form} /Resources << >>"), "1 0 0 rg 20 140 40 40 re f"),
                pdf::stream(&format!("{form} /Resources << >>"), "0 1 0 rg 20 140 40 40 re f"),
            ],
            "",
        ));
        let before = saved(&doc, 0);
        assert_eq!(parts(&before).0[0], [255, 0, 0], "{resources}");
        let done = change_image(&mut doc, 0, 0, &ImageChange::Ungroup);
        assert_eq!(done.is_err(), refused, "{resources}: {:?}", done.err());
        assert!(saved(&doc, 0) == before, "{resources}: it looks as before");
    }
}

/// Pages that lend one form different things can be printed one by one. Together they are refused, saying why.
#[test]
fn pages_that_lend_a_form_different_things_are_not_printed_as_one() {
    let doc = open(file());
    let settings = |pages: &[usize]| Settings { layout: Layout::Size(SizeMode::Actual), pages: pages.to_vec(), ..Settings::default() };
    assert!(impose(&doc, &settings(&[0, 1])).is_ok());
    let refused = impose(&doc, &settings(&[0, 1, 2])).unwrap_err().to_string();
    assert!(refused.starts_with("page 3 draws a form that takes a name from the page's resources"), "{refused}");
}

/// The page's own copy of a picture is deleted, and the one in a form that takes it from the page's resources stays.
#[test]
fn deleting_a_picture_leaves_the_one_a_form_borrows() {
    for page in 0..PAGES {
        let mut doc = open(file());
        let contents = doc.add(Object::Stream(Stream::flate(Dict::new(), b"/Outer Do q 40 0 0 40 140 20 cm /Red Do Q")));
        let obj = halopdf_organize::pages(&doc).unwrap()[page].obj;
        doc.update_dict(obj, |d| d.set(b"Contents".to_vec(), Object::Ref(contents))).unwrap();
        assert_eq!(saved(&doc, page)[(SIDE - 1 - 40) * SIDE + 160][..3], [255, 0, 0]);
        let picture = page_images(&doc, page).unwrap().iter().rposition(|image| !image.is_form).unwrap();
        change_image(&mut doc, page, picture, &ImageChange::Delete).unwrap();
        assert!((0..PAGES).all(|other| saved(&doc, other) == shown(file(), other)), "page {page}");
    }
}

/// A page that draws a form, which draws one without `/Resources` with `drawn` for content. `named` are the page's resources but for
/// its forms, and `forms` more of these.
fn borrowing(named: &str, forms: &str, group: &str, drawn: &str, more: Vec<u8>) -> Document {
    let form = "/Type /XObject /Subtype /Form /BBox [0 0 200 200]";
    open(pdf::build(
        &[
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /XObject << /Top 5 0 R {forms} >> {named} >> >>"
            )
            .into_bytes(),
            pdf::stream("", "/Top Do"),
            pdf::stream(&format!("{form} {group} /Resources << /XObject << /Outer 6 0 R >> >>"), "/Outer Do"),
            pdf::stream(&format!("{form} /Resources << /XObject << /Inner 7 0 R >> >>"), "/Inner Do"),
            pdf::stream(form, drawn),
            more,
        ],
        "",
    ))
}

#[test]
fn a_borrowed_drawing_can_be_measured() {
    let line = pdf::stream("/Type /XObject /Subtype /Form /BBox [0 0 200 200] /Resources << >>", "10 20 m 110 20 l S");
    let doc = borrowing("", "/Line 8 0 R", "", "/Line Do", line);
    let found: Vec<_> = halopdf_measure::snap::geometry(&doc, 0).unwrap().segments().collect();
    assert_eq!(found, [[[10.0, 20.0], [110.0, 20.0]]]);
}

#[test]
fn a_borrowed_picture_is_as_large_as_it_is_drawn() {
    let picture = pdf::stream("/Type /XObject /Subtype /Image /Width 100 /Height 100 /BitsPerComponent 1 /ColorSpace /DeviceGray", [0u8; 1300]);
    let doc = borrowing("", "/Picture 8 0 R", "", "q 72 0 0 72 10 10 cm /Picture Do Q", picture);
    let page = halopdf_organize::pages(&doc).unwrap()[0].obj;
    let sizes = halopdf_optimize::effective_resolutions(&doc, &[page]);
    assert_eq!(sizes.get(&ObjRef::new(8, 0)).map(|ppi| ppi.round()), Some(100.0), "{sizes:?}");
}

/// Taken out of its group, what blends would blend with the page.
#[test]
fn a_group_with_a_borrowed_blend_mode_inside_is_not_ungrouped() {
    for (mode, refused) in [("Multiply", true), ("Normal", false)] {
        let named = format!("/ExtGState << /Mode << /BM /{mode} >> >>");
        let mut doc = borrowing(&named, "", "/Group << /S /Transparency >>", "/Mode gs 0 0 50 50 re f", b"null".to_vec());
        let done = change_image(&mut doc, 0, 0, &ImageChange::Ungroup);
        let said = done.as_ref().err().map(ToString::to_string).unwrap_or_default();
        assert_eq!(said.contains("blend modes inside"), refused, "{mode}: {said}");
        assert_eq!(done.is_err(), refused, "{mode}: {said}");
    }
}
