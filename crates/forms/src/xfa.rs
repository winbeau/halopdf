//! XFA: the XML form some PDF forms carry beside, or instead of, their fields (`/AcroForm /XFA`,
//! ISO 32000-1 §12.7.8, deprecated in ISO 32000-2). HaloPDF neither lays such a form out nor
//! writes its data. This module only finds the XFA ([`has_xfa`]), names the values its data holds
//! that no field shows ([`xfa_only_values`]), keeps passwords out of it
//! ([`xfa_without_passwords`]) and takes it out of the document ([`remove_xfa`]), so that a form
//! never keeps two sets of values that disagree.

use std::collections::{HashMap, HashSet};
use std::ops::{Not as _, Range};

use halopdf_xml::{El, Event};

use crate::{Dict, Document, Field, FieldKind, FormError, ObjRef, Object, PdfString, af, fields, flags};

/// Most bytes one packet may decode to; a larger one is not read (it can still be removed).
const MAX_PACKET_BYTES: usize = 64 << 20;

/// Most values [`xfa_only_values`] names.
const MAX_NAMED_VALUES: usize = 1000;

/// The namespace of a rich text value's `<body>`.
const XHTML: &str = "http://www.w3.org/1999/xhtml";

/// Private keys of forms that earlier versions laid out from their XFA: on the AcroForm (the
/// layout mark, what scripts changed) and on its fields (their place in the template). They mean
/// nothing without the XFA. `/PCXfaDate`, `/PCXfaImage` and `/PCXfaRound` are not among them: the
/// field reader still goes by those.
const FORM_KEYS: [&[u8]; 3] = [b"NeedsRendering", b"PCXfaLayout", b"PCXfaOverrides"];
const FIELD_KEYS: [&[u8]; 4] = [b"PCSom", b"PCXfaClick", b"PCXfaNode", b"PCItems"];

/// Most field dictionaries walked for [`FIELD_KEYS`].
const MAX_FIELDS: usize = 1_000_000;

/// Whether the document's form has an XFA part.
pub fn has_xfa(doc: &Document) -> bool {
    crate::acroform(doc).is_some_and(|form| form.contains(b"XFA"))
}

/// Whether the form's XFA holds scripts, which a viewer that lays it out runs. A packet that
/// can't be read counts as holding some.
pub fn xfa_has_scripts(doc: &Document) -> bool {
    packet_streams(doc).into_iter().any(|packet| {
        packet_text(doc, packet)
            .is_none_or(|(xml, _)| halopdf_xml::Options::local().parse(&xml).is_ok_and(|root| root.find("script").is_none()).not())
    })
}

/// The streams of the form's `/XFA`: one holding every packet, or an array of names and packets.
fn packet_streams(doc: &Document) -> Vec<ObjRef> {
    let Some(xfa) = crate::acroform(doc).and_then(|form| form.get(b"XFA").cloned()) else { return Vec::new() };
    match &*doc.resolve(&xfa) {
        Object::Array(items) => {
            let mut seen = HashSet::new();
            let stream = |r: &ObjRef| matches!(&*doc.get(*r), Object::Stream(_));
            items.iter().filter_map(Object::as_ref).filter(stream).filter(|r| seen.insert(*r)).collect()
        }
        Object::Stream(_) => xfa.as_ref().into_iter().collect(),
        _ => Vec::new(),
    }
}

/// A packet's XML as UTF-8, and whether it was stored as UTF-16.
fn packet_text(doc: &Document, packet: ObjRef) -> Option<(Vec<u8>, bool)> {
    let object = doc.get(packet);
    let Object::Stream(stream) = &*object else { return None };
    let bytes = stream.decoded_within(MAX_PACKET_BYTES).ok()?;
    let text = halopdf_xml::to_utf8(&bytes);
    let wide = matches!(text, std::borrow::Cow::Owned(_));
    Some((text.into_owned(), wide))
}

fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

/// The last step of a field's name or of a data reference, without its index: `pin` of
/// `form1[0].page1[0].pin[0]` and of `$.login.pin`.
fn last_step(name: &str) -> &str {
    let step = name.rsplit('.').next().unwrap_or(name);
    step.split('[').next().unwrap_or(step)
}

/// An element of a packet that holds text and no elements (the markup of rich text aside).
struct Leaf {
    /// The packet it is in: `datasets`, `form`, `template`, …
    packet: String,
    /// Its local name.
    name: String,
    /// The `name` of the `field` around it, as the `form` packet writes a field's state.
    field: Option<String>,
    /// It is part of the form's data (`xfa:data`).
    data: bool,
    text: String,
    /// Where the text is in the packet.
    spans: Vec<Range<usize>>,
}

