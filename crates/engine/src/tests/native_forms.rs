//! Form behaviour HaloPDF does itself, without running the file's scripts: resets, calculations
//! and radio buttons. Each was checked before through a script that asked for it.

use std::sync::Arc;

use halopdf_cos::{Dict, Object, PdfString, Stream};

use super::scripted_form;
use crate::*;
use form_scripts::{CalcOp, Calculate};

fn value(s: &Session, id: DocId, name: &str) -> Vec<String> {
    s.get(id).unwrap().form.iter().find(|f| f.name == name).unwrap_or_else(|| panic!("no field {name}")).value.clone()
}

fn open(s: &mut Session, bytes: Vec<u8>) -> DocId {
    s.open("form.pdf", None, Arc::new(bytes), None).unwrap()
}

/// A default that can't be read (a stream in a filter nobody knows, on the field or on its parent)
/// leaves the field as it is on a reset, of the field or of the whole form: the value set before
/// it stays, and is what is saved.
#[test]
fn a_reset_keeps_a_value_whose_default_cannot_be_read() {
    for inherited in [false, true] {
        for names in [Some(vec!["price".to_string()]), None] {
            let mut cos = halopdf_cos::Document::open(Arc::new(scripted_form())).unwrap();
            let price = halopdf_forms::fields(&cos).into_iter().find(|f| f.name == "price").unwrap();
            let mut dict = Dict::new();
            dict.set(b"Filter".to_vec(), Object::name("UnknownReviewFilter"));
            let dv = cos.add(Object::Stream(Stream::from_raw(dict, vec![1])));
            let parent = inherited.then(|| {
                let mut parent = Dict::new();
                parent.set(b"DV".to_vec(), Object::Ref(dv));
                parent.set(b"Kids".to_vec(), Object::Array(vec![Object::Ref(price.obj)]));
                cos.add(Object::Dict(parent))
            });
            cos.update_dict(price.obj, |d| {
                d.set(b"V".to_vec(), PdfString::text("99"));
                match parent {
                    Some(parent) => d.set(b"Parent".to_vec(), Object::Ref(parent)),
                    None => d.set(b"DV".to_vec(), Object::Ref(dv)),
                }
            })
            .unwrap();
            if let Some(parent) = parent {
                let root = cos.root().unwrap();
                cos.update_dict(root, |catalog| {
                    let mut form = catalog.get(b"AcroForm").unwrap().as_dict().unwrap().clone();
                    let mut refs = form.get(b"Fields").unwrap().as_array().unwrap().clone();
                    for reference in &mut refs {
                        if reference.as_ref() == Some(price.obj) {
                            *reference = Object::Ref(parent);
                        }
                    }
                    form.set(b"Fields".to_vec(), Object::Array(refs));
                    catalog.set(b"AcroForm".to_vec(), Object::Dict(form));
                })
                .unwrap();
            }
            let mut s = Session::new().with_clock(|| 1_700_000_000);
            let id = open(&mut s, halopdf_cos::write_full(&cos, &Default::default()).unwrap());
            let case = format!("inherited {inherited}, names {names:?}");
            s.apply(id, Edit::ResetForm { names: names.clone() }).unwrap();
            assert_eq!(value(&s, id, "price"), ["99"], "{case}");
            s.apply(id, Edit::SetFieldValue { name: "price".into(), value: FieldValue::Text("42".into()) }).unwrap();
            s.apply(id, Edit::ResetForm { names }).unwrap();
            assert_eq!(value(&s, id, "price"), ["42"], "{case}");
            let again = s.open("saved.pdf", None, s.save_bytes(id).unwrap(), None).unwrap();
            assert_eq!(value(&s, again, "price"), ["42"], "{case}");
        }
    }
}

/// In one batch, a reset recalculates what reads the field before the next edit of the batch runs.
#[test]
fn a_batch_reset_recalculates_before_the_next_edit() {
    let mut cos = halopdf_cos::Document::open(Arc::new(scripted_form())).unwrap();
    let price = halopdf_forms::fields(&cos).into_iter().find(|f| f.name == "price").unwrap();
    cos.update_dict(price.obj, |d| {
        d.set(b"DV".to_vec(), PdfString::text("7"));
        d.set(b"V".to_vec(), PdfString::text("99"));
    })
    .unwrap();
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let id = open(&mut s, halopdf_cos::write_full(&cos, &Default::default()).unwrap());
    let sum = Calculate::Simple { op: CalcOp::Sum, fields: vec!["price".into()] };
    s.apply(id, Edit::SetFieldProps { name: "total".into(), props: Box::new(FieldProps { calculate: Some(sum), ..Default::default() }) }).unwrap();
    assert_eq!(value(&s, id, "total"), ["99"]);
    let edits =
        vec![Edit::ResetForm { names: Some(vec!["price".into()]) }, Edit::SetFieldValue { name: "qty".into(), value: FieldValue::Text("10".into()) }];
    s.apply(id, Edit::Batch { label: "Reset and edit".into(), edits }).unwrap();
    assert_eq!((value(&s, id, "price"), value(&s, id, "qty"), value(&s, id, "total")), (vec!["7".into()], vec!["10".into()], vec!["7".into()]));
}

