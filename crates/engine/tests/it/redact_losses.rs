//! Applying redaction marks takes comments, links, form fields and some pictures and drawings whole
//! though a mark only touches them: the user hears of each before confirming.

use std::sync::Arc;

use halopdf_engine::{Edit, NewAnnotation, RedactionLosses, Session, Shape, Style};

use crate::support::pdf;

/// A page, 300 × 200, with a highlight, a reply to it far away, two links, two text fields, a
/// picture in a format that can't be cleared in part and a broad line.
fn busy_page() -> Vec<u8> {
    let content = "q 100 0 0 60 100 120 cm /Im Do Q 12 w 20 60 m 280 60 l S";
    let bodies: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [9 0 R 10 0 R] >> >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 200] >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /XObject << /Im 11 0 R >> >> \
          /Annots [5 0 R 6 0 R 7 0 R 8 0 R 9 0 R 10 0 R] >>"
            .to_vec(),
        pdf::stream("", content),
        b"<< /Type /Annot /Subtype /Highlight /Rect [20 20 80 30] /QuadPoints [20 30 80 30 20 20 80 20] /Contents (too high) >>".to_vec(),
        b"<< /Type /Annot /Subtype /Text /Rect [270 180 290 200] /IRT 5 0 R /Contents (agreed) >>".to_vec(),
        b"<< /Type /Annot /Subtype /Link /Rect [30 20 60 30] /A << /S /URI /URI (https://example.org) >> >>".to_vec(),
        b"<< /Type /Annot /Subtype /Link /Rect [200 20 260 30] /A << /S /URI /URI (https://example.com) >> >>".to_vec(),
        b"<< /Type /Annot /Subtype /Widget /FT /Tx /T (applicant) /V (Lee) /Rect [60 20 120 32] >>".to_vec(),
        b"<< /Type /Annot /Subtype /Widget /FT /Tx /T (date) /V (2026) /Rect [200 150 260 162] >>".to_vec(),
        pdf::stream(
            "/Type /XObject /Subtype /Image /Width 8 /Height 8 /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /JPXDecode",
            b"\0\0\0\x0CjP  ",
        ),
    ];
    pdf::build(&bodies, "")
}

fn open(marks: &[[f64; 4]]) -> (Session, halopdf_engine::DocId) {
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let id = s.open("busy.pdf", None, Arc::new(busy_page()), None).unwrap();
    for [x0, y0, x1, y1] in marks {
        let shape = Shape::Redact { quads: vec![[*x0, *y1, *x1, *y1, *x0, *y0, *x1, *y0]], overlay: String::new(), look: Default::default() };
        let style = Style::default_for(&shape);
        s.apply(id, Edit::AddAnnotation(NewAnnotation { page: 0, shape, style, contents: String::new(), author: "Reviewer".into() })).unwrap();
    }
    (s, id)
}

#[test]
fn what_redacting_takes_whole_is_told_before_it_is_done() {
    // Over a corner of the highlight, the first link and the first field; the middle of the line;
    // a corner of the picture.
    let (mut s, id) = open(&[[50.0, 22.0, 70.0, 28.0], [140.0, 50.0, 160.0, 62.0], [90.0, 110.0, 120.0, 140.0]]);
    let undo = s.get(id).unwrap().can_undo();
    let before = s.get(id).unwrap().bytes.clone();
    let told = s.redaction_losses(id).unwrap();
    assert_eq!(told, RedactionLosses { comments: 2, links: 1, fields: vec!["applicant".into()], pictures: 1, drawings: 1 });
    assert!(!told.is_empty());

    // Asking changed nothing.
    let doc = s.get(id).unwrap();
    assert_eq!((doc.redaction_marks(), doc.can_undo(), doc.form.len()), (3, undo, 2));
    assert!(Arc::ptr_eq(&doc.bytes, &before));

    // And it is what goes.
    s.apply(id, Edit::ApplyRedactions { pages: None }).unwrap();
    let doc = s.get(id).unwrap();
    assert_eq!(doc.form.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["date"]);
    let left: Vec<&str> = doc.info.annotations.iter().map(|a| a.subtype.as_str()).collect();
    assert!(!left.contains(&"Highlight") && !left.contains(&"Text"), "{left:?}");
}

#[test]
fn marks_that_take_nothing_else_have_nothing_to_tell() {
    // Beside everything, and over a part of the page that holds nothing.
    let (s, id) = open(&[[10.0, 100.0, 40.0, 140.0]]);
    let told = s.redaction_losses(id).unwrap();
    assert!(told.is_empty(), "{told:?}");
    // Without marks there is nothing to apply, which applying says too.
    let (mut s, id) = open(&[]);
    let asked = s.redaction_losses(id).unwrap_err().to_string();
    assert_eq!(asked, s.apply(id, Edit::ApplyRedactions { pages: None }).unwrap_err().to_string());
    assert!(Session::new().redaction_losses(id).is_err());
}

/// On a worker thread, as the interface runs it: the same answer, and it can be stopped.
#[test]
fn losses_are_worked_out_away_from_the_interface_and_can_be_stopped() {
    let (mut s, id) = open(&[[50.0, 22.0, 70.0, 28.0], [140.0, 50.0, 160.0, 62.0], [90.0, 110.0, 120.0, 140.0]]);
    let told = s.redaction_losses(id).unwrap();
    assert!(!told.is_empty());
    let before = s.save_bytes(id).unwrap();
    let (first, second) = (s.redaction_losses_job(id).unwrap(), s.redaction_losses_job(id).unwrap());
    // What is done to the document meanwhile is not in the answer: it is of the marks it was asked for.
    let generation = s.get(id).unwrap().edit_generation();
    s.apply(id, Edit::ClearRedactions).unwrap();
    assert_ne!(s.get(id).unwrap().edit_generation(), generation, "which is how the interface knows it is out of date");
    let run = std::thread::spawn(move || {
        let mut steps = Vec::new();
        let answer = first.run(|done, all| {
            steps.push((done, all));
            true
        });
        (answer, steps)
    });
    let (answer, steps) = run.join().unwrap();
    assert_eq!((answer.unwrap(), steps), (told, vec![(0, 2), (1, 2), (2, 2)]));
    let stopped = std::thread::spawn(move || second.run(|done, _| done < 1)).join().unwrap();
    assert!(matches!(stopped, Err(halopdf_engine::EditError::Cancelled)), "{stopped:?}");
    s.undo(id).unwrap();
    assert_eq!(s.save_bytes(id).unwrap(), before);
}
