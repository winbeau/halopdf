//! Field Properties applied to several fields at once.

use halopdf_engine::{DocId, Edit, FieldProps, FieldValue, NewField, Session, field_flags};

fn two_fields() -> (Session, DocId) {
    // Saves stamp /ModDate from the clock: pin it, or two saves a second apart differ.
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let bytes = s.create_blank(300.0, 400.0, 2).unwrap();
    let id = s.open("form.pdf", None, bytes, None).unwrap();
    for (name, page, x) in [("alpha", 0, 30.0), ("beta", 1, 40.0)] {
        s.apply(id, Edit::AddField { page, rect: [x, 300.0, x + 180.0, 324.0], kind: NewField::Text { multiline: false }, name: Some(name.into()) })
            .unwrap();
        s.apply(id, Edit::SetFieldValue { name: name.into(), value: FieldValue::Text(name.into()) }).unwrap();
    }
    (s, id)
}

fn bulk(props: impl Fn() -> FieldProps) -> Edit {
    let edits = ["alpha", "beta"].map(|name| Edit::SetFieldProps { name: name.into(), props: Box::new(props()) });
    Edit::Batch { label: "Change field properties".into(), edits: edits.to_vec() }
}

/// A comb field needs a character limit: asking for one without it is refused and nothing changes;
/// with the limit, alignment and spell check set together every field takes them in one undo step.
#[test]
fn bulk_options_apply_per_field_and_refuse_an_invalid_comb_atomically() {
    let (mut s, id) = two_fields();
    let before = s.save_bytes(id).unwrap();
    let refused = s.apply(id, bulk(|| FieldProps { flags: vec![(field_flags::COMB, true)], ..Default::default() }));
    let why = refused.expect_err("a comb without a limit is refused").to_string();
    assert!(why.contains("a comb of characters needs a character limit"), "{why}");
    assert_eq!(s.save_bytes(id).unwrap(), before, "nothing changed");

    let props = || FieldProps {
        max_len: Some(Some(20)),
        quadding: Some(1),
        flags: vec![(field_flags::COMB, true), (field_flags::DO_NOT_SPELL_CHECK, true)],
        ..Default::default()
    };
    s.apply(id, bulk(props)).unwrap();
    let doc = s.get(id).unwrap();
    assert_eq!(doc.form.len(), 2);
    assert!(doc.form.iter().all(|f| f.max_len == Some(20) && f.quadding == 1 && f.has(field_flags::COMB) && f.has(field_flags::DO_NOT_SPELL_CHECK)));
    assert_eq!(doc.form.iter().map(|f| f.value[0].as_str()).collect::<Vec<_>>(), ["alpha", "beta"]);
    s.undo(id).unwrap();
    assert_eq!(s.save_bytes(id).unwrap(), before, "one undo step");
}
