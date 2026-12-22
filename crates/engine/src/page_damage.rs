//! Pages whose content the file holds only in part, looked for so that the user hears of them: a
//! viewer draws what it can read of such a page, and nothing on it says that something is missing.
//! The same reading tells a save which pages it would lose ([`lost_pages`]).

use halopdf_cos::{CosError, DecodeBudget, Dict, ObjRef, Object, SaveOptions, XrefEntry, write_incremental};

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

/// Set to true in a page's dictionary by [`working_file`]: the page had content that could not be
/// read, and this copy of the document was written without it.
const LEFT_OUT: &[u8] = b"HaloPDFContentLeftOut";

fn left_out(page: &Dict) -> bool {
    page.get(LEFT_OUT) == Some(&Object::Bool(true))
}

/// Why a file written from a document would lack content of a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Loss {
    /// The document's file holds it, but it can't be read, so there is nothing to write for it.
    Unreadable,
    /// It is missing from the document's file already, a copy that was written without it.
    LeftOut,
}

/// A page whose content would be missing from a file written from the document.
pub(crate) struct LostPage {
    /// The page, 0-based.
    pub(crate) page: usize,
    pub(crate) obj: ObjRef,
    pub(crate) loss: Loss,
}

/// The pages of `doc` whose content a file written anew would lack, in page order. None without a
/// page tree: there is no page to lose then.
///
/// So far this looks for content kept in an object stream: a `/Contents`, or a piece of it, that is
/// a member which can't be read. The page view may still draw such a page, because it reads on into
/// the next member.
pub(crate) fn lost_pages(doc: &halopdf_cos::Document) -> Vec<LostPage> {
    let unreadable = |o: &Object| {
        let mut next = o.as_ref();
        for _ in 0..32 {
            let Some(r) = next else { return false };
            match doc.try_get(r.num) {
                Ok(held) => next = Object::as_ref(&held),
                // Members have generation 0: any other reference names no object at all.
                Err(_) => return r.generation == 0 && matches!(doc.xref_entry(r.num), Some(XrefEntry::InStream { .. })),
            }
        }
        false
    };
    let loss = |page: &Dict| {
        if left_out(page) {
            return Some(Loss::LeftOut);
        }
        let contents = page.get(b"Contents")?;
        let lost = unreadable(contents) || doc.resolve(contents).as_array().is_some_and(|pieces| pieces.iter().any(unreadable));
        lost.then_some(Loss::Unreadable)
    };
    let pages = halopdf_organize::pages(doc).unwrap_or_default();
    let lost = pages.iter().enumerate().filter_map(|(page, p)| {
        let loss = doc.get_without_piece_info(p.obj).as_dict().and_then(loss)?;
        Some(LostPage { page, obj: p.obj, loss })
    });
    lost.collect()
}

/// Whether [`write_incremental`] would write `doc` out in full: it has no cross-reference chain to
/// append to, or its old bytes may not stay in the file.
pub(crate) fn rewritten_in_full(doc: &halopdf_cos::Document) -> bool {
    doc.reconstructed() || doc.encryption_changed() || doc.full_save_required()
}

/// `doc` with its edits as a file for the application's own use: what the views read, what a crash
/// is recovered from, and what copying and combining pages of an open document start from. Unlike a
/// save it is never refused, so where writing it leaves out content that can't be read, the page is
/// marked. The mark is all that later tells such a page from an empty one, once the copy is opened
/// in place of the original. It never gets into a file of the user's: saves refuse marked pages.
pub(crate) fn working_file(doc: &halopdf_cos::Document, opts: &SaveOptions) -> Result<Vec<u8>, CosError> {
    let lost = if rewritten_in_full(doc) { lost_pages(doc) } else { Vec::new() };
    if lost.is_empty() {
        return write_incremental(doc, opts);
    }
    let mut marked = doc.clone();
    for page in lost {
        marked.update_dict(page.obj, |d| d.set(LEFT_OUT.to_vec(), Object::Bool(true)))?;
    }
    write_incremental(&marked, opts)
}

fn damage(doc: &halopdf_cos::Document, page: &Dict) -> Option<PageDamage> {
    let mut budget = DecodeBudget::page();
    let (mut data, mut lost) = (Vec::new(), left_out(page));
    let missing = lost.then_some(PageDamage::Whole);
    let Some(contents) = page.get(b"Contents") else { return missing };
    // The streams listed are read one by one, which tells one that can't be from one left out.
    let listed = match held(doc, contents) {
        Held::Nothing => return missing,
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
            return lost.then_some(PageDamage::Partial);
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
