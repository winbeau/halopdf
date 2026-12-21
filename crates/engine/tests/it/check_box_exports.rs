//! Check boxes whose kids have different on states and `/Opt` export values.

use std::sync::Arc;

use halopdf_engine::{Edit, FieldValue, Session};

use crate::support::pdf;

/// Naming an on state ticks the kid that has it, also where one kid's `/Opt` export is the other
/// kid's on state: B exports `(A)`, and filling `A` still ticks the kid whose on state is A
/// (ISO 32000-2 §12.7.5.2.3, Table 230); filling `B` ticks the other kid.
#[test]
fn a_check_box_with_a_crossed_export_ticks_the_kid_named() {
    let bodies = [
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".as_bytes().to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 400 300] >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R] >>".to_vec(),
        b"<< /Fields [5 0 R] /DA (/Helv 0 Tf 0 g) >>".to_vec(),
        b"<< /FT /Btn /T (pair) /V /Off /Opt [(x) (A)] /Kids [6 0 R 7 0 R] >>".to_vec(),
        b"<< /Type /Annot /Subtype /Widget /Parent 5 0 R /AS /Off /Rect [10 250 26 266] /P 3 0 R /AP << /N << /A 8 0 R /Off 8 0 R >> >> >>".to_vec(),
        b"<< /Type /Annot /Subtype /Widget /Parent 5 0 R /AS /Off /Rect [40 250 56 266] /P 3 0 R /AP << /N << /B 8 0 R /Off 8 0 R >> >> >>".to_vec(),
        pdf::stream("", ""),
    ];
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let id = s.open("form.pdf", None, Arc::new(pdf::build(&bodies, "")), None).unwrap();
    let on = |s: &Session| {
        let field = &s.get(id).unwrap().form[0];
        ((0..field.widgets.len()).map(|i| field.widget_on(i)).collect::<Vec<_>>(), field.value.clone())
    };
    {
        // The crossing: the second kid's on state is B, and it exports `A`.
        let doc = s.get(id).unwrap();
        let field = &doc.form[0];
        assert_eq!(field.widgets.iter().map(|w| w.on_state.as_deref()).collect::<Vec<_>>(), [Some("A"), Some("B")]);
        assert_eq!((field.export_of(0), field.export_of(1)), (Some("x"), Some("A")));
    }
    for state in ["A", "B"] {
        s.apply(id, Edit::SetFieldValue { name: "pair".into(), value: FieldValue::Text(state.into()) }).unwrap();
        let ticked = [state == "A", state == "B"];
        assert_eq!(on(&s), (ticked.to_vec(), vec![state.to_owned()]), "filling {state}");
        // Saved and opened again, the same kid is ticked.
        let mut again = Session::new();
        let reopened = again.open("again.pdf", None, s.save_bytes(id).unwrap(), None).unwrap();
        let field = &again.get(reopened).unwrap().form[0];
        assert_eq!((0..2).map(|i| field.widget_on(i)).collect::<Vec<_>>(), ticked, "{state} after a save");
    }
}
