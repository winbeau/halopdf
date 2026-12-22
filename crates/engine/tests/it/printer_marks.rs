//! Printer's marks around the printed pages: what they need room for, and the sheets they make.

use std::sync::Arc;

use halopdf_engine::print;
use halopdf_engine::{PrinterMarks, Session};

use crate::support::pdf;

fn open(bodies: &[&str]) -> (Session, halopdf_engine::DocId) {
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let id = s.open("marks.pdf", None, Arc::new(pdf::build(bodies, "")), None).unwrap();
    (s, id)
}

/// Printer marks that would widen a 14,400 pt page past the largest page a PDF can have are
/// refused before anything is printed, and the document stays as it was; without marks the same
/// page prints.
#[test]
fn marks_that_cannot_fit_fail_before_the_print_runs() {
    let (s, id) = open(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 14400 300] >>",
        "<< /Type /Page /Parent 2 0 R >>",
    ]);
    let before = s.get(id).unwrap().bytes.clone();
    let trim = PrinterMarks { bleed: false, registration: false, color_bars: false, page_info: false, ..PrinterMarks::default() };
    let settings = print::Settings { pages: vec![0], ..Default::default() };
    let checked = s.check_printer_marks(id, &[0], &trim);
    assert!(checked.is_err(), "{checked:?}");
    let printed = s.print_pdf_marked(id, &settings, Some(&trim));
    assert!(printed.is_err(), "{printed:?}");
    let doc = s.get(id).unwrap();
    assert!(Arc::ptr_eq(&doc.bytes, &before) && !doc.dirty, "the document is untouched");
    // Without marks the page prints.
    assert!(s.print_pdf_marked(id, &settings, None).is_ok());
}

/// #7158: a page shown portrait (crop box 400 × 600) inside a landscape media box. The marks need
/// room above and below it, so the print copy's page grows to the media box's width and 72 points
/// taller: 800 × 672, landscape. The sheets the print is laid out on follow the marked page, not
/// the page as the document shows it, so the job to a printer runs landscape too.
#[test]
fn marks_that_turn_a_page_landscape_turn_its_sheets_too() {
    let (s, id) = open(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 800 600] /CropBox [200 0 600 600] >>",
    ]);
    let sizes = [(400.0, 600.0)];
    let shown = &s.get(id).unwrap().info.pages[0];
    assert_eq!((shown.width, shown.height), (400.0, 600.0));
    let settings = print::Settings { pages: vec![0], ..Default::default() };
    let marks = PrinterMarks { color_bars: false, page_info: false, bleed: false, ..PrinterMarks::default() };

    let unmarked = print::layout(&sizes, &settings).unwrap();
    assert_eq!(print::cups_orientation(&unmarked), None, "the page itself prints portrait");
    let marked_sizes = s.check_printer_marks(id, &settings.pages, &marks).unwrap();
    assert_eq!(marked_sizes.len(), 1);
    assert!(
        (marked_sizes[0].0 - 800.0).abs() < 0.01 && (marked_sizes[0].1 - 672.0).abs() < 0.01,
        "the marks widen the page's print copy: {marked_sizes:?}"
    );
    let marked = print::layout(&marked_sizes, &settings).unwrap();
    assert_eq!(print::cups_orientation(&marked), Some(("orientation-requested".to_string(), "4".to_string())), "the marked sheet runs landscape");
    // The print itself is drawn on that sheet.
    let printed = s.print_pdf_marked(id, &settings, Some(&marks)).unwrap();
    let mut again = Session::new();
    let sheets = again.open("sheets.pdf", None, Arc::new(printed), None).unwrap();
    let sheet = &again.get(sheets).unwrap().info.pages[0];
    assert!(sheet.width > sheet.height, "{} x {}", sheet.width, sheet.height);
}