/// A calculated field that comes in with inserted pages joins the calculation order and calculates
/// when a field it reads changes.
#[test]
fn a_calculated_field_from_inserted_pages_calculates_on_the_next_edit() {
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let id = open(&mut s, scripted_form());
    s.apply(id, Edit::SetFieldValue { name: "qty".into(), value: FieldValue::Text("3".into()) }).unwrap();
    let source = halopdf_testkit::Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] /CO [4 0 R] /DA (/Helv 0 Tf 0 g) >> >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 300] >>")
        .obj("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Annots [4 0 R] >>")
        .obj("<< /Type /Annot /Subtype /Widget /FT /Tx /T (importedTotal) /Rect [20 200 180 220] /P 3 0 R /V (0) /AA << /C << /S /JavaScript /JS (AFSimple_Calculate\\(\"SUM\", new Array \\(\"qty\"\\)\\);) >> >> >>")
        .build();
    let insert = Edit::InsertPagesFrom {
        name: "source.pdf".into(),
        bytes: Arc::new(source),
        pages: None,
        at: 1,
        field_conflicts: halopdf_organize::FieldConflicts::Rename,
    };
    s.apply(id, insert).unwrap();
    s.apply(id, Edit::SetFieldValue { name: "qty".into(), value: FieldValue::Text("4".into()) }).unwrap();
    assert_eq!(value(&s, id, "importedTotal"), ["4"]);
}

/// Acrobat's sum reads the values as they are shown (`1,234.50`, `$10`, `1.234,5`) and a field with
/// kids as the sum of its kids.
#[test]
fn a_sum_reads_formatted_values_and_groups() {
    // amount (4), group b (5) with kids b.c (6) and b.d (7), total (8) = SUM(amount, b).
    let widget = |rest: &str, y: u32| format!("<< /Type /Annot /Subtype /Widget /Rect [20 {y} 180 {}] /P 3 0 R /F 4 {rest} >>", y + 20);
    let pdf = halopdf_testkit::Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R 5 0 R 8 0 R] /CO [8 0 R] /DA (/Helv 0 Tf 0 g) >> >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 300] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Annots [4 0 R 6 0 R 7 0 R 8 0 R] >>")
        .obj(widget("/FT /Tx /T (amount) /V (1,234.50)", 250))
        .obj("<< /FT /Tx /T (b) /Kids [6 0 R 7 0 R] >>")
        .obj(widget("/Parent 5 0 R /T (c) /V ($10)", 220))
        .obj(widget("/Parent 5 0 R /T (d) /V (1.234,5)", 190))
        .obj(widget(
            "/FT /Tx /T (total) /AA << /C << /S /JavaScript /JS (AFSimple_Calculate\\(\"SUM\", new Array\\(\"amount\", \"b\"\\)\\);) >> >>",
            160,
        ))
        .build();
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let id = open(&mut s, pdf);
    s.apply(id, Edit::SetFieldValue { name: "b.c".into(), value: FieldValue::Text("$10".into()) }).unwrap();
    assert_eq!(value(&s, id, "total"), ["2479"]);
    s.apply(id, Edit::SetFieldValue { name: "amount".into(), value: FieldValue::Text("2,000.25".into()) }).unwrap();
    assert_eq!(value(&s, id, "total"), ["3244.75"]);
}

/// A radio group whose `/Opt` export values are `1` and `2` and whose buttons' on states are named
/// by position (`/0`, `/1`): the state `1` is the second button's, not the first one whose export
/// value is `1`. A click on either button saves it, and the file reopens with that button on.
#[test]
fn a_radio_group_whose_export_values_look_like_states_reopens_on_the_clicked_button() {
    let button = |state: &str, x: u32| {
        format!(
            "<< /Type /Annot /Subtype /Widget /Parent 4 0 R /Rect [{x} 200 {} 220] /P 3 0 R /F 4 /AS /Off /AP << /N << /{state} 7 0 R /Off 7 0 R >> >> >>",
            x + 20
        )
    };
    let pdf = halopdf_testkit::Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] >> >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 300] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Annots [5 0 R 6 0 R] >>")
        .obj("<< /FT /Btn /Ff 49152 /T (lang) /Opt [(1) (2)] /V /Off /Kids [5 0 R 6 0 R] >>")
        .obj(button("0", 20))
        .obj(button("1", 60))
        .stream("<< /Type /XObject /Subtype /Form /BBox [0 0 20 20] >>", "")
        .build();
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    for state in ["1", "0"] {
        let id = open(&mut s, pdf.clone());
        s.apply(id, Edit::SetFieldValue { name: "lang".into(), value: FieldValue::Radio(Some(state.into())) }).unwrap();
        assert_eq!(value(&s, id, "lang"), [state]);
        let again = s.open("again.pdf", None, s.save_bytes(id).unwrap(), None).unwrap();
        assert_eq!(value(&s, again, "lang"), [state], "clicked {state}");
        let on: Vec<bool> = s.get(again).unwrap().form[0].widgets.iter().map(|w| w.state.as_deref() == Some(state)).collect();
        assert_eq!(on, [state == "0", state == "1"], "clicked {state}");
    }
}
