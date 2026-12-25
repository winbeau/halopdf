//! What goes with the content of a page that a header and footer shrinks to make room for itself (`HeaderFooter::shrink`): the
//! comments, links and form fields on it, which are no part of the content.

use std::collections::HashSet;

use kurbo::Affine;

use super::marks::{MarkKind, read};
use super::place::{content_list, page_list, stream_tag};
use super::{Document, EditError, ObjRef, Object};

/// The entry of a shrink's stream that holds its matrix, when the page's annotations went with the content. Versions before
/// that left them where they were, and must find them there again when the header goes.
pub(crate) const MOVED_KEY: &[u8] = b"PCMovedWith";

/// The matrix `m` as a [`MOVED_KEY`] entry.
pub(crate) fn moved_with(m: [f64; 6]) -> Object {
    Object::Array(m.map(Object::Real).to_vec())
}

/// Every page, with what its headers and footers have made of the places of its annotations in all.
fn moved(doc: &Document) -> Vec<(ObjRef, Affine)> {
    let matrix = |o: &Object| {
        (stream_tag(doc, o).as_deref() == Some(MarkKind::HeaderFooter.tag())).then_some(())?;
        let numbers = read(doc, o, |stream| {
            read(doc, stream.as_dict()?.get(MOVED_KEY)?, |list| {
                list.as_array()?.iter().map(|v| doc.resolve(v).as_f64()).collect::<Option<Vec<f64>>>()
            })
        })?;
        let m = Affine::new(<[f64; 6]>::try_from(numbers).ok()?);
        (m.is_finite() && m.determinant().abs() > 1e-12).then_some(m)
    };
    // Of two shrinks the later one stands first, and works on what the other made of the content.
    let all = |page: &halopdf_model::Page| content_list(doc, page).iter().filter_map(matrix).fold(Affine::IDENTITY, |all, m| all * m);
    page_list(doc).iter().map(|page| (page.obj, all(page))).collect()
}

/// Runs `change`, which adds headers and footers or takes them away, and takes the annotations of each page along with its
/// content where that got smaller by it, or its size back.
pub(crate) fn with_annotations<R>(doc: &mut Document, change: impl FnOnce(&mut Document) -> Result<R, EditError>) -> Result<R, EditError> {
    let before = moved(doc);
    let result = change(doc)?;
    let mut done = HashSet::new();
    for ((page, now), (_, was)) in moved(doc).into_iter().zip(before) {
        let Some(shift) = between(was, now) else { continue };
        halopdf_annot::follow_content(doc, page, shift, &mut done).map_err(|e| EditError::Invalid(e.to_string()))?;
    }
    Ok(result)
}

/// How the content went from where `was` put it to where `now` does; `None` when it stayed.
fn between(was: Affine, now: Affine) -> Option<halopdf_annot::Shift> {
    let [scale, _, _, _, x, y] = (now * was.inverse()).as_coeffs();
    let stayed = (scale - 1.0).abs() < 1e-9 && x.abs() < 1e-6 && y.abs() < 1e-6;
    (!stayed).then_some(halopdf_annot::Shift { scale, by: [x, y] })
}

/// Whether annotations went with the content of their page between `before` and `after`, the same document without and with a
/// header and footer more or fewer.
pub fn annotations_moved(before: &Document, after: &Document) -> bool {
    let (was, now) = (moved(before), moved(after));
    was.iter().zip(&now).any(|((page, was), (_, now))| {
        between(*was, *now).is_some() && after.get(*page).as_dict().is_some_and(|page| page.contains(b"Annots") || page.contains(b"VP"))
    })
}
