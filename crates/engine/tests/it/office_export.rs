//! Office export reads forms nested as deeply as the renderer draws them, and says which pages
//! drew forms past its limits.

use std::sync::Arc;

use halopdf_engine::Session;
use halopdf_engine::compare::{MAX_FORM_DEPTH, OfficeFormat};

use crate::support::pdf;

/// One page per entry of `depths`: the page draws "Head", then a chain of that many forms, the
/// last of which draws "TAIL".
fn nested_forms(depths: &[usize]) -> Vec<u8> {
    let mut bodies: Vec<Vec<u8>> =
        vec![b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(), Vec::new(), b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec()];
    let mut kids = Vec::new();
    for &depth in depths {
        // The object number of D1, D2 and so on.
        let first = bodies.len() + 1;
        let xobjects: String = (1..=depth).map(|i| format!("/D{i} {} 0 R ", first + i - 1)).collect();
        let resources = format!("<< /Font << /F1 3 0 R >> /XObject << {xobjects}>> >>");
        for i in 1..=depth {
            let body = if i == depth { "BT /F1 24 Tf 20 150 Td (TAIL) Tj ET".to_string() } else { format!("/D{} Do", i + 1) };
            bodies.push(pdf::stream(&format!("/Type /XObject /Subtype /Form /BBox [0 0 200 300] /Resources {resources}"), body));
        }
        bodies.push(pdf::stream("", "BT /F1 24 Tf 20 250 Td (Head) Tj ET /D1 Do"));
        bodies.push(format!("<< /Type /Page /Parent 2 0 R /Contents {} 0 R /Resources {resources} >>", bodies.len()).into_bytes());
        kids.push(format!("{} 0 R", bodies.len()));
    }
    bodies[1] = format!("<< /Type /Pages /Kids [{}] /Count {} /MediaBox [0 0 200 300] >>", kids.join(" "), kids.len()).into_bytes();
    pdf::build(&bodies, "")
}

/// #3120: export reads forms as deeply nested as the renderer draws them (13 used to lose their
/// text), and its result says which pages draw forms past that, whose text is missing.
#[test]
fn exporting_office_files_says_which_pages_left_form_text_out() {
    let mut s = Session::new();
    let deep = s.open("deep.pdf", None, Arc::new(nested_forms(&[13, MAX_FORM_DEPTH + 1, MAX_FORM_DEPTH])), None).unwrap();
    for format in [OfficeFormat::Html, OfficeFormat::Docx] {
        let export = s.get(deep).unwrap().export_office_checked(format);
        assert_eq!(export.truncated_pages, [1], "{format:?}");
        assert!(!export.bytes.is_empty());
    }
    let html = String::from_utf8(s.get(deep).unwrap().export_office_checked(OfficeFormat::Html).bytes).unwrap();
    let tails: Vec<usize> = html.split("<hr>").map(|page| page.matches("TAIL").count()).collect();
    assert_eq!(tails, [1, 0, 1], "{html}");
    assert_eq!(html.matches("Head").count(), 3, "{html}");

    let fine = s.open("fine.pdf", None, Arc::new(nested_forms(&[13])), None).unwrap();
    let export = s.get(fine).unwrap().export_office_checked(OfficeFormat::Html);
    assert!(export.truncated_pages.is_empty(), "{:?}", export.truncated_pages);
    assert!(String::from_utf8(export.bytes).unwrap().contains("TAIL"));
}

/// A page's boxes, arrows and lines are shapes on the slide, in their colours and places: under the
/// text that stands on them. The page's own paper isn't one, and what a clip hides isn't either.
#[test]
fn exporting_to_powerpoint_keeps_the_shapes_a_page_draws() {
    let commands = "1 1 1 rg 0 0 200 300 re f \
        q 0.2 0.4 0.8 rg 20 200 100 50 re f Q \
        q 1 0 0 1 10 0 cm 2 w 1 0 0 RG 20 100 m 60 160 l 100 100 l s Q \
        q /Half gs 0 g 130 200 40 40 re f Q \
        q 20 20 50 50 re W n 0 1 0 rg 0 0 200 300 re f 0 0 1 rg 120 120 30 30 re f Q \
        /Pattern cs /P1 scn 150 20 30 30 re f \
        BT /F1 14 Tf 1 1 1 rg 30 220 Td (On blue) Tj ET /Fm Do";
    let page = "<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> \
        /ExtGState << /Half << /ca 0.5 >> >> /XObject << /Fm 6 0 R >> >> >>";
    let bodies: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 300] >>".to_vec(),
        page.as_bytes().to_vec(),
        pdf::stream("", commands),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
        // In a form of its own size, moved and made half as large: a circle's quarter.
        pdf::stream(
            "/Type /XObject /Subtype /Form /BBox [0 0 100 100] /Matrix [0.5 0 0 0.5 140 120]",
            "1 0.5 0 rg 0 0 m 0 55 45 100 100 100 c 100 0 l h f",
        ),
    ];
    let mut s = Session::new();
    let id = s.open("shapes.pdf", None, Arc::new(pdf::build(&bodies, "")), None).unwrap();
    let export = s.get(id).unwrap().export_office_checked(OfficeFormat::Pptx);
    assert!(export.truncated_pages.is_empty());
    let mut package = halopdf_zip_read(&export.bytes);
    let slide = package("ppt/slides/slide1.xml");
    let colours = |hex: &str| slide.matches(&format!("<a:srgbClr val=\"{hex}\"/>")).count();
    let place = |x: i64, y: i64, w: i64, h: i64| {
        let [x, y, w, h] = [x, y, w, h].map(|v| v * 12_700);
        slide.contains(&format!("<a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/>"))
    };
    assert!(colours("3366CC") == 1 && place(20, 50, 100, 50), "the blue box: {slide}");
    assert!(colours("FF0000") == 1 && place(30, 140, 80, 60) && slide.contains("w=\"25400\""), "the red outline, two points wide");
    assert!(colours("808080") == 1, "half black on white");
    assert!(colours("00FF00") == 1 && place(20, 230, 50, 50), "cut to the clip");
    assert!(colours("0000FF") == 0, "hidden by the clip");
    assert!(colours("FF8000") == 1 && place(140, 130, 50, 50), "inside a form");
    assert_eq!(slide.matches("<a:custGeom>").count(), 2, "the triangle and the quarter; the others are plain boxes");
    let (shape, text) = (slide.find("3366CC").unwrap(), slide.find("On blue").unwrap());
    assert!(shape < text, "the text stands on the box");
}

