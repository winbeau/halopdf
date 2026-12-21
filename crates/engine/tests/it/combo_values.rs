//! The values a combo box takes.

use std::sync::Arc;

use halopdf_engine::{Edit, FieldValue, NewField, Session};

use crate::support::pdf;

/// An editable combo box (ISO 32000-2 Table 233, Edit) takes a value that isn't one of its options,
/// and its page appearance shows it, before and after a save; one without Edit takes only its
/// options.
#[test]
fn a_free_value_is_taken_only_by_an_editable_combo_box() {
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let blank = s.create_blank(300.0, 400.0, 1).unwrap();
    let id = s.open("a.pdf", None, blank, None).unwrap();
    for (name, y, editable) in [("fruit", 330.0, true), ("veg", 290.0, false)] {
        let kind = NewField::Combo { options: vec!["Apple".into(), "Banana".into()], editable };
        s.apply(id, Edit::AddField { page: 0, rect: [20.0, y, 200.0, y + 22.0], kind, name: Some(name.into()) }).unwrap();
    }
    let fill = |s: &mut Session, name: &str, value: &str| {
        s.apply(id, Edit::SetFieldValue { name: name.into(), value: FieldValue::Choice(vec![value.into()]) })
    };
    fill(&mut s, "fruit", "Cherry").unwrap();
    assert!(pdf::text(&s.get(id).unwrap().bytes, 0).contains("Cherry"), "the typed value is drawn");
    let refused = fill(&mut s, "veg", "Cherry").expect_err("a free value is refused").to_string();
    assert!(refused.contains("no option"), "{refused}");
    // A choice from the list still works in both.
    fill(&mut s, "veg", "Banana").unwrap();
    let saved = s.save_bytes(id).unwrap();
    let mut reader = Session::new();
    let reopened = reader.open("filled.pdf", None, saved.clone(), None).unwrap();
    let value = |name: &str| reader.get(reopened).unwrap().form.iter().find(|f| f.name == name).map(|f| f.value.clone());
    assert_eq!(value("fruit"), Some(vec!["Cherry".to_owned()]));
    assert_eq!(value("veg"), Some(vec!["Banana".to_owned()]));
    let text = pdf::text(&Arc::new(saved.to_vec()), 0);
    assert!(text.contains("Cherry") && text.contains("Banana"), "{text:?}");
}
