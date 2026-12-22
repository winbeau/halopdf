//! Pages whose content the file holds only in part, looked for so that the user hears of them: a
//! viewer draws what it can read of such a page, and nothing on it says that something is missing.
//! The same reading tells a save which pages it would lose ([`lost_pages`]).

use std::collections::HashMap;
use std::sync::Arc;

use halopdf_cos::{CosError, DecodeBudget, Dict, ObjRef, Object, SaveOptions, write_incremental};
use halopdf_render::{PageContents, content_weight};

use crate::Document;

/// How much of a page's own content can't be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageDamage {
    /// A part of it: a content stream breaks off, is missing, holds what is no drawing
    /// instruction, or is one the page view doesn't read. The page may lack something, or show it
    /// wrongly.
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
    /// The same document as the page view reads it.
    view: PageContents,
}

impl PageCheck {
    /// The pages with content that can't be read, in page order, the pictures and forms they list
    /// included. What those draw with in turn, patterns and fonts are not looked into.
    pub fn run(&self) -> Vec<DamagedPage> {
        self.among(|_| true)
    }

    fn among(&self, wanted: impl Fn(usize) -> bool) -> Vec<DamagedPage> {
        let pages = halopdf_model::pages(&self.doc);
        let mut reader = Reader::new(&self.doc);
        // Page by page the two readings are compared, so both have to find the same pages.
        let view = Some(&self.view).filter(|view| view.pages() == pages.len());
        let wanted = pages.iter().enumerate().filter(|(page, _)| wanted(*page));
        let found = wanted.filter_map(|(page, p)| {
            let shown = || view.and_then(|view| view.weight(page));
            damage(&mut reader, &p.dict, shown).map(|damage| DamagedPage { page, damage })
        });
        found.collect()
    }
}

impl Document {
    /// A check of every page for content that can't be read, to run on another thread. `None` for
    /// a document that can't be edited, whose objects are not at hand.
    pub fn page_check(&self) -> Option<PageCheck> {
        self.editor.as_ref().map(|e| PageCheck { doc: e.cos.clone(), view: self.renderer.contents() })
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
/// Every page found here is one [`PageCheck::run`] tells of, since both go by [`Reader::contents`].
/// The other way round there are more: a stream that breaks off, that no filter here can decode, or
/// that only the page view can't read, is told of, but its bytes are copied as they are.
pub(crate) fn lost_pages(doc: &halopdf_cos::Document) -> Vec<LostPage> {
    let mut reader = Reader::new(doc);
    let pages = halopdf_model::pages(doc);
    pages.iter().enumerate().filter_map(|(page, p)| Some(LostPage { page, obj: p.obj, loss: reader.contents(&p.dict).lost? })).collect()
}

/// Of [`lost_pages`], those that the document's file lacks already. Quick: nothing is read but the
/// page tree.
pub(crate) fn pages_left_out(doc: &halopdf_cos::Document) -> Vec<LostPage> {
    let pages = halopdf_model::pages(doc);
    let marked = pages.iter().enumerate().filter(|(_, p)| left_out(&p.dict));
    marked.map(|(page, p)| LostPage { page, obj: p.obj, loss: Loss::LeftOut }).collect()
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

/// The damage of `page`. `shown` gives the [`content_weight`] the page view reads for it, if known.
fn damage(reader: &mut Reader, page: &Dict, shown: impl Fn() -> Option<usize>) -> Option<PageDamage> {
    let mut budget = DecodeBudget::page();
    let Contents { pieces, lost } = reader.contents(page);
    let doc = reader.doc;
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
        (false, _) if parsed.skipped > 0 => Some(PageDamage::Partial),
        (false, true) => None,
        // Read in full here, so a save keeps or even mends it, but does the page show it? Content
        // that only the page view finds doesn't count: it still reads what an update took out.
        (false, false) => match shown() {
            Some(0) => Some(PageDamage::Whole),
            Some(shown) if shown < content_weight(&data) => Some(PageDamage::Partial),
            _ => None,
        },
    }
}

/// What a page's `/Contents` comes to.
struct Contents {
    /// The objects at hand, in order: streams, unless the file is wrong.
    pieces: Vec<Arc<Object>>,
    /// Something it names, or something it draws with, can't be read, or this copy was written
    /// without it.
    lost: Option<Loss>,
}

/// Reads pages of a document for what can't be read. One for all pages: they share pictures.
struct Reader<'a> {
    doc: &'a halopdf_cos::Document,
    /// Pictures and forms that pages list, and whether each can be read.
    resources: HashMap<u32, bool>,
}

impl<'a> Reader<'a> {
    fn new(doc: &'a halopdf_cos::Document) -> Self {
        Self { doc, resources: HashMap::new() }
    }

    /// Reads `/Contents` of `page` down to the objects it names, without decoding them. The pieces
    /// of a list are read one by one, which tells one that can't be from one left out.
    fn contents(&mut self, page: &Dict) -> Contents {
        let mut found = Contents { pieces: Vec::new(), lost: left_out(page).then_some(Loss::LeftOut) };
        let mut take = |value: &Object| match held(self.doc, value) {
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
        // A page that draws nothing needs nothing to draw with.
        if found.lost.is_none() && !found.pieces.is_empty() && page.get(b"Resources").is_some_and(|r| !self.resources_read(r)) {
            found.lost = Some(Loss::Unreadable);
        }
        found
    }

    /// Whether what a page draws with can be read: its resources, the list of pictures and forms in
    /// them, and each of those. Without one, a part of the page goes missing, and on a scan all of
    /// it. Only an object that is there and can't be read counts. Unlike with `/Contents`, a name
    /// for an object the file doesn't have is common, and mostly one that no page uses.
    ///
    /// A font that can't be read doesn't count: the text stays, drawn with another font before a
    /// save as after it, and since most pages share their fonts, one would stop every save of the
    /// whole document.
    fn resources_read(&mut self, resources: &Object) -> bool {
        let Some(resources) = self.readable(resources) else { return false };
        let Some(pictures) = resources.as_dict().and_then(|r| r.get(b"XObject")) else { return true };
        let Some(pictures) = self.readable(pictures) else { return false };
        pictures.as_dict().is_none_or(|p| p.iter().all(|(_, picture)| self.can_read(picture)))
    }

    /// The object a value names; `None` when it can't be read.
    fn readable(&self, value: &Object) -> Option<Arc<Object>> {
        let mut value = Arc::new(value.clone());
        for _ in 0..32 {
            let Some(ObjRef { num, .. }) = Object::as_ref(&value) else { break };
            value = self.doc.try_get(num).ok()?;
        }
        Some(value)
    }

    fn can_read(&mut self, value: &Object) -> bool {
        let Some(ObjRef { num, .. }) = value.as_ref() else { return true };
        if let Some(known) = self.resources.get(&num) {
            return *known;
        }
        let read = self.readable(value).is_some();
        self.resources.insert(num, read);
        read
    }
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
