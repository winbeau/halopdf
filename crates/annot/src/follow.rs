//! Annotations that go with the content of their page. A header can shrink what is on a page to make room for itself: each
//! comment, link and form field then stays on what it is on, and goes back with it when the header goes.

use super::create::{finite, normalize};
use super::lookup::{annots, change_annots};
use super::{AnnotError, Dict, Document, HashSet, ObjRef, Object, PdfString};

/// How the content of a page went: a point `p` of it is now at `scale * p + by`, in the page's user space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shift {
    pub scale: f64,
    pub by: [f64; 2],
}

/// How deep lists of numbers are read: `/InkList` and `/Path` are lists of lists.
const DEPTH: usize = 3;

/// Takes the annotations of `page`, and the areas of it that have a scale to measure by, along with its content.
///
/// Whoever draws an annotation fits its appearance into its rectangle (ISO 32000-2 §12.5.5), so that scales with it. What
/// another appearance would be drawn from, the widths of lines and the sizes of text, is scaled too; a field's text size only
/// where the field's box gives it. An icon, as a note's, and the window of a note keep their size, and their top left corner
/// goes along. `done` holds what has gone already, for a document that lists one annotation on several pages.
pub fn follow_content(doc: &mut Document, page: ObjRef, shift: Shift, done: &mut HashSet<ObjRef>) -> Result<(), AnnotError> {
    if !(finite(&[shift.scale, shift.by[0], shift.by[1]]) && shift.scale > 0.0) {
        return Err(AnnotError::Invalid("invalid scale".into()));
    }
    measured_areas(doc, page, shift)?;
    let shared = doc.get(page).as_dict().and_then(|d| d.reference(b"Annots"));
    if shared.is_some_and(|list| !done.insert(list)) {
        return Ok(());
    }
    let mut list = annots(doc, page);
    let mut pending: Vec<ObjRef> = Vec::new();
    for entry in &mut list {
        match entry {
            Object::Ref(r) => pending.push(*r),
            Object::Dict(d) => {
                pending.extend(d.reference(b"Popup"));
                follow(doc, d, shift);
            }
            _ => {}
        }
    }
    if list.is_empty() {
        return Ok(());
    }
    while let Some(r) = pending.pop() {
        if !done.insert(r) {
            continue;
        }
        let Some(mut d) = doc.get(r).as_dict().cloned() else { continue };
        pending.extend(d.reference(b"Popup"));
        follow(doc, &mut d, shift);
        doc.set(r, Object::Dict(d));
    }
    change_annots(doc, page, list)
}

fn follow(doc: &Document, d: &mut Dict, shift: Shift) {
    let Shift { scale, by: [right, up] } = shift;
    let point = |i: usize, v: f64| scale * v + if i.is_multiple_of(2) { right } else { up };
    let length = |_: usize, v: f64| scale * v;
    let icon = matches!(d.name(b"Subtype"), Some(b"Text" | b"FileAttachment" | b"Sound" | b"Popup"));
    if let Some([x0, y0, x1, y1]) = rect(doc, d.get(b"Rect")) {
        let [left, top] = [point(0, x0), point(1, y1)];
        let to = if icon { [left, top - (y1 - y0), left + (x1 - x0), top] } else { [left, point(1, y0), point(0, x1), top] };
        d.set(b"Rect".to_vec(), Object::Array(to.map(Object::Real).to_vec()));
    }
    if icon {
        return;
    }
    let mut each = |keys: &[&[u8]], to: &dyn Fn(usize, f64) -> f64| {
        for key in keys {
            if let Some(value) = d.get(key).map(|value| mapped(doc, value, to, DEPTH)) {
                d.set(key.to_vec(), value);
            }
        }
    };
    each(&[b"QuadPoints", b"L", b"CL", b"Vertices", b"InkList", b"Path"], &point);
    each(&[b"RD", b"Border", b"LL", b"LLE", b"LLO", b"CO"], &length);
    if let Some(mut style) = d.get(b"BS").and_then(|style| doc.resolve(style).as_dict().cloned()) {
        for key in [b"W", b"D"] {
            if let Some(value) = style.get(key).map(|value| mapped(doc, value, &length, DEPTH)) {
                style.set(key.to_vec(), value);
            }
        }
        d.set(b"BS".to_vec(), Object::Dict(style));
    }
    if let Some(measure) = d.get(b"Measure").and_then(|measure| measured(doc, measure, scale)) {
        d.set(b"Measure".to_vec(), measure);
    }
    let string = |key: &[u8]| d.get(key).map(|value| doc.resolve(value)).and_then(|value| value.as_string().cloned());
    let (look, style, rich) = (string(b"DA"), string(b"DS"), string(b"RC"));
    if let Some(da) = look.and_then(|da| default_appearance(&da.bytes, scale)) {
        d.set(b"DA".to_vec(), PdfString::literal(da));
    }
    if let Some(ds) = style {
        d.set(b"DS".to_vec(), PdfString::text(&points_in(&ds.to_text(), scale)));
    }
    if let Some(rc) = rich {
        d.set(b"RC".to_vec(), PdfString::text(&rich_text(&rc.to_text(), scale)));
    }
}

