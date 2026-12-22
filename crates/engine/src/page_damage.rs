//! Pages whose content the file holds only in part, looked for so that the user hears of them: a
//! viewer draws what it can read of such a page, and nothing on it says that something is missing.
//! The same reading tells a save which pages it would lose ([`lost_pages`]).

use std::collections::HashMap;
use std::sync::Arc;

use halopdf_cos::{DecodeBudget, Dict, ObjRef, Object, SaveOptions, write_incremental};
use halopdf_organize::{Held, held};
use halopdf_render::{PageContents, content_weight};

use crate::{Document, EditError};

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

/// A place where pages are missing: the file has them, but their objects can't be read, so they are
/// not among the document's pages. A file written anew has nothing of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MissingPages {
    /// How many of the document's pages come before them: they are missing after page `after`, as
    /// a user counts, and before the first page for 0.
    pub after: usize,
    /// How many there are, when the file says.
    pub count: Option<usize>,
}

impl MissingPages {
    fn of(gap: &halopdf_organize::Gap) -> Self {
        Self { after: gap.after, count: gap.pages }
    }
}

/// Why a file wasn't written: it would be without pages that the document's file still holds, though
/// no one can read them. Unlike a page with damaged content, these can't be deleted to save the
/// rest, since they aren't shown. So the user is asked, and [`Session::accept_missing_pages`] says yes.
///
/// [`Session::accept_missing_pages`]: crate::Session::accept_missing_pages
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PagesMissing {
    /// The file they are missing from, when it is one of several to combine.
    pub source: Option<String>,
    /// Where they are missing, in page order.
    pub places: Vec<MissingPages>,
    /// An ordinary save over the original file keeps them. Otherwise every save now leaves them
    /// out, and only the file as it is on disk has them.
    pub ordinary_save_keeps: bool,
}

impl std::fmt::Display for PagesMissing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        const NAMED: usize = 5;
        if let Some(source) = &self.source {
            write!(f, "couldn't use {source}: ")?;
        }
        write!(f, "Some pages can't be read and aren't shown: ")?;
        for (i, place) in self.places.iter().take(NAMED).enumerate() {
            let before = if i == 0 { "" } else { ", " };
            let pages = match place.count {
                Some(1) => "1 page".to_string(),
                Some(n) => format!("{n} pages"),
                None => "pages".to_string(),
            };
            match place.after {
                0 => write!(f, "{before}{pages} before page 1")?,
                n => write!(f, "{before}{pages} after page {n}")?,
            }
        }
        if let Some(more @ 1..) = self.places.len().checked_sub(NAMED) {
            write!(f, " and in {more} more places")?;
        }
        write!(f, ". A newly written file would not have them.")?;
        if self.ordinary_save_keeps && self.source.is_none() {
            write!(f, " An ordinary save over the original file still works and keeps them.")?;
        }
        Ok(())
    }
}

/// Refuses to write a file that has every page of `doc` but the missing ones: `pages` (0-based;
/// `None` for all) are all there are. Taking some of the pages is no claim to have all.
pub(crate) fn check_whole(source: Option<&str>, doc: &halopdf_cos::Document, pages: Option<&[usize]>) -> Result<(), EditError> {
    let gaps = halopdf_organize::gaps(doc);
    let all = |pages: &[usize]| {
        let taken: std::collections::HashSet<usize> = pages.iter().copied().collect();
        halopdf_organize::page_count(doc).is_ok_and(|n| (0..n).all(|page| taken.contains(&page)))
    };
    if gaps.is_empty() || !pages.is_none_or(all) {
        return Ok(());
    }
    Err(missing(source, doc, &gaps))
}

/// The refusal to write `doc` without the pages of `gaps`.
pub(crate) fn missing(source: Option<&str>, doc: &halopdf_cos::Document, gaps: &[halopdf_organize::Gap]) -> EditError {
    EditError::MissingPages(PagesMissing {
        source: source.map(str::to_string),
        places: gaps.iter().map(MissingPages::of).collect(),
        ordinary_save_keeps: !rewritten_in_full(doc) && gaps.iter().all(|gap| !gap.left_out),
    })
}

/// Annotations of a page that can't be read, and so are neither shown nor listed. Whether they are
/// comments, links or form fields can't be told either.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LostAnnotations {
    /// The page, 0-based.
    pub page: usize,
    /// How many there are; `None` when the page's list of them can't be read.
    pub count: Option<usize>,
}