#[derive(Default)]
struct Open {
    name: String,
    field: Option<String>,
    /// It is markup of a rich text value, which is part of the value, not data below it.
    rich: bool,
    has_elements: bool,
    text: String,
    spans: Vec<Range<usize>>,
}

/// The elements of a packet that hold text. A packet that can't be read to its end gives those
/// before the damage.
fn leaves(xml: &[u8]) -> Vec<Leaf> {
    let options = halopdf_xml::Options::default();
    let mut events = options.events(xml);
    let mut open: Vec<Open> = Vec::new();
    let mut out = Vec::new();
    while let Ok(Some(event)) = events.next() {
        match event {
            Event::Start { name, attrs } => {
                let name = local(&name).to_string();
                let rich = open.last().is_some_and(|o| o.rich) || (name == "body" && attrs.iter().any(|(_, v)| v == XHTML));
                if let Some(parent) = open.last_mut() {
                    parent.has_elements |= !rich;
                }
                let field = (name == "field").then(|| attrs.into_iter().find(|(k, _)| k == "name").map(|(_, v)| v)).flatten();
                open.push(Open { name, field, rich, ..Open::default() });
            }
            Event::Text(text) | Event::CData(text) => {
                if let Some(o) = open.last_mut() {
                    o.text.push_str(&text);
                    o.spans.push(events.span());
                }
            }
            Event::End { .. } => {
                let Some(o) = open.pop() else { continue };
                if o.rich {
                    if let Some(parent) = open.last_mut() {
                        parent.text.push_str(&o.text);
                        parent.spans.extend(o.spans);
                    }
                } else if !o.has_elements && !o.text.trim().is_empty() {
                    let packet = open.iter().map(|x| x.name.as_str()).chain([o.name.as_str()]).find(|n| *n != "xdp");
                    out.push(Leaf {
                        packet: packet.unwrap_or_default().to_string(),
                        field: open.iter().rev().find_map(|x| x.field.clone()),
                        data: open.iter().any(|x| x.name == "data"),
                        name: o.name,
                        text: o.text,
                        spans: o.spans,
                    });
                }
            }
            Event::Pi { .. } | Event::Comment(_) => {}
        }
    }
    out
}

/// The names of the values the form's XFA data holds that no field shows. They are gone when the
/// XFA is ([`remove_xfa`]), so the user is told. Names only: a value may be private. A value
/// written another way than the field's (a date, say) can be named although a field shows it.
pub fn xfa_only_values(doc: &Document) -> Vec<String> {
    let packets = packet_streams(doc);
    if packets.is_empty() {
        return Vec::new();
    }
    let form = fields(doc);
    let mut named: HashMap<&str, Vec<&Field>> = HashMap::new();
    let mut values: HashSet<String> = HashSet::new();
    for f in &form {
        named.entry(last_step(&f.name)).or_default().push(f);
        values.extend(shown_values(f));
    }
    packets
        .into_iter()
        .filter_map(|p| packet_text(doc, p))
        .flat_map(|(xml, _)| leaves(&xml))
        .filter(|leaf| leaf.packet == "datasets" && leaf.data)
        .filter(|leaf| {
            let text = leaf.text.trim();
            // A field bound to data of another name shows the same text; a short one proves nothing.
            let elsewhere = text.chars().count() > 3 && values.contains(text);
            !elsewhere && !named.get(leaf.name.as_str()).is_some_and(|fs| fs.iter().any(|f| holds(f, text)))
        })
        .map(|leaf| leaf.name)
        .take(MAX_NAMED_VALUES)
        .collect()
}

/// A field's value in each way it is written: stored, exported and shown.
fn shown_values(f: &Field) -> Vec<String> {
    let mut out = f.export_values();
    out.extend(f.value.iter().map(|v| f.actions.format_value(v)));
    out.extend(f.value.iter().cloned());
    out.push(f.value.join("\n"));
    out.push(f.display_value());
    out.iter().map(|v| v.trim().to_string()).collect()
}

/// Whether field `f` holds the data value `text`.
fn holds(f: &Field, text: &str) -> bool {
    if f.kind == FieldKind::Text && f.has(flags::PASSWORD) {
        // A password is never kept in the file, so it is not a value to miss.
        return true;
    }
    if matches!(f.kind, FieldKind::CheckBox | FieldKind::Radio) && f.value.is_empty() {
        return matches!(text.to_ascii_lowercase().as_str(), "0" | "off" | "no" | "n" | "false");
    }
    shown_values(f).iter().any(|v| same_value(v, text))
        || (f.kind == FieldKind::CheckBox && matches!(text.to_ascii_lowercase().as_str(), "1" | "on" | "yes" | "y" | "true"))
}

