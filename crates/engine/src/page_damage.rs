//! Pages whose content the file holds only in part, looked for so that the user hears of them: a
//! viewer draws what it can read of such a page, and nothing on it says that something is missing.

use halopdf_cos::{DecodeBudget, Dict, ObjRef, Object};

use crate::Document;

/// How much of a page's own content can't be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageDamage {
    /// A part of it: a content stream breaks off, is missing, or holds what is no drawing
    /// instruction. The page may lack something, or show it wrongly.
    Partial,
    /// All of it: the page looks blank.
    Whole,
}

/// A page found by [`PageCheck::run`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DamagedPage {
    /// The page, 0-based.
    pub page: usize,
    pub damage: PageDamage,
}

/// The pages of a document as they were when [`Document::page_check`] was called, to be looked
/// through away from the interface's thread: every page's content is decoded.
pub struct PageCheck {
    doc: halopdf_cos::Document,
}

impl PageCheck {
    /// The pages with content that can't be read, in page order. What a page draws through forms,
    /// patterns, fonts and pictures is not looked into.
    pub fn run(&self) -> Vec<DamagedPage> {
        let pages = halopdf_model::pages(&self.doc);
        pages.iter().enumerate().filter_map(|(page, p)| damage(&self.doc, &p.dict).map(|damage| DamagedPage { page, damage })).collect()
    }
}

impl Document {
    /// A check of every page for content that can't be read, to run on another thread. `None` for
    /// a document that can't be edited, whose objects are not at hand.
    pub fn page_check(&self) -> Option<PageCheck> {
        self.editor.as_ref().map(|e| PageCheck { doc: e.cos.clone() })
    }
}

fn damage(doc: &halopdf_cos::Document, page: &Dict) -> Option<PageDamage> {
    let mut budget = DecodeBudget::page();
    let (mut data, mut lost) = (Vec::new(), false);
    // The streams listed are read one by one, which tells one that can't be from one left out.
    let listed = match held(doc, page.get(b"Contents")?) {
        Held::Nothing => return None,
        Held::Lost => return Some(PageDamage::Whole),
        Held::Object(o) => match &*o {
            Object::Array(pieces) => pieces.clone(),
            _ => vec![Object::clone(&o)],
        },
    };
    for piece in &listed {
        let stream = match held(doc, piece) {
            Held::Nothing => continue,
            Held::Lost => {
                lost = true;
                continue;
            }
            Held::Object(o) => o,
        };
        let Object::Stream(stream) = &*stream else {
            lost = true;
            continue;
        };
        let read = budget.decode_with_damage(doc, stream, usize::MAX);
        // More than is read of any page: too long to judge, which is no damage.
        if budget.exhausted() {
            return None;
        }
        match read {
            Ok((piece, damaged)) => {
                lost |= damaged;
                data.extend_from_slice(&piece);
                data.push(b'\n');
            }
            Err(_) => lost = true,
        }
    }
    let parsed = halopdf_content::parse(&data);
    match (lost, parsed.ops.is_empty()) {
        (true, true) => Some(PageDamage::Whole),
        (true, false) => Some(PageDamage::Partial),
        (false, _) => (parsed.skipped > 0).then_some(PageDamage::Partial),
    }
}

/// What a value names, through any references.
enum Held {
    /// Null, or an object the file says it doesn't have: it draws nothing, and nothing is missing.
    Nothing,
    /// An object that can't be read, or that the file doesn't account for.
    Lost,
    Object(std::sync::Arc<Object>),
}

fn held(doc: &halopdf_cos::Document, value: &Object) -> Held {
    let mut value = std::sync::Arc::new(value.clone());
    // A ring of references, or a chain no writer makes, names nothing that can be read.
    for _ in 0..32 {
        let Some(ObjRef { num, .. }) = Object::as_ref(&value) else {
            return if matches!(&*value, Object::Null) { Held::Nothing } else { Held::Object(value) };
        };
        match doc.try_get(num) {
            Err(_) => return Held::Lost,
            Ok(o) if matches!(&*o, Object::Null) => {
                // A number the file lists, as free or as an object that is null, is left out on
                // purpose. One it doesn't list went missing with a part of the file.
                return if doc.xref_entry(num).is_some() { Held::Nothing } else { Held::Lost };
            }
            Ok(o) => value = o,
        }
    }
    Held::Lost
}
