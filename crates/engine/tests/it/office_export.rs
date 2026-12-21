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