/// Whether two texts are one value: the same words, the same number (`1,234.50` and `1234.5`), or
/// a date of the same numbers in another order (`2026-10-18` and `18.10.2026`).
fn same_value(a: &str, b: &str) -> bool {
    let numbers = |s: &str| {
        let mut parts: Vec<String> =
            s.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map(|p| p.trim_start_matches('0').to_string()).collect();
        parts.sort_unstable();
        parts
    };
    a.split_whitespace().eq(b.split_whitespace())
        || matches!((af::make_number(a), af::make_number(b)), (Some(x), Some(y)) if x == y)
        || (numbers(a).len() == 3 && !a.chars().any(char::is_alphabetic) && numbers(a) == numbers(b))
}

/// The XFA packets that hold a typed password, each with the stream to write in its place, the
/// passwords emptied: ISO 32000-2 Table 231 has a password never stored in the file. A password
/// field is one with the Password flag, or one the template edits as a password. A value that is
/// the field's default stays: its author wrote it.
pub fn xfa_without_passwords(doc: &Document) -> Vec<(ObjRef, Object)> {
    let streams = packet_streams(doc);
    if streams.is_empty() {
        return Vec::new();
    }
    let packets: Vec<(ObjRef, Vec<u8>, bool)> = streams.into_iter().filter_map(|r| packet_text(doc, r).map(|(xml, wide)| (r, xml, wide))).collect();
    // Each password's name with its default.
    let mut names: HashMap<String, String> = HashMap::new();
    for f in fields(doc).iter().filter(|f| f.kind == FieldKind::Text && f.has(flags::PASSWORD)) {
        names.insert(last_step(&f.name).to_string(), f.default.first().cloned().unwrap_or_default());
    }
    for (_, xml, _) in packets.iter().filter(|(_, xml, _)| xml.windows(12).any(|w| w == b"passwordEdit")) {
        let Ok(root) = halopdf_xml::Options::local().parse(xml) else { continue };
        for field in root.find_all("field").filter(|f| f.find("passwordEdit").is_some()) {
            let default = field.child("value").map(El::deep_text).unwrap_or_default().trim().to_string();
            let bound = field.child("bind").and_then(|b| b.attr("ref")).map(last_step);
            for name in field.attr("name").into_iter().chain(bound) {
                names.entry(name.to_string()).or_insert_with(|| default.clone());
            }
        }
    }
    if names.is_empty() {
        return Vec::new();
    }
    let is_password = |leaf: &Leaf| {
        let default = names.get(&leaf.name).or_else(|| names.get(leaf.field.as_deref()?));
        matches!(leaf.packet.as_str(), "datasets" | "form") && default.is_some_and(|d| d != leaf.text.trim())
    };
    packets
        .into_iter()
        .filter_map(|(r, xml, wide)| {
            let mut cuts: Vec<Range<usize>> = leaves(&xml).into_iter().filter(is_password).flat_map(|leaf| leaf.spans).collect();
            if cuts.is_empty() {
                return None;
            }
            cuts.sort_by_key(|c| c.start);
            let mut out = Vec::with_capacity(xml.len());
            let mut at = 0;
            for cut in cuts {
                out.extend_from_slice(xml.get(at..cut.start).unwrap_or_default());
                at = at.max(cut.end);
            }
            out.extend_from_slice(xml.get(at..).unwrap_or_default());
            if wide {
                // An XML declaration in it names the encoding it was stored in.
                let text = String::from_utf8_lossy(&out).into_owned();
                out = [0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
            }
            Some((r, Object::Stream(halopdf_cos::Stream::flate(Dict::new(), &out))))
        })
        .collect()
}

/// Take the XFA out of the document, leaving the form as its fields have it. Whether there was
/// any.
///
/// Reader usage rights go too: they are signed over the form as it was, and a viewer may lock
/// every field of a form whose usage rights are void. In a `signed` document only the form's
/// `/XFA` entry goes: its packets stay in the signed revision whatever is written after it, and
/// freeing them, or changing the catalog, would count as a change the signature does not permit.
pub fn remove_xfa(doc: &mut Document, signed: bool) -> Result<bool, FormError> {
    let Some(root) = doc.root() else { return Ok(false) };
    let Some(mut catalog) = doc.get(root).as_dict().cloned() else { return Ok(false) };
    let Some(entry) = catalog.get(b"AcroForm").cloned() else { return Ok(false) };
    let Some(mut form) = doc.resolve(&entry).as_dict().cloned() else { return Ok(false) };
    if !form.contains(b"XFA") {
        return Ok(false);
    }
    let packets = packet_streams(doc);
    form.remove(b"XFA");
    if !signed {
        for key in FORM_KEYS {
            form.remove(key);
        }
        catalog.remove(b"NeedsRendering");
        drop_usage_rights(doc, &mut catalog);
        write_dates_as_shown(doc)?;
        drop_field_keys(doc, &form)?;
        for packet in packets {
            doc.free(packet);
        }
    }
    match entry.as_ref() {
        Some(r) => doc.set(r, Object::Dict(form)),
        None => catalog.set(b"AcroForm".to_vec(), Object::Dict(form)),
    }
    if !signed || entry.as_ref().is_none() {
        doc.set(root, Object::Dict(catalog));
    }
    Ok(true)
}

/// Take the usage rights (`/Perms /UR3`, or the older `/UR`) off a catalog, keeping the rest of
/// `/Perms`.
fn drop_usage_rights(doc: &mut Document, catalog: &mut Dict) {
    let Some(entry) = catalog.get(b"Perms").cloned() else { return };
    let Some(mut perms) = doc.resolve(&entry).as_dict().cloned() else { return };
    if !perms.contains(b"UR3") && !perms.contains(b"UR") {
        return;
    }
    perms.remove(b"UR3");
    perms.remove(b"UR");
    match entry.as_ref() {
        _ if perms.is_empty() => {
            catalog.remove(b"Perms");
        }
        Some(r) => doc.set(r, Object::Dict(perms)),
        None => catalog.set(b"Perms".to_vec(), Object::Dict(perms)),
    }
}

/// A date or time field laid out from the XFA keeps its value in an edit pattern (or as an ISO
/// date) and shows it in another. An ordinary field can't: other viewers read the value in the
/// pattern it is shown in. So the value is written as shown, and typed that way from now on.
fn write_dates_as_shown(doc: &mut Document) -> Result<(), FormError> {
    for f in fields(doc).iter().filter(|f| f.actions.xfa_date) {
        let shown = |values: &[String]| {
            let v = values.first()?;
            let shown = f.actions.format_value_in(v, &af::ENGLISH_DATE_NAMES);
            (shown != *v).then_some(shown)
        };
        let (value, default) = (shown(&f.value), shown(&f.default));
        let swapped = f.actions.edit_date.is_some() || f.actions.edit_time.is_some();
        if value.is_none() && default.is_none() && !swapped {
            continue;
        }
        if swapped && let Some((_, keystroke)) = af::format_js(&f.actions.format) {
            crate::set_field_script(doc, &f.name, "keystroke", Some(&keystroke))?;
        }
        doc.update_dict(f.obj, |d| {
            for (key, text) in [(b"V".as_slice(), value), (b"DV".as_slice(), default)] {
                if let Some(text) = text {
                    d.set(key.to_vec(), PdfString::text(&text));
                }
            }
        })?;
    }
    Ok(())
}

/// Take [`FIELD_KEYS`] off every field and widget of `form`. Each dictionary, and each `/Kids`
/// array several fields share, is read once.
fn drop_field_keys(doc: &mut Document, form: &Dict) -> Result<(), FormError> {
    let list = |doc: &Document, o: Option<&Object>| -> Vec<ObjRef> {
        o.map(|o| doc.resolve(o)).and_then(|o| o.as_array().map(|a| a.iter().filter_map(Object::as_ref).collect())).unwrap_or_default()
    };
    let mut todo = list(doc, form.get(b"Fields"));
    let (mut seen, mut arrays) = (HashSet::new(), HashSet::new());
    while let Some(r) = todo.pop() {
        if seen.len() >= MAX_FIELDS || !seen.insert(r) {
            continue;
        }
        let Some(d) = doc.get(r).as_dict().cloned() else { continue };
        if FIELD_KEYS.iter().any(|k| d.contains(k)) {
            doc.update_dict(r, |d| {
                for key in FIELD_KEYS {
                    d.remove(key);
                }
            })?;
        }
        let kids = d.get(b"Kids");
        if kids.and_then(Object::as_ref).is_none_or(|k| arrays.insert(k)) {
            todo.extend(list(doc, kids));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
