//! What a name in content stands for: whose resources it is looked up in.
//!
//! The renderer answers the same question (`halopdf_syntax::page::Resources`), and the two must agree: what a page shows by a
//! name that redaction does not find stays under the mark.

use halopdf_cos::{Dict, Document, Object};

/// The kinds of names content draws with. Property lists (`/Properties`) are looked up apart.
const DRAWN: [&[u8]; 6] = [b"XObject", b"Font", b"ExtGState", b"ColorSpace", b"Pattern", b"Shading"];

/// These apply to all that is drawn with the dictionary they are in. They are no names that content uses.
const DEFAULT_SPACES: [&[u8]; 3] = [b"DefaultGray", b"DefaultRGB", b"DefaultCMYK"];

/// The `/Resources` of `dict`, a form's or a font's, if it has any. An entry that is null, or an object the file does not have, is
/// as good as none (ISO 32000-2 §7.3.7).
pub fn entry<'a>(doc: &Document, dict: &'a Dict) -> Option<&'a Object> {
    dict.get(b"Resources").filter(|own| !matches!(&*doc.resolve(own), Object::Null))
}

/// The resources of a form that has no `/Resources` ([`entry`]), drawn from content that uses `caller` on a page with `page`
/// ([`Page::dict`](crate::Page::dict)'s). `None` when they are `caller` as it is, as always when the page itself draws the form.
///
/// They should be the page's (ISO 32000-2 §7.8.3), but other programs look in those of the form that draws it, and files rely on
/// that. So a name is what the caller calls so, and else what the page does. Only a property list is the page's first: which layer
/// content is on, and what text it stands for, is what the standard says.
pub fn lent(doc: &Document, caller: &Dict, page: &Dict) -> Option<Dict> {
    if std::ptr::eq(caller, page) {
        return None;
    }
    let mut lent = Names::of(doc, caller);
    for kind in DRAWN {
        lent.add(page, kind, false);
    }
    lent.add(page, b"Properties", true);
    lent.changed()
}

/// What a page or page-tree node with the `/Resources` `own` draws with instead, below a node that draws with `above`: those, when
/// its own are no dictionary, and the pictures and forms they list when it is one without entries, as all of them would be lost
/// otherwise. `None` when it draws with its own as it is.
pub(crate) fn in_place_of(doc: &Document, own: &Object, above: &Object) -> Option<Object> {
    match doc.resolve(own).as_dict() {
        None => Some(above.clone()),
        Some(own) if own.is_empty() => {
            let drawn = doc.resolve(above).as_dict()?.get(b"XObject")?.clone();
            Some(Object::Dict(Dict::from_iter([(b"XObject".to_vec(), drawn)])))
        }
        Some(_) => None,
    }
}

/// A resource dictionary that names are added to, copied when the first one is.
struct Names<'a> {
    doc: &'a Document,
    first: &'a Dict,
    all: Option<Dict>,
}

impl<'a> Names<'a> {
    fn of(doc: &'a Document, first: &'a Dict) -> Self {
        Self { doc, first, all: None }
    }

    /// Adds the names of this `kind` in `more`: those there are none of yet, or with `over` in place of those there are. A name
    /// said to be null, or an object the file does not have, is not there.
    fn add(&mut self, more: &Dict, kind: &[u8], over: bool) {
        let doc = self.doc;
        let of = |dict: &Dict| dict.get(kind).map(|names| doc.resolve(names));
        let there = |value: &Object| !matches!(&*doc.resolve(value), Object::Null);
        let Some(more) = of(more) else { return };
        let Some(more) = more.as_dict().filter(|more| !more.is_empty()) else { return };
        let had = of(self.first);
        let had = had.as_deref().and_then(Object::as_dict);
        let mut names: Option<Dict> = None;
        for (name, value) in more.iter() {
            let old = had.and_then(|had| had.get(name));
            if old == Some(value) || (kind == b"ColorSpace" && DEFAULT_SPACES.contains(&name.as_slice())) {
                continue;
            }
            if if over { there(value) } else { !old.is_some_and(there) } {
                names.get_or_insert_with(|| had.cloned().unwrap_or_default()).set(name.clone(), value.clone());
            }
        }
        if let Some(names) = names {
            self.all.get_or_insert_with(|| self.first.clone()).set(kind.to_vec(), Object::Dict(names));
        }
    }