/// Everything a check finds ([`PageCheck::report`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DamageReport {
    /// Pages with content that can't be read ([`PageCheck::run`]).
    pub pages: Vec<DamagedPage>,
    /// Places where pages are missing, in page order.
    pub missing: Vec<MissingPages>,
    /// Pages with annotations that can't be read, in page order.
    pub annotations: Vec<LostAnnotations>,
}

impl DamageReport {
    pub fn is_empty(&self) -> bool {
        self.pages.is_empty() && self.missing.is_empty() && self.annotations.is_empty()
    }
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

    /// [`Self::run`], and what is missing from the document without a trace on any page.
    pub fn report(&self) -> DamageReport {
        let missing = halopdf_organize::gaps(&self.doc).iter().map(MissingPages::of).collect();
        DamageReport { pages: self.run(), missing, annotations: self.lost_annotations() }
    }

    /// Only an annotation that is there and can't be read counts: entries for ones that were
    /// deleted are common.
    fn lost_annotations(&self) -> Vec<LostAnnotations> {
        let reader = Reader::new(&self.doc);
        let pages = halopdf_model::pages(&self.doc);
        let lost = pages.iter().enumerate().filter_map(|(page, p)| {
            let Some(listed) = reader.readable(p.dict.get(b"Annots")?) else { return Some(LostAnnotations { page, count: None }) };
            let count = listed.as_array()?.iter().filter(|entry| reader.readable(entry).is_none()).count();
            (count > 0).then_some(LostAnnotations { page, count: Some(count) })
        });
        lost.collect()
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

fn holds_marks(doc: &halopdf_cos::Document) -> bool {
    !pages_left_out(doc).is_empty() || halopdf_organize::gaps(doc).iter().any(|gap| gap.left_out)
}

/// For a document just read from a file: one with marks is a copy of ours ([`working_file`]), and
/// marks don't go into a file of the user's. A save that appends to the copy would have them in the
/// part it was appended to, so every save of this document writes the file anew.
pub(crate) fn keep_marks_out(doc: &mut halopdf_cos::Document) {
    if holds_marks(doc) {
        doc.require_full_save();
    }
}

/// Takes the marks out of `doc`, a copy that is to be printed as it is.
pub(crate) fn remove_marks(doc: &mut halopdf_cos::Document) -> Result<(), EditError> {
    if !holds_marks(doc) {
        return Ok(());
    }
    let pages: Vec<usize> = pages_left_out(doc).iter().map(|lost| lost.page).collect();
    replaced(doc, &pages)?;
    Ok(halopdf_organize::drop_gaps(doc, |gap| gap.left_out)?)
}

/// `pages` of `doc` (0-based) have content of another page now, and nothing of their own is left out.
pub(crate) fn replaced(doc: &mut halopdf_cos::Document, pages: &[usize]) -> Result<(), EditError> {
    let marked = pages_left_out(doc).into_iter().filter(|lost| pages.contains(&lost.page));
    for lost in marked {
        doc.update_dict(lost.obj, |d| {
            d.remove(LEFT_OUT);
        })
        .map_err(|e| EditError::Write(e.to_string()))?;
    }
    Ok(())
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

/// The first of [`lost_pages`] that is one of `pages` (0-based; `None` for all).
pub(crate) fn lost_among(doc: &halopdf_cos::Document, pages: Option<&[usize]>) -> Option<LostPage> {
    lost_pages(doc).into_iter().find(|lost| pages.is_none_or(|p| p.contains(&lost.page)))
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
/// marked, and so is the place of a page that can't be read at all. The mark is all that later tells
/// such a page from an empty one, or that there was one, once the copy is opened in place of the
/// original. A mark never gets into a file of the user's: saves refuse marked pages, and take out
/// the marks for missing ones once the user has agreed to go without them.
pub(crate) fn working_file(doc: &halopdf_cos::Document, opts: &SaveOptions) -> Result<Vec<u8>, EditError> {
    let written = |doc: &halopdf_cos::Document| write_incremental(doc, opts).map_err(|e| EditError::Write(e.to_string()));
    if !rewritten_in_full(doc) {
        return written(doc);
    }
    let lost = lost_pages(doc);
    let missing = halopdf_organize::gaps(doc).iter().any(|gap| !gap.left_out);
    if lost.is_empty() && !missing {
        return written(doc);
    }
    let mut marked = doc.clone();
    for page in lost {
        marked.update_dict(page.obj, |d| d.set(LEFT_OUT.to_vec(), Object::Bool(true))).map_err(|e| EditError::Write(e.to_string()))?;
    }
    halopdf_organize::mark_gaps(&mut marked)?;
    written(&marked)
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
