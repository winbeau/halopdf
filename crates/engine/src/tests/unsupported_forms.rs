//! What HaloPDF does with the two things it doesn't support, XFA forms and scripts: it says so,
//! keeps what it leaves alone as it is, never saves two sets of values that disagree, and never
//! writes a typed password into a file.

use std::sync::Arc;

use halopdf_testkit::{dynamic_xfa_form, hybrid_xfa_form};

use super::{appears_in_pdf, scripted_form};
use crate::*;

const NAME: &str = "form1[0].name[0]";
const PIN: &str = "form1[0].pin[0]";

fn open(bytes: Vec<u8>) -> (Session, DocId) {
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let id = s.open("form.pdf", None, Arc::new(bytes), None).unwrap();
    (s, id)
}

fn fill(s: &mut Session, id: DocId, name: &str, value: &str) -> Result<(), EditError> {
    s.apply(id, Edit::SetFieldValue { name: name.into(), value: FieldValue::Text(value.into()) })
}

fn value(s: &Session, id: DocId, name: &str) -> Vec<String> {
    s.get(id).unwrap().form.iter().find(|f| f.name == name).unwrap().value.clone()
}

fn note() -> Edit {
    let shape = Shape::TextMarkup { kind: Markup::Highlight, quads: vec![halopdf_annot::rect_quad([72.0, 100.0, 200.0, 120.0])] };
    Edit::AddAnnotation(NewAnnotation { page: 0, style: Style::default_for(&shape), shape, contents: "seen".into(), author: "Ada".into() })
}

fn has_xfa(bytes: &Arc<Vec<u8>>) -> bool {
    halopdf_forms::has_xfa(&halopdf_cos::Document::open(bytes.clone()).unwrap())
}

/// A file with fields and XFA opens as an ordinary form. The XFA stays until a field changes; then
/// it goes, so the file never holds two sets of values that disagree, and the values that were
/// only in it are named. Undo brings it back.
#[test]
fn changing_a_field_of_a_hybrid_form_removes_its_xfa_and_says_so() {
    let (mut s, id) = open(hybrid_xfa_form("<name>Ada</name><note>only here</note>"));
    let doc = s.get(id).unwrap();
    assert_eq!(doc.xfa_form(), Some(XfaForm::Fields));
    assert!(!doc.dirty, "opening it changes nothing");
    assert_eq!(value(&s, id, NAME), ["Ada"]);

    // A comment leaves the fields, and so the XFA, as they are.
    s.apply(id, note()).unwrap();
    assert!(has_xfa(&s.save_bytes(id).unwrap()));
    assert!(s.get(id).unwrap().edit_notices.is_empty());

    fill(&mut s, id, NAME, "Grace").unwrap();
    let doc = s.get(id).unwrap();
    assert_eq!(doc.xfa_form(), None);
    let [EditNotice::XfaRemoved { lost }] = doc.edit_notices.as_slice() else { panic!("{:?}", doc.edit_notices) };
    assert!(lost.iter().any(|n| n.contains("note")), "{lost:?}");
    assert!(!lost.iter().any(|n| n.contains("only here") || n.contains("name")), "names of lost values only: {lost:?}");
    for saved in [s.save_bytes(id).unwrap(), s.save_full_bytes(id).unwrap(), s.recovery_snapshot(id).unwrap().bytes] {
        assert!(!has_xfa(&saved), "one set of values is saved");
        let (t, reopened) = open(saved.to_vec());
        assert_eq!(value(&t, reopened, NAME), ["Grace"]);
    }

    s.undo(id).unwrap();
    assert_eq!(s.get(id).unwrap().xfa_form(), Some(XfaForm::Fields), "undo brings the XFA back");
    assert_eq!(value(&s, id, NAME), ["Ada"]);
    assert!(has_xfa(&s.save_bytes(id).unwrap()));
}

/// A dynamic form is all XFA: its page is a placeholder. That is said (`XfaForm::Unsupported`),
/// comments work, and an edit that would cost the form is refused.
#[test]
fn a_dynamic_xfa_form_is_unsupported_and_is_not_lost_to_an_edit() {
    let bytes = dynamic_xfa_form("<name>Ada</name>");
    let (mut s, id) = open(bytes);
    assert_eq!(s.get(id).unwrap().xfa_form(), Some(XfaForm::Unsupported));
    s.apply(id, note()).unwrap();
    assert!(has_xfa(&s.save_bytes(id).unwrap()));
    let before = s.save_bytes(id).unwrap();
    let added = s.apply(id, Edit::AddField { page: 0, rect: [20.0, 20.0, 180.0, 42.0], kind: NewField::Text { multiline: false }, name: None });
    assert_eq!(added, Err(EditError::UnsupportedForm));
    assert_eq!(s.save_bytes(id).unwrap(), before, "the refused edit changed nothing");
}

