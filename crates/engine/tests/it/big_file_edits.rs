//! An edit of a long document reads what it needs, not the whole file again. Counted, not timed:
//! `loads_on_this_thread` counts the objects this thread parsed, and an edited document lists the
//! objects it changed.

use std::sync::Arc;

use halopdf_annot::{NewAnnotation, NoteIcon, Shape, Style};
use halopdf_cos::Document;
use halopdf_engine::{DocId, Edit, Session};

const PAGES: usize = 1500;

/// `PAGES` pages, each with a comment, a form field and a link, and with the kilobytes of private
/// data InDesign leaves on a page: parsed, the pages alone are more than the object cache holds.
fn long_document() -> Vec<u8> {
    let refs = |list: Vec<usize>| list.into_iter().map(|n| format!("{n} 0 R")).collect::<Vec<_>>().join(" ");
    let page = |p: usize| 5 + p * 4;
    let private: String = (0..90).map(|k| format!("/K{k} [{k} 1 2 3 0.5 0.25] ")).collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 3 0 R >>".to_string(),
        format!("<< /Type /Pages /Count {PAGES} /Kids [{}] >>", refs((0..PAGES).map(page).collect())),
        format!("<< /Fields [{}] /DA (/Helv 10 Tf 0 g) /DR << /Font << /Helv 4 0 R >> >> >>", refs((0..PAGES).map(|p| page(p) + 2).collect())),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_string(),
    ];
    for p in 0..PAGES {
        let n = page(p);
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Resources << >> /Annots [{}] /PieceInfo << /InDesign << /Private << {private}>> >> >> >>",
            refs(vec![n + 1, n + 2, n + 3])
        ));
        objects.push(format!("<< /Type /Annot /Subtype /Text /Rect [20 700 40 720] /Contents (Note {p}) /T (Reviewer) /P {n} 0 R >>"));
        objects.push(format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T (f{p}) /V (value) /Rect [100 700 300 720] /F 4 /P {n} 0 R >>"));
        objects.push(format!("<< /Type /Annot /Subtype /Link /Rect [100 600 300 620] /Dest [{n} 0 R /Fit] >>"));
    }
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
    out
}

/// How many objects applying `edit` parsed.
fn loads(s: &mut Session, id: DocId, edit: Edit) -> usize {
    let before = Document::loads_on_this_thread();
    s.apply(id, edit).unwrap();
    Document::loads_on_this_thread() - before
}

fn note(page: usize) -> Edit {
    Edit::AddAnnotation(NewAnnotation {
        page,
        shape: Shape::Note { at: [300.0, 400.0], icon: NoteIcon::Comment },
        contents: "seen".into(),
        author: "Reviewer".into(),
        style: Style::default(),
    })
}

#[test]
fn a_second_comment_in_a_long_document_does_not_read_it_all_again() {
    let mut s = Session::new();
    let id = s.open("long.pdf", None, Arc::new(long_document()), None).unwrap();
    s.apply(id, note(0)).unwrap();
    let form_reads = halopdf_forms::form_reads_on_this_thread();
    let read = loads(&mut s, id, note(PAGES - 1));
    // Not again for the copy that shows the comments and fields the file leaves undrawn.
    assert_eq!(halopdf_forms::form_reads_on_this_thread() - form_reads, 1);
    assert!(read < PAGES / 10, "adding a comment parsed {read} objects of a document of {PAGES} pages");
    assert_eq!(s.get(id).unwrap().info.annotations.len(), PAGES + 2);
    assert_eq!(s.get(id).unwrap().form.len(), PAGES);
}

#[test]
fn moving_a_page_rewrites_that_page_and_the_list_of_pages_only() {
    let mut s = Session::new();
    let id = s.open("long.pdf", None, Arc::new(long_document()), None).unwrap();
    s.apply(id, Edit::MovePages { pages: vec![PAGES - 1], to: 0 }).unwrap();
    let bytes = s.get(id).unwrap().bytes.clone();
    let saved = Document::open(bytes.clone()).unwrap();
    let written = bytes.len() - long_document().len();
    assert!(written < 40_000, "moving a page appended {written} bytes");
    let first = halopdf_model::page_at(&saved, 0).unwrap().obj;
    assert_eq!(first.num as usize, 5 + (PAGES - 1) * 4);
    // The file written is opened and looked through once, to see that it still reads.
    let read = loads(&mut s, id, Edit::MovePages { pages: vec![0], to: 1 });
    assert!(read < PAGES * 5, "moving a page parsed {read} objects of a document of {} objects", PAGES * 4);
}
