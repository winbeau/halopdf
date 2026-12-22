//! Page templates through the session (#1429): showing a template or adding a page from one is one
//! undo step.

use std::sync::Arc;

use halopdf_engine::{DocId, Edit, Session};

/// One visible page with a text field `Name` and a hidden template `More` holding the text field `Extra`.
fn form() -> Vec<u8> {
    let bodies = [
        "<< /Type /Catalog /Pages 2 0 R /Names << /Templates 6 0 R >> /AcroForm << /Fields [7 0 R 10 0 R] /DA (/Helv 0 Tf 0 g) >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 300] >>",
        "<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 9 0 R >> >> /Annots [10 0 R] >>",
        "<< /Length 40 >>\nstream\nBT /F1 12 Tf 20 20 Td (Visible) Tj ET\nendstream",
        "<< /Type /Template /Contents 8 0 R /Resources << /Font << /F1 9 0 R >> >> /Annots [7 0 R] >>",
        "<< /Names [(More) 5 0 R] >>",
        "<< /FT /Tx /T (Extra) /Subtype /Widget /Rect [20 100 180 120] /P 5 0 R >>",
        "<< /Length 41 >>\nstream\nBT /F1 12 Tf 20 20 Td (Template) Tj ET\nendstream",
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        "<< /FT /Tx /T (Name) /Subtype /Widget /Rect [20 200 180 220] /P 3 0 R>>",
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, b) in bodies.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{b}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", bodies.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", bodies.len() + 1).as_bytes());
    out
}

fn open() -> (Session, DocId) {
    let mut s = Session::new();
    let id = s.open("form.pdf", None, Arc::new(form()), None).expect("opens");
    (s, id)
}

fn pages(s: &Session, id: DocId) -> usize {
    s.get(id).unwrap().info.pages.len()
}

fn fields(s: &Session, id: DocId) -> Vec<String> {
    let mut names: Vec<String> = s.get(id).unwrap().form.iter().map(|f| f.name.clone()).collect();
    names.sort();
    names
}

#[test]
fn showing_a_template_is_one_undo_step() {
    let (mut s, id) = open();
    let names: Vec<(String, bool)> = s.get(id).unwrap().templates().into_iter().map(|t| (t.name, t.hidden)).collect();
    assert_eq!(names, [("More".to_string(), true)]);
    s.apply(id, Edit::SetTemplateHidden { name: "More".into(), hidden: false }).unwrap();
    assert_eq!(pages(&s, id), 2, "the template's page is shown");
    assert!(!s.get(id).unwrap().templates()[0].hidden);
    s.undo(id).unwrap();
    assert_eq!(pages(&s, id), 1, "one undo takes it out again");
}

#[test]
fn pages_from_a_template_are_renamed_or_shared() {
    let (mut s, id) = open();
    s.apply(id, Edit::SpawnTemplate { name: "More".into(), at: 1, rename: false }).unwrap();
    s.apply(id, Edit::SpawnTemplate { name: "More".into(), at: 2, rename: true }).unwrap();
    assert_eq!(pages(&s, id), 3);
    assert_eq!(fields(&s, id), ["Extra", "Name", "P2.More.Extra"], "the renamed copy has a field of its own; the other shares Extra");
    // Saved and opened again, the pages and fields are still there.
    let bytes = s.save_bytes(id).unwrap();
    let mut again = Session::new();
    let reopened = again.open("again.pdf", None, bytes, None).unwrap();
    assert_eq!(pages(&again, reopened), 3);
    assert_eq!(fields(&again, reopened), ["Extra", "Name", "P2.More.Extra"]);
}

/// The edits themselves, as the session applies them (not through a script): a copy of a template
/// is spawned renamed or sharing its fields, the template is shown and hidden again, each is one
/// undo step, and a template that does not exist is refused with the document unchanged.
#[test]
fn templates_are_spawned_shown_and_hidden_by_their_edits() {
    let (mut s, id) = open();
    // After the last page: the copy's field is renamed unless asked otherwise.
    s.apply(id, Edit::SpawnTemplate { name: "More".into(), at: 1, rename: true }).unwrap();
    assert_eq!((pages(&s, id), fields(&s, id)), (2, ["Extra", "Name", "P1.More.Extra"].map(String::from).to_vec()));
    s.apply(id, Edit::SpawnTemplate { name: "More".into(), at: 1, rename: false }).unwrap();
    assert_eq!((pages(&s, id), fields(&s, id)), (3, ["Extra", "Name", "P1.More.Extra"].map(String::from).to_vec()), "an unrenamed copy shares Extra");

    s.apply(id, Edit::SetTemplateHidden { name: "More".into(), hidden: false }).unwrap();
    assert_eq!(pages(&s, id), 4, "the template's own page is shown");
    assert!(!s.get(id).unwrap().templates()[0].hidden);
    s.apply(id, Edit::SetTemplateHidden { name: "More".into(), hidden: true }).unwrap();
    assert_eq!(pages(&s, id), 3);
    assert!(s.get(id).unwrap().templates()[0].hidden);
    s.undo(id).unwrap();
    assert_eq!(pages(&s, id), 4, "hiding was one undo step");

    let before = s.get(id).unwrap().bytes.clone();
    assert!(s.apply(id, Edit::SpawnTemplate { name: "Nope".into(), at: 1, rename: true }).is_err());
    assert!(s.apply(id, Edit::SetTemplateHidden { name: "Nope".into(), hidden: false }).is_err());
    assert!(Arc::ptr_eq(&s.get(id).unwrap().bytes, &before), "a template that does not exist changes nothing");
}
