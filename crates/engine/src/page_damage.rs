//! Pages whose content the file holds only in part, looked for so that the user hears of them: a
//! viewer draws what it can read of such a page, and nothing on it says that something is missing.
//! The same reading tells a save which pages it would lose ([`lost_pages`]).

use std::sync::Arc;

use halopdf_cos::{CosError, DecodeBudget, Dict, ObjRef, Object, SaveOptions, write_incremental};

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
        self.among(|_| true)
    }

    fn among(&self, wanted: impl Fn(usize) -> bool) -> Vec<DamagedPage> {
        let pages = halopdf_model::pages(&self.doc);
        let wanted = pages.iter().enumerate().filter(|(page, _)| wanted(*page));
        wanted.filter_map(|(page, p)| damage(&self.doc, &p.dict).map(|damage| DamagedPage { page, damage })).collect()
    }
}

impl Document {
    /// A check of every page for content that can't be read, to run on another thread. `None` for
    /// a document that can't be edited, whose objects are not at hand.
    pub fn page_check(&self) -> Option<PageCheck> {
        self.editor.as_ref().map(|e| PageCheck { doc: e.cos.clone() })
    }

    /// The pages `settings` prints that have content which can't be read, each once, in page order:
    /// they print blank or lacking something, even one that the page view still draws. For the
    /// print dialog to say before the job goes out. A print is not refused for them, since it
    /// changes no file. None when only form fields print, and for a document that can't be edited,
    /// as in [`Self::page_check`].
    pub fn print_damage(&self, settings: &halopdf_print::Settings) -> Vec<DamagedPage> {
        if settings.content == halopdf_print::Content::FormFieldsOnly {
            return Vec::new();
        }
        let printed: std::collections::HashSet<usize> = settings.pages.iter().copied().collect();
        self.page_check().map(|check| check.among(|page| printed.contains(&page))).unwrap_or_default()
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
/// Every page found here is one [`PageCheck::run`] tells of, since both go by [`contents`]. The
/// other way round there are more: a stream that breaks off, or that no filter here can decode, is
/// told of, but its bytes are copied as they are, so a new file shows what the old one did.
pub(crate) fn lost_pages(doc: &halopdf_cos::Document) -> Vec<LostPage> {
    let pages = halopdf_organize::pages(doc).unwrap_or_default();
    let lost = pages.iter().enumerate().filter_map(|(page, p)| {
        let loss = doc.get_without_piece_info(p.obj).as_dict().and_then(|page| contents(doc, page).lost)?;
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
    let Contents { pieces, lost } = contents(doc, page);
    let (mut data, mut lost) = (Vec::new(), lost.is_some());
    for piece in &pieces {
        let Object::Stream(stream) = &**piece else {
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

/// What a page's `/Contents` comes to.
struct Contents {
    /// The objects at hand, in order: streams, unless the file is wrong.
    pieces: Vec<Arc<Object>>,
    /// Something it names can't be read, or this copy was written without it.
    lost: Option<Loss>,
}

/// Reads `/Contents` of `page` down to the objects it names, without decoding them. The pieces of a
/// list are read one by one, which tells one that can't be from one left out.
fn contents(doc: &halopdf_cos::Document, page: &Dict) -> Contents {
    let mut found = Contents { pieces: Vec::new(), lost: left_out(page).then_some(Loss::LeftOut) };
    let mut take = |value: &Object| match held(doc, value) {
        Held::Nothing => None,
        Held::Lost => {
            found.lost.get_or_insert(Loss::Unreadable);
            None
        }
        Held::Object(o) => Some(o),
    };
    found.pieces = match page.get(b"Contents").and_then(&mut take) {
        None => Vec::new(),
        Some(o) => match &*o {
            Object::Array(pieces) => pieces.iter().filter_map(take).collect(),
            _ => vec![o],
        },
    };
    found
}

/// What a value names, through any references.
enum Held {
    /// Null, or an object the file says it doesn't have: it draws nothing, and nothing is missing.
    Nothing,
    /// An object that can't be read, or that the file doesn't account for.
    Lost,
    Object(Arc<Object>),
}

fn held(doc: &halopdf_cos::Document, value: &Object) -> Held {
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