/// The rectangle `value`, unless it is none or has no size at all, as that of a signature that isn't shown.
fn rect(doc: &Document, value: Option<&Object>) -> Option<[f64; 4]> {
    let value = doc.resolve(value?);
    let numbers: Vec<f64> = value.as_array()?.iter().map(|v| doc.resolve(v).as_f64()).collect::<Option<_>>()?;
    let [x0, y0, x1, y1] = normalize(<[f64; 4]>::try_from(numbers).ok()?);
    (finite(&[x0, y0, x1, y1]) && (x0 < x1 || y0 < y1)).then_some([x0, y0, x1, y1])
}

/// `value`, a number or a list of numbers or of such lists, with `to` of each number and its place in its list.
fn mapped(doc: &Document, value: &Object, to: &dyn Fn(usize, f64) -> f64, depth: usize) -> Object {
    let at = |i: usize, value: &Object| {
        let read = doc.resolve(value);
        match read.as_f64() {
            Some(v) if v.is_finite() => Object::Real(to(i, v)),
            _ if depth > 0 && read.as_array().is_some() => mapped(doc, value, to, depth - 1),
            _ => value.clone(),
        }
    };
    match doc.resolve(value).as_array() {
        Some(items) => Object::Array(items.iter().enumerate().map(|(i, item)| at(i, item)).collect()),
        None => at(0, value),
    }
}

/// The areas of `page` that have a scale of their own (its viewports, §12.9) go along, and a point of the page then stands for
/// as much more as the drawing on it got smaller.
fn measured_areas(doc: &mut Document, page: ObjRef, shift: Shift) -> Result<(), AnnotError> {
    let areas = doc.get(page).as_dict().and_then(|d| d.get(b"VP")).and_then(|areas| doc.resolve(areas).as_array().cloned());
    let Some(areas) = areas.filter(|areas| !areas.is_empty()) else { return Ok(()) };
    let gone = areas.iter().map(|area| {
        let Some(mut area) = doc.resolve(area).as_dict().cloned() else { return area.clone() };
        let point = |i: usize, v: f64| shift.scale * v + if i.is_multiple_of(2) { shift.by[0] } else { shift.by[1] };
        if let Some(value) = area.get(b"BBox").map(|value| mapped(doc, value, &point, 0)) {
            area.set(b"BBox".to_vec(), value);
        }
        if let Some(measure) = area.get(b"Measure").and_then(|measure| measured(doc, measure, shift.scale)) {
            area.set(b"Measure".to_vec(), measure);
        }
        Object::Dict(area)
    });
    let gone = Object::Array(gone.collect());
    Ok(doc.update_dict(page, |d| d.set(b"VP".to_vec(), gone))?)
}

/// `measure` for a drawing `scale` times as large: the factors of its first units for x and y (Table 268), from which its
/// lengths and areas come. `None` for one that isn't of that kind.
fn measured(doc: &Document, measure: &Object, scale: f64) -> Option<Object> {
    let mut measure = doc.resolve(measure).as_dict()?.clone();
    for axis in [b"X", b"Y"] {
        let Some(mut formats) = measure.get(axis).and_then(|formats| doc.resolve(formats).as_array().cloned()) else { continue };
        let Some(first) = formats.first_mut() else { continue };
        let mut format = doc.resolve(first).as_dict()?.clone();
        let factor = doc.resolve(format.get(b"C")?).as_f64().filter(|c| c.is_finite())?;
        format.set(b"C".to_vec(), Object::Real(factor / scale));
        *first = Object::Dict(format);
        measure.set(axis.to_vec(), Object::Array(formats));
    }
    Some(Object::Dict(measure))
}

