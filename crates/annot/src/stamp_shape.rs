//! How large a stamp is and how it is turned. A stamp's `/Rect` is upright whatever the stamp does, so a turned one keeps
//! its angle in its appearance's `/Matrix` and its `/Rect` is the box around it.

use halopdf_content::Matrix;
use halopdf_cos::Stream;

use super::create::{finite, num_array};
use super::lookup::{annot_dict, annot_ref, annots, page_ref};
use super::modify::{touch, unlocked};
use super::{AnnotError, Dict, Document, Meta, ObjRef, Object, appearance};

/// The angle a stamp is turned by beyond the quarter turns of its page and its size before that: `[degrees width height]`.
/// Redrawing the appearance needs both, as the box around a turned stamp tells neither.
const TURNED: &[u8] = b"PCTurned";

/// The largest side of a stamp, in points: the largest page.
const MAX_SIDE: f64 = 14_400.0;

/// The size and angle of a stamp as it is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StampShape {
    /// Along and across the stamp's own base line, in user space units.
    pub width: f64,
    pub height: f64,
    /// The angle of its base line in user space, in degrees counterclockwise from the right. On a page shown turned by
    /// 90 degrees an upright stamp has 90.
    pub turn: f64,
}

fn four(d: &Dict, key: &[u8]) -> Option<[f64; 4]> {
    let v: Vec<f64> = d.get(key)?.as_array()?.iter().filter_map(Object::as_f64).collect();
    <[f64; 4]>::try_from(v).ok().filter(|v| finite(v))
}

fn upright(r: [f64; 4]) -> [f64; 4] {
    [r[0].min(r[2]), r[1].min(r[3]), r[0].max(r[2]), r[1].max(r[3])]
}

/// `form`'s own box and the map from it to the page when a viewer fits it to `rect` (ISO 32000-2 §12.5.5).
fn drawn(form: &Dict, rect: [f64; 4]) -> Option<([f64; 4], Matrix)> {
    let own = upright(four(form, b"BBox")?);
    let given: Option<Vec<f64>> = form.get(b"Matrix").and_then(Object::as_array).map(|m| m.iter().filter_map(Object::as_f64).collect());
    let matrix = Matrix(given.and_then(|m| <[f64; 6]>::try_from(m).ok()).unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]));
    let (around, rect) = (matrix.bbox(own), upright(rect));
    let (w, h) = (around[2] - around[0], around[3] - around[1]);
    if !(w > 0.0 && h > 0.0) {
        return None;
    }
    let (sx, sy) = ((rect[2] - rect[0]) / w, (rect[3] - rect[1]) / h);
    let fit = Matrix([sx, 0.0, 0.0, sy, rect[0] - around[0] * sx, rect[1] - around[1] * sy]);
    let map = matrix.then(&fit);
    map.0.iter().all(|v| v.is_finite()).then_some((own, map))
}

fn shape_of(own: [f64; 4], map: Matrix) -> StampShape {
    let [a, b, c, d, ..] = map.0;
    let (w, h) = (own[2] - own[0], own[3] - own[1]);
    StampShape { width: a.hypot(b) * w, height: c.hypot(d) * h, turn: b.atan2(a).to_degrees() }
}

/// The normal appearance of stamp `d`, with its reference.
fn normal(doc: &Document, d: &Dict) -> Option<(ObjRef, Stream)> {
    let ap = doc.resolve(d.get(b"AP")?);
    let r = ap.as_dict()?.reference(b"N")?;
    match &*doc.get(r) {
        Object::Stream(s) => Some((r, s.clone())),
        _ => None,
    }
}

/// The size and angle of the stamp at `index` on `page`; `None` when it is no stamp, or draws nothing.
pub fn stamp_shape(doc: &Document, page: usize, index: usize) -> Option<StampShape> {
    let entry = annots(doc, page_ref(doc, page).ok()?).get(index).cloned()?;
    let resolved = doc.resolve(&entry);
    let d = resolved.as_dict().filter(|d| d.name(b"Subtype") == Some(b"Stamp"))?;
    let (_, form) = normal(doc, d)?;
    let (own, map) = drawn(&form.dict, four(d, b"Rect")?)?;
    Some(shape_of(own, map))
}

/// Whether the comment at `index` on `page` is a stamp made of a picture, whose sides belong together.
pub fn is_picture_stamp(doc: &Document, page: usize, index: usize) -> bool {
    let Some(entry) = page_ref(doc, page).ok().and_then(|p| annots(doc, p).get(index).cloned()) else { return false };
    doc.resolve(&entry).as_dict().is_some_and(|d| d.name(b"Subtype") == Some(b"Stamp") && d.contains(b"PCPicture"))
}

/// The quarter turns the appearance builder draws stamp `d` with, for the page it was added to.
fn quarters(d: &Dict) -> f64 {
    (appearance::picture_turn(d) + appearance::stamp_turn(d)).rem_euclid(360) as f64
}

