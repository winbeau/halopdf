use halopdf_cos::{SaveOptions, Stream, write_full};

use super::*;

const TEMPLATE: &str = r#"<template xmlns="http://www.xfa.org/schema/xfa-template/3.3/"><subform name="form1">
<field name="user"><ui><textEdit/></ui></field>
<field name="pin"><ui><passwordEdit/></ui></field>
<field name="preset"><ui><passwordEdit/></ui><value><text>0000</text></value></field>
<field name="key"><ui><passwordEdit/></ui><bind match="dataRef" ref="$.login.secret"/></field>
</subform></template>"#;

const FORM: &str = r#"<form xmlns="http://www.xfa.org/schema/xfa-form/2.8/"><subform name="form1"><field name="pin"><value><text>hunter2</text></value></field><field name="user"><value><text>Ada</text></value></field></subform></form>"#;

fn datasets(data: &str) -> String {
    format!(r#"<xfa:datasets xmlns:xfa="http://www.xfa.org/schema/xfa-data/1.0/"><xfa:data><form1>{data}</form1></xfa:data></xfa:datasets>"#)
}

fn dict(entries: &[(&str, Object)]) -> Dict {
    let mut d = Dict::new();
    for (k, v) in entries {
        d.set(k.as_bytes().to_vec(), v.clone());
    }
    d
}

fn text(s: &str) -> Object {
    PdfString::text(s).into()
}

/// A form with `fields` and the `packets` given, each its own stream.
fn form(fields: Vec<Dict>, packets: &[(&str, Vec<u8>)]) -> (Document, Vec<ObjRef>) {
    let mut doc = Document::new_empty();
    let fields: Vec<ObjRef> = fields.into_iter().map(|f| doc.add(Object::Dict(f))).collect();
    let xfa = packets.iter().flat_map(|(name, xml)| [text(name), Object::Ref(doc.add(Object::Stream(Stream::flate(Dict::new(), xml))))]).collect();
    let form = dict(&[("Fields", Object::Array(fields.iter().map(|r| Object::Ref(*r)).collect())), ("XFA", Object::Array(xfa))]);
    let form = doc.add(Object::Dict(form));
    let root = doc.root().unwrap();
    doc.update_dict(root, |c| c.set(b"AcroForm".to_vec(), Object::Ref(form))).unwrap();
    (doc, fields)
}

fn text_field(name: &str, value: &str) -> Dict {
    dict(&[("FT", Object::name("Tx")), ("T", text(name)), ("V", text(value))])
}

/// The text of every stream `doc` holds, once written and read again.
fn written_streams(doc: &Document) -> String {
    let saved = Document::open(std::sync::Arc::new(write_full(doc, &SaveOptions::default()).unwrap())).unwrap();
    let mut out = String::new();
    for num in saved.object_numbers() {
        if let Object::Stream(s) = &*saved.get(ObjRef::new(num, 0)) {
            out.push_str(&String::from_utf8_lossy(&halopdf_xml::to_utf8(&s.decoded().unwrap())));
        }
    }
    out
}

#[test]
fn typed_passwords_leave_every_packet_and_the_rest_stays() {
    let data = "<user>Ada</user><pin>hunter2</pin><preset>0000</preset><login><secret>swordfish</secret></login><row><pin>first</pin></row><acro>flagged</acro>";
    let mut flagged = text_field("form1[0].acro[0]", "");
    flagged.set(b"Ff".to_vec(), Object::Int(i64::from(flags::PASSWORD)));
    for wide in [false, true] {
        let xml = datasets(data);
        let stored = if wide { [0xFF, 0xFE].into_iter().chain(xml.encode_utf16().flat_map(u16::to_le_bytes)).collect() } else { xml.into_bytes() };
        let (mut doc, _) =
            form(vec![flagged.clone()], &[("template", TEMPLATE.as_bytes().to_vec()), ("datasets", stored), ("form", FORM.as_bytes().to_vec())]);
        let packets = xfa_without_passwords(&doc);
        assert_eq!(packets.len(), 2, "the datasets and the form packet");
        for (r, packet) in packets {
            doc.set(r, packet);
        }
        let after = written_streams(&doc);
        for secret in ["hunter2", "swordfish", "first", "flagged"] {
            assert!(!after.contains(secret), "{secret} is still in the XFA: {after}");
        }
        assert!(after.contains("<user>Ada</user>") && after.contains("<text>Ada</text>"), "{after}");
        assert!(after.contains("<preset>0000</preset>"), "a default its author wrote stays: {after}");
        assert!(xfa_without_passwords(&doc).is_empty(), "nothing is left to take out");
    }
}

#[test]
fn passwords_leave_a_form_kept_in_one_stream() {
    let xdp = format!(r#"<xdp:xdp xmlns:xdp="http://ns.adobe.com/xdp/">{TEMPLATE}{}</xdp:xdp>"#, datasets("<pin>hunter2</pin><user>Ada</user>"));
    let (mut doc, _) = form(Vec::new(), &[]);
    let stream = doc.add(Object::Stream(Stream::flate(Dict::new(), xdp.as_bytes())));
    let acro = doc.get(doc.root().unwrap()).as_dict().unwrap().reference(b"AcroForm").unwrap();
    doc.update_dict(acro, |d| d.set(b"XFA".to_vec(), Object::Ref(stream))).unwrap();
    for (r, packet) in xfa_without_passwords(&doc) {
        doc.set(r, packet);
    }
    let after = written_streams(&doc);
    assert!(!after.contains("hunter2") && after.contains("<user>Ada</user>") && after.contains("<text>0000</text>"), "{after}");
}

#[test]
fn values_only_the_xfa_holds_are_named_and_the_others_are_not() {
    let mut date = text_field("form1[0].born[0]", "18.10.1990");
    date.set(b"TU".to_vec(), text("Date of birth"));
    let mut check = dict(&[("FT", Object::name("Btn")), ("T", text("agree"))]);
    check.set(b"V".to_vec(), Object::name("Off"));
    let (doc, _) = form(
        vec![text_field("form1[0].name[0]", "Ada  Lovelace"), text_field("total", "1,234.50"), date, check, text_field("note", "A long remark")],
        &[(
            "datasets",
            datasets(
                "<name>Ada Lovelace</name><total>1234.5</total><born>1990-10-18</born><agree>0</agree><remark>A long remark</remark><empty/>\
                 <hidden>only here</hidden><group><code>7</code></group>\
                 <rich><body xmlns=\"http://www.w3.org/1999/xhtml\"><p>only</p><p>there</p></body></rich>",
            )
            .into_bytes(),
        )],
    );
    assert_eq!(xfa_only_values(&doc), ["hidden", "code", "rich"]);
    assert!(xfa_only_values(&Document::new_empty()).is_empty());
}

#[test]
fn removing_the_xfa_leaves_only_the_fields() {
    let mut child = text_field("name", "Ada");
    child.set(b"PCSom".to_vec(), text("form1[0].name[0]"));
    let (mut doc, _) = form(Vec::new(), &[("datasets", datasets("<name>SECRET</name>").into_bytes())]);
    // Three fields share one /Kids array: its entry still loses its private keys.
    let child = doc.add(Object::Dict(child));
    let kids = doc.add(Object::Array(vec![Object::Ref(child)]));
    let parents: Vec<Object> = (0..3).map(|_| Object::Ref(doc.add(Object::Dict(dict(&[("Kids", Object::Ref(kids))]))))).collect();
    let root = doc.root().unwrap();
    let acro = doc.get(root).as_dict().unwrap().reference(b"AcroForm").unwrap();
    doc.update_dict(acro, |d| {
        d.set(b"Fields".to_vec(), Object::Array(parents));
        d.set(b"PCXfaLayout".to_vec(), Object::Dict(Dict::new()));
    })
    .unwrap();
    doc.update_dict(root, |c| {
        c.set(b"NeedsRendering".to_vec(), Object::Bool(true));
        c.set(b"Perms".to_vec(), Object::Dict(dict(&[("UR3", Object::Int(1)), ("DocMDP", Object::Int(2))])));
    })
    .unwrap();

    assert!(has_xfa(&doc));
    assert!(remove_xfa(&mut doc, false).unwrap());
    assert!(!has_xfa(&doc));
    assert!(!remove_xfa(&mut doc, false).unwrap(), "there is none left");
    let form = doc.get(acro).as_dict().cloned().unwrap();
    assert!(!form.contains(b"PCXfaLayout") && form.contains(b"Fields"));
    let catalog = doc.get(root).as_dict().cloned().unwrap();
    assert!(!catalog.contains(b"NeedsRendering"));
    let perms = doc.resolve(catalog.get(b"Perms").unwrap()).as_dict().cloned().unwrap();
    assert!(!perms.contains(b"UR3") && perms.contains(b"DocMDP"), "the usage rights are void; a certification is not");
    assert!(!doc.get(child).as_dict().unwrap().contains(b"PCSom"));
    assert!(!written_streams(&doc).contains("SECRET"));
}

#[test]
fn in_a_signed_document_only_the_forms_entry_goes() {
    let (mut doc, _) = form(vec![text_field("name", "Ada")], &[("datasets", datasets("<name>Ada</name>").into_bytes())]);
    let root = doc.root().unwrap();
    doc.update_dict(root, |c| c.set(b"NeedsRendering".to_vec(), Object::Bool(true))).unwrap();
    let packet = packet_streams(&doc)[0];
    let catalog = doc.get(root).as_dict().cloned();
    assert!(remove_xfa(&mut doc, true).unwrap());
    assert!(!has_xfa(&doc));
    assert_eq!(doc.get(root).as_dict().cloned(), catalog, "a signature does not permit another catalog");
    assert!(matches!(&*doc.get(packet), Object::Stream(_)), "nor freeing what it covers");
}

/// A date laid out from the XFA is kept as it is typed and shown another way; once the XFA is
/// gone, other viewers read it in the pattern it is shown in.
#[test]
fn a_laid_out_date_is_kept_as_it_shows() {
    let script = |js: &str| Object::Dict(dict(&[("S", Object::name("JavaScript")), ("JS", text(js))]));
    let mut date = text_field("date", "2026-10-18");
    date.set(b"PCXfaDate".to_vec(), Object::Bool(true));
    date.set(
        b"AA".to_vec(),
        Object::Dict(dict(&[("F", script("AFDate_FormatEx(\"dd.mm.yyyy\");")), ("K", script("AFDate_KeystrokeEx(\"yyyy-mm-dd\");"))])),
    );
    let mut free = text_field("free", "next week");
    free.set(b"PCXfaDate".to_vec(), Object::Bool(true));
    let (mut doc, _) = form(vec![date, free], &[("datasets", datasets("").into_bytes())]);
    remove_xfa(&mut doc, false).unwrap();
    let all = fields(&doc);
    assert_eq!(all[0].value, ["18.10.2026"]);
    assert_eq!(all[0].actions.edit_date, None, "typed in the pattern it shows");
    assert_eq!(all[0].actions.format, af::Format::Date("dd.mm.yyyy".into()));
    assert_eq!(all[1].value, ["next week"]);
}