/// The default appearance `da` with its text `scale` times as large. `None` when it sets no size, or 0, which fits the text
/// to its box.
fn default_appearance(da: &[u8], scale: f64) -> Option<Vec<u8>> {
    let words: Vec<&[u8]> = da.split(u8::is_ascii_whitespace).filter(|word| !word.is_empty()).collect();
    let at = words.iter().rposition(|word| *word == b"Tf")?.checked_sub(1)?;
    let size: f64 = std::str::from_utf8(words.get(at)?).ok()?.parse().ok()?;
    if !(size.is_finite() && size > 0.0) {
        return None;
    }
    let size = written(size * scale);
    Some(words.iter().enumerate().map(|(i, word)| if i == at { size.as_bytes() } else { word }).collect::<Vec<_>>().join(&b' '))
}

/// The size `value` as text, so exactly that what was scaled and is scaled back comes out as it was: within half a
/// thousandth of a size with two decimals it is that one.
fn written(value: f64) -> String {
    let plain = (value * 100.0).round() / 100.0;
    let text = format!("{:.5}", if (value - plain).abs() < 5e-4 { plain } else { value });
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The CSS `style` with every length in points `scale` times as long.
fn points_in(style: &str, scale: f64) -> String {
    let mut out = String::new();
    let mut rest = style;
    while let Some(unit) = rest.find("pt") {
        let (before, after) = rest.split_at(unit);
        let digits = before.bytes().rev().take_while(|b| b.is_ascii_digit() || *b == b'.').count();
        let (text, number) = before.split_at(before.len() - digits);
        let ends = !after.bytes().nth(2).is_some_and(|b| b.is_ascii_alphanumeric());
        out.push_str(text);
        match number.parse::<f64>() {
            Ok(value) if ends => out.push_str(&written(value * scale)),
            _ => out.push_str(number),
        }
        out.push_str("pt");
        rest = after.get(2..).unwrap_or_default();
    }
    out + rest
}

/// The rich text `text` with the lengths in its tags `scale` times as long. What is written between the tags stays.
fn rich_text(text: &str, scale: f64) -> String {
    let mut out = String::new();
    for (i, part) in text.split('<').enumerate() {
        match part.split_once('>').filter(|_| i > 0) {
            Some((tag, said)) => out.extend(["<", &points_in(tag, scale), ">", said]),
            None if i > 0 => out.extend(["<", part]),
            None => out.push_str(part),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_of_text_are_scaled_wherever_they_are_written() {
        let da = |da: &str, scale| default_appearance(da.as_bytes(), scale).map(|da| String::from_utf8(da).unwrap());
        assert_eq!(da("0 g  /Helv 12 Tf\n1 0 0 RG", 0.5).as_deref(), Some("0 g /Helv 6 Tf 1 0 0 RG"));
        assert_eq!(da("/Helv 0 Tf 0 g", 0.5), None, "fitted to its box");
        for none in ["", "Tf", "/Helv Tf", "/Helv x Tf", "0 g"] {
            assert_eq!(da(none, 0.5), None, "{none}");
        }
        assert_eq!(points_in("font: bold Helvetica 12.5pt; margin:4pt 2px; x:apt", 2.0), "font: bold Helvetica 25pt; margin:8pt 2px; x:apt");
        let rich = "<body style=\"font-size:12pt\"><p>Set in 12pt &lt; 3pt</p></body>";
        assert_eq!(rich_text(rich, 0.5), "<body style=\"font-size:6pt\"><p>Set in 12pt &lt; 3pt</p></body>");
        // There and back again.
        for scale in [0.913_4, 0.5, 0.777_7, 0.94] {
            for size in ["0 g /Helv 11.5 Tf", "0 g /Helv 7.25 Tf", "0 g /Helv 120 Tf"] {
                let small = da(size, scale).unwrap();
                assert_eq!(da(&small, 1.0 / scale).as_deref(), Some(size), "{small}");
            }
            assert_eq!(rich_text(&rich_text(rich, scale), 1.0 / scale), rich);
        }
    }
}