/// Gives the stamp at `index` on `page` another size or angle. Its centre stays.
pub fn set_stamp_shape(doc: &mut Document, page: usize, index: usize, shape: StampShape, meta: &Meta) -> Result<(), AnnotError> {
    let invalid = |why: &str| AnnotError::Invalid(why.into());
    let StampShape { width, height, turn } = shape;
    if !finite(&[width, height, turn]) || !(1.0..=MAX_SIDE).contains(&width) || !(1.0..=MAX_SIDE).contains(&height) {
        return Err(invalid("a stamp is between 1 and 14400 points wide and high"));
    }
    if stamp_shape(doc, page, index).is_none() {
        return Err(invalid("this comment is not a stamp whose size and angle can be set"));
    }
    let (_, r) = annot_ref(doc, page, index)?;
    unlocked(doc, r)?;
    let d = annot_dict(doc, r);
    let rect = four(&d, b"Rect").ok_or_else(|| invalid("the stamp's rectangle can't be read"))?;
    let (_, mut form) = normal(doc, &d).ok_or_else(|| invalid("the stamp has no appearance"))?;
    let (own, map) = drawn(&form.dict, rect).ok_or_else(|| invalid("the stamp draws nothing"))?;
    let centre = [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0];
    let (sin, cos) = turn.to_radians().sin_cos();
    let mirrored = map.0[0] * map.0[3] - map.0[1] * map.0[2] < 0.0;
    let (kx, ky) = (width / (own[2] - own[0]), height / (own[3] - own[1]) * if mirrored { -1.0 } else { 1.0 });
    let middle = [(own[0] + own[2]) / 2.0, (own[1] + own[3]) / 2.0];
    let axes = [cos * kx, sin * kx, -sin * ky, cos * ky];
    let placed = Matrix([
        axes[0],
        axes[1],
        axes[2],
        axes[3],
        centre[0] - middle[0] * axes[0] - middle[1] * axes[2],
        centre[1] - middle[0] * axes[1] - middle[1] * axes[3],
    ]);
    let around = placed.bbox(own);
    form.dict.set(b"Matrix".to_vec(), num_array(&placed.0));
    // A form of its own: a copy of the stamp may draw the old one.
    let drawing = doc.add(Object::Stream(form));
    // Beyond the quarter turns the builder draws it with, from its size as the builder lays it out.
    let quarters = quarters(&d);
    let beyond = (turn - quarters + 180.0).rem_euclid(360.0) - 180.0;
    let sideways = (quarters / 90.0).round() as i64 % 2 != 0;
    let (w, h) = if sideways { (height, width) } else { (width, height) };
    doc.update_dict(r, |d| {
        d.set(b"Rect".to_vec(), num_array(&around));
        let mut ap = Dict::new();
        ap.set(b"N".to_vec(), Object::Ref(drawing));
        d.set(b"AP".to_vec(), Object::Dict(ap));
        if beyond.abs() < 1e-6 {
            d.remove(TURNED);
        } else {
            d.set(TURNED.to_vec(), num_array(&[beyond, w, h]));
        }
        touch(d, meta);
    })?;
    Ok(())
}

/// The box and angle of stamp `d` before it was turned beyond its page's quarters: what its appearance is laid out in.
/// `None` for one that isn't.
pub(crate) fn before_turning(d: &Dict) -> Option<([f64; 4], f64)> {
    let v: Vec<f64> = d.get(TURNED)?.as_array()?.iter().filter_map(Object::as_f64).collect();
    let [turn, w, h] = <[f64; 3]>::try_from(v).ok().filter(|v| finite(v) && v[1] > 0.0 && v[2] > 0.0)?;
    let rect = upright(four(d, b"Rect")?);
    let (sin, cos) = turn.to_radians().sin_cos();
    let (around_w, around_h) = (w * cos.abs() + h * sin.abs(), w * sin.abs() + h * cos.abs());
    // Its box may have been made larger or smaller since.
    let k = ((rect[2] - rect[0]) / around_w).min((rect[3] - rect[1]) / around_h);
    let (cx, cy, hw, hh) = ((rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0, w * k / 2.0, h * k / 2.0);
    (k.is_finite() && k > 0.0).then_some(([cx - hw, cy - hh, cx + hw, cy + hh], turn))
}

/// `d` as it was before it was turned, for the appearance builder.
pub(crate) fn unturned(d: &Dict, rect: [f64; 4]) -> Dict {
    let mut d = d.clone();
    d.remove(TURNED);
    d.set(b"Rect".to_vec(), num_array(&rect));
    d
}

/// `form`, drawn for `rect`, turned about its centre by `turn` degrees.
pub(crate) fn turned(mut form: Stream, rect: [f64; 4], turn: f64) -> Option<Stream> {
    let (_, map) = drawn(&form.dict, rect)?;
    let (sin, cos) = turn.to_radians().sin_cos();
    let (cx, cy) = ((rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0);
    let about = Matrix([cos, sin, -sin, cos, cx - cx * cos + cy * sin, cy - cx * sin - cy * cos]);
    form.dict.set(b"Matrix".to_vec(), num_array(&map.then(&about).0));
    Some(form)
}

/// The images the document's picture stamps draw, each once, for a new stamp of the same picture to draw too.
pub fn stamp_pictures(doc: &Document) -> Vec<ObjRef> {
    let mut seen = Vec::new();
    for page in super::lookup::page_refs(doc).unwrap_or_default() {
        for entry in annots(doc, page) {
            let resolved = doc.resolve(&entry);
            let Some(d) = resolved.as_dict().filter(|d| matches!(d.get(b"PCPictureImage"), Some(Object::Bool(true)))) else { continue };
            if let Some(picture) = d.reference(b"PCPicture").filter(|p| !seen.contains(p)) {
                seen.push(picture);
            }
        }
    }
    seen
}