/// ISO 32000-2 §12.7.5.3, Table 231: a password typed in a form is never stored in the file. A
/// hybrid form has two places for it, and a file from another program may already hold one.
#[test]
fn a_password_of_an_xfa_form_is_written_to_no_file() {
    let (mut s, id) = open(hybrid_xfa_form("<name>Ada</name><pin>hunter1</pin>"));
    // The XFA stays (a comment only), without the password it came with.
    s.apply(id, note()).unwrap();
    let saves = |s: &Session| {
        [
            s.save_bytes(id).unwrap(),
            s.save_full_bytes(id).unwrap(),
            s.reduced_bytes(id).unwrap().0,
            s.recovery_snapshot(id).unwrap().bytes,
            s.optimize_job(id, &optimize::Settings::default(), &[]).unwrap().run(|_| true).unwrap().0,
        ]
    };
    // Save and the recovery file append to the file as it came, so the bytes another program wrote
    // are still in front of them: there the document they describe is what must not hold it.
    let current = |bytes: &Arc<Vec<u8>>| {
        let doc = halopdf_cos::Document::open(bytes.clone()).unwrap();
        Arc::new(halopdf_cos::write_full(&doc, &halopdf_cos::SaveOptions::default()).unwrap())
    };
    let [saved, rewritten @ .., recovery, optimized] = saves(&s);
    for (i, bytes) in rewritten.iter().chain([&current(&saved), &current(&recovery), &optimized]).enumerate() {
        assert!(!appears_in_pdf(bytes, "hunter1"), "output {i} holds the password of the XFA data");
    }
    let kept = s.save_bytes(id).unwrap();
    assert!(has_xfa(&kept) && appears_in_pdf(&kept, "<name>Ada</name>"), "the rest of the XFA stays");

    fill(&mut s, id, PIN, "hunter2").unwrap();
    assert_eq!(value(&s, id, PIN), ["hunter2"], "the open document keeps it");
    for (i, saved) in saves(&s).iter().enumerate() {
        assert!(!appears_in_pdf(saved, "hunter2"), "output {i} holds the typed password");
        assert!(!appears_in_pdf(&current(saved), "hunter1"), "output {i} holds the password it came with");
    }
    let (t, reopened) = open(s.save_bytes(id).unwrap().to_vec());
    assert!(value(&t, reopened, PIN).iter().all(String::is_empty));
}

/// Scripts HaloPDF has no function of its own for are not run and not touched: the user is told
/// at opening, a filled-in form keeps them, and nothing they would compute appears.
#[test]
fn custom_scripts_are_reported_not_run_and_kept_as_they_are() {
    let (mut s, id) = open(scripted_form());
    let doc = s.get(id).unwrap();
    assert!(doc.unrun_scripts, "the user is told");
    assert_eq!(doc.page_check().unwrap().report().uncalculated, 1, "and that the total stays as it is");
    let scripts = |doc: &Document| -> Vec<_> {
        let fields: Vec<_> = doc.form.iter().map(|f| (f.name.clone(), f.actions.clone())).collect();
        vec![format!("{fields:?}"), format!("{:?}", doc.document_scripts())]
    };
    let before = scripts(doc);
    assert!(before[0].contains("times("), "{before:?}");
    assert!(before[1].contains("return a * b"), "{before:?}");

    // The validation script would refuse 150, and the calculation would fill in the total.
    fill(&mut s, id, "qty", "150").unwrap();
    assert_eq!(value(&s, id, "qty"), ["150"]);
    assert!(value(&s, id, "total").iter().all(String::is_empty), "{:?}", value(&s, id, "total"));
    for saved in [s.save_bytes(id).unwrap(), s.save_full_bytes(id).unwrap()] {
        let (t, reopened) = open(saved.to_vec());
        assert_eq!(scripts(t.get(reopened).unwrap()), before, "saving keeps every script");
        assert!(t.get(reopened).unwrap().unrun_scripts);
    }
}

/// The calculations and formats PDF forms share (`AFSimple_Calculate`, `AFNumber_Format`,
/// `AFDate_FormatEx`) are HaloPDF's own code: they work, and such a form has no script to warn of.
#[test]
fn standard_calculations_and_formats_work_without_a_script_engine() {
    let field = |name: &str, y: u32, scripts: &str| {
        format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T ({name}) /Rect [20 {y} 180 {}] /P 3 0 R /F 4 /DA (/Helv 10 Tf 0 g) {scripts} >>", y + 20)
    };
    let js = |key: &str, js: &str| format!("/{key} << /S /JavaScript /JS ({}) >>", js.replace('(', "\\(").replace(')', "\\)"));
    let sum = js("C", "AFSimple_Calculate(\"SUM\", new Array (\"a\", \"b\"));");
    let number = js("F", "AFNumber_Format(2, 0, 0, 0, \"EUR \", true);");
    let date = js("F", "AFDate_FormatEx(\"dd/mm/yyyy\");") + &js("K", "AFDate_KeystrokeEx(\"dd/mm/yyyy\");");
    let bytes = halopdf_testkit::Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R 5 0 R 6 0 R 7 0 R] /CO [6 0 R] /DA (/Helv 10 Tf 0 g) /DR << /Font << /Helv 8 0 R >> >> >> >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 300] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Annots [4 0 R 5 0 R 6 0 R 7 0 R] >>")
        .obj(field("a", 250, ""))
        .obj(field("b", 220, ""))
        .obj(field("total", 190, &format!("/AA << {sum} {number} >>")))
        .obj(field("day", 160, &format!("/AA << {date} >>")))
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>")
        .build();
    let (mut s, id) = open(bytes);
    assert!(!s.get(id).unwrap().unrun_scripts, "nothing in it needs a script engine");
    assert!(s.get(id).unwrap().page_check().unwrap().report().is_empty());
    fill(&mut s, id, "a", "1200").unwrap();
    fill(&mut s, id, "b", "34.5").unwrap();
    fill(&mut s, id, "day", "3/2/2025").unwrap();
    assert_eq!(value(&s, id, "total"), ["1234.5"]);
    let saved = s.save_bytes(id).unwrap();
    assert!(appears_in_pdf(&saved, "EUR 1,234.50"), "the total is drawn in its format");
    assert!(appears_in_pdf(&saved, "03/02/2025"), "the date is drawn in its format");
    let (t, reopened) = open(saved.to_vec());
    assert_eq!(value(&t, reopened, "total"), ["1234.5"]);
}