/// Reads parts of a package by name.
fn halopdf_zip_read(bytes: &[u8]) -> impl FnMut(&str) -> String {
    let mut archive = halopdf_zip::Archive::open_owned(bytes.to_vec(), halopdf_zip::Limits { max_entries: 1000, max_total_bytes: 1 << 26 }).unwrap();
    move |name| String::from_utf8(archive.read(name, 1 << 24).unwrap().unwrap()).unwrap()
}

/// Chinese letters name a font that has them, of the kind the page is set in: without one some
/// programs leave them blank.
#[test]
fn exported_chinese_text_names_a_chinese_font() {
    let cid = |name: &str| {
        format!(
            "<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H /ToUnicode 7 0 R /DescendantFonts [<< /Type /Font \
             /Subtype /CIDFontType0 /BaseFont /{name} /CIDSystemInfo << /Registry (Adobe) /Ordering (GB1) /Supplement 2 >> /DW 1000 >>] >>"
        )
    };
    // Each code is the letter's own number.
    let to_unicode = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapType 2 def \
        1 begincodespacerange <0000> <FFFF> endcodespacerange 2 beginbfchar <57CE> <57CE> <5E02> <5E02> endbfchar \
        2 beginbfchar <56FE> <56FE> <4E66> <4E66> endbfchar endcmap end end";
    let bodies: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 300] >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> >>".to_vec(),
        pdf::stream("", "BT /F1 14 Tf 30 220 Td <57CE5E02> Tj ET BT /F2 14 Tf 30 120 Td <56FE4E66> Tj ET"),
        cid("STSong-Light").into_bytes(),
        cid("STHeiti-Regular").into_bytes(),
        pdf::stream("", to_unicode),
    ];
    let mut s = Session::new();
    let id = s.open("zh.pdf", None, Arc::new(pdf::build(&bodies, "")), None).unwrap();
    let document = s.get(id).unwrap();
    let slide = halopdf_zip_read(&document.export_office(OfficeFormat::Pptx))("ppt/slides/slide1.xml");
    let word = halopdf_zip_read(&document.export_office(OfficeFormat::Docx))("word/document.xml");
    for (text, font) in [("城市", "SimSun"), ("图书", "Microsoft YaHei")] {
        let run = |xml: &str, from: &str| {
            xml.get(xml[..xml.find(text).unwrap_or_else(|| panic!("{text}: {xml}"))].rfind(from).unwrap()..xml.find(text).unwrap())
                .unwrap()
                .to_owned()
        };
        assert!(run(&slide, "<a:r>").contains(&format!("<a:ea typeface=\"{font}\"")), "{slide}");
        assert!(run(&word, "<w:r>").contains(&format!("w:eastAsia=\"{font}\"")), "{word}");
    }
}

/// A picture a clip hides a part of is cropped the same on the slide.
#[test]
fn exporting_to_powerpoint_crops_pictures_as_the_page_does() {
    let bodies: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 300] >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /XObject << /Im 5 0 R >> >> >>".to_vec(),
        pdf::stream("", "q 45 100 75 80 re W n 100 0 0 80 20 100 cm /Im Do Q"),
        pdf::stream(
            "/Type /XObject /Subtype /Image /Width 2 /Height 2 /ColorSpace /DeviceRGB /BitsPerComponent 8",
            [200u8, 0, 0, 0, 200, 0, 0, 0, 200, 90, 90, 90],
        ),
    ];
    let mut s = Session::new();
    let id = s.open("crop.pdf", None, Arc::new(pdf::build(&bodies, "")), None).unwrap();
    let slide = halopdf_zip_read(&s.get(id).unwrap().export_office(OfficeFormat::Pptx))("ppt/slides/slide1.xml");
    assert!(slide.contains("<a:srcRect l=\"25000\" t=\"0\" r=\"0\" b=\"0\"/>"), "{slide}");
    let points = |v: i64| v * 12_700;
    assert!(
        slide.contains(&format!("<a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/>", points(45), points(120), points(75), points(80))),
        "{slide}"
    );
}
