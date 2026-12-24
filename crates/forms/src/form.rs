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
