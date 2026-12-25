//! A header that shrinks the content of a page takes the comments, links and fields on it along, and whoever asks where they
//! are is told so at once, after a step back as well.

use std::sync::Arc;

use halopdf_engine::{DocId, Edit, HeaderFooter, MarkKind, Session};

/// A page of 600 × 800 points with a word, and a comment, a link and a text field on it.
fn opened() -> (Session, DocId) {
    let bytes = halopdf_testkit::Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [8 0 R] /DA (/Helv 0 Tf 0 g) >> >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Annots [6 0 R 7 0 R 8 0 R] /Resources << /Font << /F1 5 0 R >> >> >>")
        .stream("", b"BT /F1 20 Tf 100 700 Td (Marked) Tj ET")
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        .obj("<< /Type /Annot /Subtype /Highlight /Rect [100 695 170 720] /QuadPoints [100 720 170 720 100 695 170 695] /C [1 1 0] >>")
        .obj("<< /Type /Annot /Subtype /Link /Rect [100 695 170 720] /Border [0 0 0] /A << /S /URI /URI (https://example.org) >> >>")
        .obj("<< /Type /Annot /Subtype /Widget /FT /Tx /T (Name) /V (Ada) /Rect [100 100 300 130] /DA (/Helv 12 Tf 0 g) >>")
        .build();
    let mut session = Session::new();
    let id = session.open("a.pdf", None, Arc::new(bytes), None).unwrap();
    (session, id)
}

/// Where the comment, the link, the field and the word are.
fn places(session: &Session, id: DocId) -> [[f32; 4]; 4] {
    let doc = session.get(id).unwrap();
    let comment = doc.info.annotations.iter().find(|a| a.subtype == "Highlight").unwrap().rect;
    let word = doc.text_blocks(0).iter().find(|block| block.text.contains("Marked")).unwrap().rect.map(|v| v as f32);
    [comment, doc.info.links[0].rect, doc.info.fields[0].rect.unwrap(), word]
}

fn header(text: &str, shrink: bool) -> HeaderFooter {
    let mut settings = HeaderFooter { shrink, ..HeaderFooter::default() };
    settings.text[1] = text.into();
    settings
}

fn assert_near(what: &str, a: [[f32; 4]; 4], b: [[f32; 4]; 4]) {
    assert!(a.iter().flatten().zip(b.iter().flatten()).all(|(a, b)| (a - b).abs() < 0.05), "{what}: {a:?} is not {b:?}");
}

#[test]
fn comments_links_and_fields_are_known_where_a_shrunk_page_has_them() {
    let (mut session, id) = opened();
    let before = places(&session, id);
    let add = Edit::AddHeaderFooter { pages: vec![0], settings: header("Top", true), replace: false };
    session.apply(id, add).unwrap();
    let shrunk = places(&session, id);
    // As wide a part of the page, and as far from the word, as before.
    let scale = (shrunk[3][2] - shrunk[3][0]) / (before[3][2] - before[3][0]);
    assert!(scale > 0.85 && scale < 0.99, "{scale}");
    for (now, was) in shrunk.iter().zip(&before) {
        for side in 0..4 {
            let (now, was) = (now[side] - shrunk[3][side % 2], was[side] - before[3][side % 2]);
            assert!((now - was * scale).abs() < 0.05, "{shrunk:?} from {before:?}");
        }
    }
    session.undo(id).unwrap();
    assert_near("one step back", places(&session, id), before);
    session.redo(id).unwrap();
    assert_near("and forward", places(&session, id), shrunk);

    // Saved and opened again, a header that doesn't shrink gives the page its size back, as removing it does.
    let saved = session.save_bytes(id).unwrap();
    for edit in [
        Edit::UpdateHeaderFooter { old: header("Top", true), pages: vec![0], settings: header("Plain", false) },
        Edit::RemoveMarks { kind: MarkKind::HeaderFooter },
    ] {
        let mut session = Session::new();
        let id = session.open("a.pdf", None, saved.clone(), None).unwrap();
        assert_near("opened again", places(&session, id), shrunk);
        session.apply(id, edit).unwrap();
        assert_near("its size back", places(&session, id), before);
    }
}
