//! The fields of one reading of a form, shared, with the widgets of each page at hand.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use super::{Field, Widget};

/// A form's fields as one reading found them. It never changes: an edited document has another one, so what is worked
/// out from it holds as long as it is [the same](Self::same). A clone is the same form.
#[derive(Clone, Default)]
pub struct Form(Arc<Reading>);

#[derive(Default)]
struct Reading {
    fields: Vec<Field>,
    /// Each page's widgets as positions (field, widget), in the order of the fields.
    pages: OnceLock<HashMap<usize, Vec<(usize, usize)>>>,
}

/// A widget on a page, with its place in the form.
#[derive(Clone, Copy, Debug)]
pub struct PageWidget<'a> {
    /// The position of its field among the form's.
    pub field: usize,
    /// Its position among the field's widgets.
    pub widget: usize,
    pub of: &'a Field,
    pub at: &'a Widget,
}

impl Form {
    /// Whether this is the same reading as `other`, not only an equal one.
    pub fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// The widgets on `page` (0-based), hidden ones too, in the order of the fields and of each field's widgets. The
    /// first call goes through the form, later ones only through the page's widgets.
    pub fn on_page(&self, page: usize) -> impl Iterator<Item = PageWidget<'_>> {
        let pages = self.0.pages.get_or_init(|| {
            let mut pages: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
            for (field, f) in self.0.fields.iter().enumerate() {
                for (widget, w) in f.widgets.iter().enumerate() {
                    if let Some(page) = w.page {
                        pages.entry(page).or_default().push((field, widget));
                    }
                }
            }
            pages
        });
        pages.get(&page).into_iter().flatten().filter_map(|&(field, widget)| {
            let of = self.0.fields.get(field)?;
            Some(PageWidget { field, widget, of, at: of.widgets.get(widget)? })
        })
    }
}

impl std::ops::Deref for Form {
    type Target = Vec<Field>;

    fn deref(&self) -> &Vec<Field> {
        &self.0.fields
    }
}

impl AsRef<Vec<Field>> for Form {
    fn as_ref(&self) -> &Vec<Field> {
        &self.0.fields
    }
}

impl From<Vec<Field>> for Form {
    fn from(fields: Vec<Field>) -> Self {
        Self(Arc::new(Reading { fields, pages: OnceLock::new() }))
    }
}

impl<'a> IntoIterator for &'a Form {
    type Item = &'a Field;
    type IntoIter = std::slice::Iter<'a, Field>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.fields.iter()
    }
}

impl PartialEq for Form {
    fn eq(&self, other: &Self) -> bool {
        self.same(other) || self.0.fields == other.0.fields
    }
}

impl PartialEq<Vec<Field>> for Form {
    fn eq(&self, other: &Vec<Field>) -> bool {
        self.0.fields == *other
    }
}

impl std::fmt::Debug for Form {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fields.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FieldValue, fields, form, set_value};
    use halopdf_cos::{Document, ObjRef};

    fn document() -> Document {
        let widget = "/Type /Annot /Subtype /Widget";
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [5 0 R 6 0 R 9 0 R] /DA (/Helv 10 Tf 0 g) >> >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 600 800] >>".into(),
            "<< /Type /Page /Parent 2 0 R /Annots [9 0 R 7 0 R 5 0 R] >>".into(),
            "<< /Type /Page /Parent 2 0 R /Annots [8 0 R] >>".into(),
            format!("<< {widget} /FT /Tx /T (one) /Rect [0 0 10 10] >>"),
            "<< /FT /Tx /T (both) /Kids [7 0 R 8 0 R] >>".into(),
            format!("<< {widget} /Parent 6 0 R /Rect [0 20 10 30] >>"),
            format!("<< {widget} /Parent 6 0 R /Rect [0 40 10 50] >>"),
            format!("<< {widget} /FT /Tx /T (hidden) /F 2 /Rect [0 60 10 70] >>"),
        ];
        let mut out = b"%PDF-1.7\n".to_vec();
        for (i, o) in objects.iter().enumerate() {
            out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
        }
        out.extend_from_slice(b"trailer\n<< /Root 1 0 R >>\n%%EOF\n");
        Document::open(Arc::new(out)).expect("opens")
    }

    /// A page's widgets are those the whole form has on it, in its order.
    #[test]
    fn the_widgets_of_a_page_are_the_forms() {
        let form = form(&document());
        for page in 0..3 {
            let by_hand: Vec<(usize, usize, ObjRef)> = form
                .iter()
                .enumerate()
                .flat_map(|(fi, f)| f.widgets.iter().enumerate().filter(|(_, w)| w.page == Some(page)).map(move |(wi, w)| (fi, wi, w.obj)))
                .collect();
            assert_eq!(form.on_page(page).map(|w| (w.field, w.widget, w.at.obj)).collect::<Vec<_>>(), by_hand, "page {page}");
            assert_eq!(by_hand.len(), [3, 1, 0][page]);
        }
    }

    /// An unchanged document gives the same form again, and an edited one another, with the new value.
    #[test]
    fn an_edited_document_has_another_form() {
        let mut doc = document();
        let before = form(&doc);
        assert!(before.same(&form(&doc)), "read once");
        set_value(&mut doc, "both", &FieldValue::Text("typed".into())).unwrap();
        let after = form(&doc);
        assert!(!before.same(&after));
        let shown = |form: &Form| form.on_page(1).map(|w| w.of.value.clone()).collect::<Vec<_>>();
        assert_eq!((shown(&before), shown(&after)), (vec![vec![]], vec![vec!["typed".to_string()]]));
        assert_eq!(fields(&doc), after.to_vec());
    }
}
