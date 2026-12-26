//! Recognizing a scan whose text runs in several directions, some of it across other text: every row becomes a paragraph along its
//! text, on the page as it is, turned, straightened while it was read, saved and opened again. The pages are drawn here.

use std::sync::Arc;

use halopdf_engine::ocr::OcrSettings;
use halopdf_engine::{DocId, Edit, ImageResolution, Session, TextBlock, Tilted, export};
use halopdf_testkit::Pdf;

const DPI: f64 = 200.0;
/// Of the page, in points.
const SIZE: [f64; 2] = [600.0, 440.0];

/// A row of text: what it says, where its baseline starts (points from the top left), how much it falls and its size.
type Row = (&'static str, [f64; 2], f64, f64);

const TEXT: [Row; 4] = [
    ("The meeting starts at nine in the hall", [60.0, 60.0], 0.0, 18.0),
    ("Bring the signed papers and a copy", [60.0, 100.0], 0.0, 18.0),
    ("Rooms are on the third floor", [60.0, 140.0], 0.0, 18.0),
    ("The last train leaves at seven", [60.0, 180.0], 0.0, 18.0),
];

/// `rows` in black and `under` them others in grey, all turned by `askew` around the middle, as a PDF of one picture.
fn scan(rows: &[Row], under: &[Row], askew: f64) -> Arc<Vec<u8>> {
    let (sin, cos) = askew.to_radians().sin_cos();
    let row = |(text, [x, y], falls, size): &Row| {
        let (x, y) = (x - 0.5 * SIZE[0], y - 0.5 * SIZE[1]);
        let (x, y) = (0.5 * SIZE[0] + x * cos - y * sin, 0.5 * SIZE[1] + x * sin + y * cos);
        let (s, c) = (falls + askew).to_radians().sin_cos();
        format!("/F1 {size} Tf {c:.6} {:.6} {s:.6} {c:.6} {x:.3} {:.3} Tm ({text}) Tj\n", -s, SIZE[1] - y)
    };
    let all = |rows: &[Row]| rows.iter().map(row).collect::<String>();
    let content = format!("BT 0.55 g\n{}0.08 g\n{}ET", all(under), all(rows));
    let bytes = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj(format!("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 {} {}] >>", SIZE[0], SIZE[1]))
        .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>")
        .stream("", content.as_bytes())
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        .build();
    let mut session = Session::new();
    let id = session.open("text.pdf", None, Arc::new(bytes), None).unwrap();
    let png = export::Exporter::new(session.get(id).unwrap()).png(0, DPI).unwrap();
    session.create_from_images_with_resolution(&[("scan.png".into(), png)], ImageResolution::Dpi(DPI)).unwrap()
}

/// The paragraphs of the page and where each lies in the page as it is shown.
fn shown(session: &Session, id: DocId) -> Vec<(TextBlock, Tilted)> {
    let doc = session.get(id).unwrap();
    let info = doc.info.pages[0].clone();
    doc.text_blocks(0).iter().map(|block| (block.clone(), block.frame.mapped(|[x, y]| info.user_to_view_f64(x, y)))).collect()
}

/// That one of `blocks` is `row`, along it.
fn is_there(blocks: &[(TextBlock, Tilted)], (text, at, falls, size): &Row, how: &str) {
    let (sin, cos) = falls.to_radians().sin_cos();
    let line = Tilted { origin: *at, along: [cos, sin], down: [-sin, cos], size: [0.0; 2] };
    let on_it = |frame: &Tilted| {
        let middle = line.own(frame.centre());
        line.degrees_to(frame).abs() < 1.0 && (middle[1] + 0.36 * size).abs() < 0.25 * size && middle[0] > 0.0
    };
    let found = blocks.iter().filter(|(block, frame)| block.editor_text == *text && on_it(frame)).count();
    let lie: Vec<_> = blocks.iter().map(|(block, frame)| (&block.editor_text, line.degrees_to(frame), line.own(frame.centre()))).collect();
    assert_eq!(found, 1, "{how}: {text:?} falling by {falls}, of {lie:.1?}");
}

fn reopened(session: &mut Session, id: DocId) -> (Session, DocId) {
    let bytes = session.save_bytes(id).unwrap();
    let mut again = Session::new();
    let id = again.open("saved.pdf", None, bytes, None).unwrap();
    (again, id)
}

#[test]
fn rows_in_every_direction_become_paragraphs_along_their_text() {
    let turned: [Row; 5] = [
        ("Falling by fifteen", [300.0, 210.0], 15.0, 18.0),
        ("Rising by thirty five", [60.0, 390.0], -35.0, 18.0),
        ("Down the right side", [560.0, 60.0], 90.0, 18.0),
        ("Up the left side", [40.0, 380.0], -90.0, 18.0),
        ("Turned upside down", [520.0, 400.0], 180.0, 18.0),
    ];
    let rows = [&TEXT[..], &turned].concat();
    let picture = scan(&rows, &[], 0.0);
    for quarters in [0, 1] {
        let mut session = Session::new();
        let id = session.open("scan.pdf", None, picture.clone(), None).unwrap();
        // Each row on the page as it is shown.
        let rows: Vec<Row> = if quarters == 0 {
            rows.clone()
        } else {
            session.apply(id, Edit::RotatePages { pages: vec![0], degrees: 90 }).unwrap();
            rows.iter().map(|(text, [x, y], falls, size)| (*text, [SIZE[1] - y, *x], falls + 90.0, *size)).collect()
        };
        session.recognize_text(id, &[], OcrSettings::default()).unwrap();
        rows.iter().for_each(|row| is_there(&shown(&session, id), row, &format!("turned {quarters}")));
        assert_eq!(shown(&session, id).len(), rows.len());
        let (session, id) = reopened(&mut session, id);
        rows.iter().for_each(|row| is_there(&shown(&session, id), row, &format!("turned {quarters}, opened again")));
    }
}

/// Rows with a watermark across them are read whole and one after the other; the watermark comes after them, each copy by itself.
#[test]
fn text_under_a_watermark_is_copied_without_it() {
    let marks: Vec<Row> =
        [[60.0, 200.0], [230.0, 230.0], [400.0, 260.0], [120.0, 380.0], [330.0, 400.0]].map(|at| ("SAMPLE 2026", at, -35.0, 26.0)).to_vec();
    let mut session = Session::new();
    let id = session.open("scan.pdf", None, scan(&TEXT, &marks, 0.0), None).unwrap();
    session.recognize_text(id, &[], OcrSettings { native_text_only: true, ..Default::default() }).unwrap();
    let blocks = shown(&session, id);
    let said: Vec<&str> = blocks.iter().map(|(block, _)| block.editor_text.as_str()).collect();
    assert_eq!(said, [TEXT.map(|row| row.0).to_vec(), vec!["SAMPLE 2026"; 5]].concat());
    TEXT.iter().for_each(|row| is_there(&blocks, row, "text"));
    let one_by_one =
        |at: &Row| blocks[4..].iter().map(|(_, frame)| (frame.centre()[0] - at.1[0]).hypot(frame.centre()[1] - at.1[1])).fold(f64::MAX, f64::min);
    assert!(marks.iter().all(|mark| one_by_one(mark) < 90.0), "{blocks:?}");
}

/// A page scanned askew: its rows lie askew too, whether or not it is straightened to be read.
#[test]
fn straightening_a_page_to_read_it_leaves_its_rows_where_they_are() {
    let picture = scan(&TEXT, &[], 3.0);
    for deskew in [false, true] {
        let mut session = Session::new();
        let id = session.open("scan.pdf", None, picture.clone(), None).unwrap();
        session.recognize_text(id, &[], OcrSettings { deskew, ..Default::default() }).unwrap();
        let (sin, cos) = 3f64.to_radians().sin_cos();
        for (text, [x, y], falls, size) in TEXT {
            let (x, y) = (x - 0.5 * SIZE[0], y - 0.5 * SIZE[1]);
            let at = [0.5 * SIZE[0] + x * cos - y * sin, 0.5 * SIZE[1] + x * sin + y * cos];
            is_there(&shown(&session, id), &(text, at, falls + 3.0, size), &format!("deskew {deskew}"));
        }
    }
}
