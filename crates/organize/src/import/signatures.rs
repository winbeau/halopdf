//! What a copied page keeps of a digital signature: its look, not the signature.
//!
//! A signature vouches for the bytes of the file it was made in. In a copy of the page it can only
//! be found invalid, and the new file would count as signed: the edits that rewrite a file
//! (redaction, a password) are refused there. So the field stays behind, and what it showed on the
//! page, a company's seal say, comes along as a stamp.

use super::copy::MAX_COPY_DEPTH;
use super::{Dict, Document, ObjRef, Object};

/// Whether field or widget `d` holds a digital signature, its own or one of a field above it.
pub(super) fn is_signed(doc: &Document, d: &Dict) -> bool {
    let (mut signature_field, mut signed) = (false, false);
    let mut look = |d: &Dict| -> Option<bool> {
        if !signature_field && let Some(kind) = d.get(b"FT") {
            if doc.resolve(kind).as_name() != Some(b"Sig") {
                return Some(false);
            }
            signature_field = true;
        }
        if !signed && let Some(value) = d.get(b"V") {
            if doc.resolve(value).as_dict().is_none() {
                return Some(false);
            }
            signed = true;
        }
        (signature_field && signed).then_some(true)
    };
    if let Some(answer) = look(d) {
        return answer;
    }
    let mut above = d.reference(b"Parent");
    for _ in 0..MAX_COPY_DEPTH {
        let Some(node) = above.map(|r| doc.get(r)) else { return false };
        let Some(d) = node.as_dict() else { return false };
        if let Some(answer) = look(d) {
            return answer;
        }
        above = d.reference(b"Parent");
    }
    false
}

/// [`is_signed`] for the object `r`.
pub(super) fn is_signed_object(doc: &Document, r: ObjRef) -> bool {
    let object = doc.get(r);
    object.as_dict().is_some_and(|d| (d.contains(b"FT") || d.contains(b"T") || d.name(b"Subtype") == Some(b"Widget")) && is_signed(doc, d))
}

/// The stamp that shows what the signature's `widget` shows, its values still those of `doc`; `None`
/// for a signature that shows nothing.
pub(super) fn as_stamp(doc: &Document, widget: &Dict) -> Option<Dict> {
    const PRINT: i64 = 4;
    // Invisible, Hidden, NoView.
    const UNSEEN: i64 = 1 | 2 | 32;
    let flags = widget.get(b"F").and_then(|f| doc.resolve(f).as_int()).unwrap_or(0);
    let rect: Vec<f64> = doc.resolve(widget.get(b"Rect")?).as_array()?.iter().filter_map(|x| doc.resolve(x).as_f64()).collect();
    let &[x0, y0, x1, y1] = rect.as_slice() else { return None };
    let appearances = doc.resolve(widget.get(b"AP")?);
    let normal = appearances.as_dict()?.get(b"N")?;
    if flags & UNSEEN != 0 || x0 == x1 || y0 == y1 || !matches!(&*doc.resolve(normal), Object::Stream(_)) {
        return None;
    }
    let mut looks = Dict::new();
    looks.set(b"N".to_vec(), normal.clone());
    let mut stamp = Dict::new();
    stamp.set(b"Type".to_vec(), Object::name("Annot"));
    stamp.set(b"Subtype".to_vec(), Object::name("Stamp"));
    stamp.set(b"Rect".to_vec(), Object::Array(rect.into_iter().map(Object::Real).collect()));
    stamp.set(b"F".to_vec(), Object::Int(flags & PRINT));
    stamp.set(b"AP".to_vec(), Object::Dict(looks));
    if let Some(layer) = widget.get(b"OC") {
        stamp.set(b"OC".to_vec(), layer.clone());
    }
    Some(stamp)
}
