//! Whether what a document refers to is there, left out on purpose, or lost.

use std::sync::Arc;

use halopdf_cos::{Document, ObjRef, Object};

/// What a value names, through any references.
pub enum Held {
    /// Null, or an object the file says it doesn't have: it draws nothing, and nothing is missing.
    Nothing,
    /// An object that can't be read, or that the file doesn't account for.
    Lost,
    Object(Arc<Object>),
}

pub fn held(doc: &Document, value: &Object) -> Held {
    let mut value = Arc::new(value.clone());
    // A ring of references, or a chain no writer makes, names nothing that can be read.
    for _ in 0..32 {
        let Some(ObjRef { num, generation }) = Object::as_ref(&value) else {
            return if matches!(&*value, Object::Null) { Held::Nothing } else { Held::Object(value) };
        };
        match doc.try_get(num) {
            Err(_) => return Held::Lost,
            Ok(o) if matches!(&*o, Object::Null) => {
                // A number the file lists, as free or as an object that is null, is left out on
                // purpose, and so is one an edit removed. One it doesn't list went missing with a
                // part of the file, and one it calls free but holds is there for no one to read.
                let on_purpose = doc.is_edited(num) || doc.xref_entry(num).is_some() && !doc.holds_freed_object(num);
                return if on_purpose { Held::Nothing } else { Held::Lost };
            }
            // The object the reference means has another generation: views and saves take it for none.
            Ok(_) if !doc.accepted_generations(num).contains(&generation) => return Held::Lost,
            Ok(o) => value = o,
        }
    }
    Held::Lost
}