    fn changed(self) -> Option<Dict> {
        self.all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dict(text: &str) -> Dict {
        let doc = document(text);
        doc.get(halopdf_cos::ObjRef::new(1, 0)).as_dict().cloned().unwrap()
    }

    /// A document whose object 1 is `first`; object 2 is a font, 3 another one, and there is no 9.
    fn document(first: &str) -> Document {
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut at = Vec::new();
        for (i, object) in [first, "<< /BaseFont /Two >>", "<< /BaseFont /Three >>", "<< /Type /Catalog >>"].iter().enumerate() {
            at.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
        }
        let xref = out.len();
        out.extend_from_slice(b"xref\n0 5\n0000000000 65535 f \n");
        for at in at {
            out.extend_from_slice(format!("{at:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(format!("trailer\n<< /Size 5 /Root 4 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes());
        Document::open(std::sync::Arc::new(out)).unwrap()
    }

    #[test]
    fn a_lent_name_is_the_callers_and_else_the_pages() {
        let doc = document("<< >>");
        let page = dict("<< /Font << /A 2 0 R /B 2 0 R /C 2 0 R /D 2 0 R >> /XObject << /X 2 0 R >> >>");
        let caller = dict("<< /Font << /A 3 0 R /B null /C 9 0 R >> >>");
        // One said to be null, or not in the file, is the page's.
        let want = dict("<< /Font << /A 3 0 R /B 2 0 R /C 2 0 R /D 2 0 R >> /XObject << /X 2 0 R >> >>");
        let found = lent(&doc, &caller, &page).unwrap();
        for kind in [b"Font".as_slice(), b"XObject"] {
            assert_eq!(found.get(kind), want.get(kind));
        }
        assert_eq!(lent(&doc, &page, &page), None);
        assert_eq!(lent(&doc, &page, &dict("<< /Font << /A 3 0 R >> /XObject 7 >>")), None, "nothing to add");
    }

    #[test]
    fn a_lent_property_list_is_the_pages_first() {
        let doc = document("<< >>");
        let page = dict("<< /Properties << /A 2 0 R /B 9 0 R >> >>");
        let caller = dict("<< /Properties << /A 3 0 R /B 3 0 R /C 3 0 R >> >>");
        assert_eq!(lent(&doc, &caller, &page), Some(dict("<< /Properties << /A 2 0 R /B 3 0 R /C 3 0 R >> >>")));
    }

    #[test]
    fn a_default_colour_space_stays_with_its_dictionary() {
        let doc = document("<< >>");
        let page = dict("<< /ColorSpace << /DefaultRGB [/CalRGB << >>] /C /DeviceRGB >> >>");
        assert_eq!(lent(&doc, &dict("<< >>"), &page), Some(dict("<< /ColorSpace << /C /DeviceRGB >> >>")));
    }

    #[test]
    fn a_null_entry_is_none() {
        let doc = document("<< >>");
        for (own, there) in
            [("", false), ("/Resources null", false), ("/Resources 99 0 R", false), ("/Resources << >>", true), ("/Resources 5", true)]
        {
            assert_eq!(entry(&doc, &dict(&format!("<< {own} >>"))).is_some(), there, "{own}");
        }
    }

    #[test]
    fn an_empty_dictionary_has_the_pictures_listed_above() {
        let doc = document("<< >>");
        let object = |text: &str| Object::Dict(dict(text));
        let above = object("<< /Font << /A 2 0 R >> /XObject << /X 2 0 R >> /Properties << /P 2 0 R >> >>");
        assert_eq!(in_place_of(&doc, &object("<< >>"), &above), Some(object("<< /XObject << /X 2 0 R >> >>")));
        for own in ["<< /XObject << >> >>", "<< /ProcSet [/PDF] >>"] {
            assert_eq!(in_place_of(&doc, &object(own), &above), None, "{own}");
        }
        assert_eq!(in_place_of(&doc, &object("<< >>"), &object("<< /Font << /A 2 0 R >> >>")), None);
        assert_eq!(in_place_of(&doc, &Object::Null, &above), Some(above), "no dictionary at all");
    }
}
