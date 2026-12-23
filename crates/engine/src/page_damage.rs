//! Pages whose content the file holds only in part, looked for so that the user hears of them: a
//! viewer draws what it can read of such a page, and nothing on it says that something is missing.
//! The same reading tells a save which pages it would lose ([`lost_pages`]).

use std::borrow::Cow;
use std::sync::Arc;

use halopdf_cos::{DecodeBudget, Dict, ObjRef, Object, SaveOptions, write_incremental};
use halopdf_organize::{Held, held};
use halopdf_render::{PageContents, content_weight};

use crate::unread_parts::{self, PartKind, Survey, UnreadPart};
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

/// Something of a document that a file written anew would be without, since it can't be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unread {
    /// Whole pages.
    Pages(MissingPages),
    /// Something that pages or their comments draw with.
    Part(UnreadPart),
    /// Comments, links or form fields.
    Annotations(LostAnnotations),
}

impl From<MissingPages> for Unread {
    fn from(pages: MissingPages) -> Self {
        Self::Pages(pages)
    }
}

impl PartialEq<Unread> for MissingPages {
    fn eq(&self, other: &Unread) -> bool {
        matches!(other, Unread::Pages(pages) if pages == self)
    }
}

/// Why a file wasn't written: it would be without pages, pictures or comments that the document's
/// file still holds, though no one can read them. Unlike a page whose own content is damaged,
/// deleting something doesn't let the rest be saved: missing pages aren't shown, and pages share
/// their pictures. So the user is asked, and [`Session::accept_missing_pages`] says yes.
///
/// [`Session::accept_missing_pages`]: crate::Session::accept_missing_pages
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PagesMissing {
    /// The file they are missing from, when it is one of several to combine.
    pub source: Option<String>,
    /// What is missing and where: pages in page order, then what other pages lack.
    pub places: Vec<Unread>,
    /// An ordinary save over the original file keeps them. Otherwise every save now leaves them
    /// out, and only the file as it is on disk has them.
    pub ordinary_save_keeps: bool,
}

impl std::fmt::Display for PagesMissing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(source) = &self.source {
            write!(f, "couldn't use {source}: ")?;
        }
        let places = self.places.iter().filter_map(|place| if let Unread::Pages(pages) = place { Some(pages) } else { None });
        let places: Vec<String> = places.map(place_named).collect();
        let others: Vec<(String, &[usize])> = self.places.iter().filter_map(part_named).collect();
        if !places.is_empty() {
            write!(f, "Some pages can't be read and aren't shown: {}. ", listed(&places, "in ", " more places"))?;
        }
        match others.as_slice() {
            [] => {}
            // Everything is on one page.
            [(_, [page]), rest @ ..] if places.is_empty() && rest.iter().all(|(_, pages)| pages == &[*page]) => {
                write!(f, "Page {} has content that can't be read. ", page + 1)?;
                if self.source.is_some() {
                    return write!(f, "Leave that page out.");
                }
                let names: Vec<String> = others.iter().map(|(name, _)| name.clone()).collect();
                write!(f, "Not shown: {}. ", listed(&names, "", " more"))?;
            }
            _ => {
                let named = others.iter().map(|(name, pages)| {
                    let numbers: Vec<String> = pages.iter().map(|page| (page + 1).to_string()).collect();
                    format!("{name} on {} {}", if numbers.len() == 1 { "page" } else { "pages" }, listed(&numbers, "", " more"))
                });
                write!(f, "Some content can't be read and isn't shown: {}. ", listed(&named.collect::<Vec<_>>(), "", " more"))?;
            }
        }
        let them = if places.is_empty() && others.len() < 2 { "it" } else { "them" };
        write!(f, "A newly written file would not have {them}.")?;
        if self.ordinary_save_keeps && self.source.is_none() {
            write!(f, " An ordinary save over the original file still works and keeps {them}.")?;
        }
        Ok(())
    }
}

/// The first five of `items`, and how many more there are.
fn listed(items: &[String], before: &str, after: &str) -> String {
    const NAMED: usize = 5;
    let named = items.get(..NAMED).unwrap_or(items).join(", ");
    match items.len().saturating_sub(NAMED) {
        0 => named,
        more => format!("{named} and {before}{more}{after}"),
    }
}

fn place_named(place: &MissingPages) -> String {
    let pages = match place.count {
        Some(1) => "1 page".to_string(),
        Some(n) => format!("{n} pages"),
        None => "pages".to_string(),
    };
    match place.after {
        0 => format!("{pages} before page 1"),
        n => format!("{pages} after page {n}"),
    }
}

/// What `place` is, when it is not whole pages, and the pages it is missing from.
fn part_named(place: &Unread) -> Option<(String, &[usize])> {
    match place {
        Unread::Pages(_) => None,
        Unread::Part(part) => {
            let name = match part.kind {
                PartKind::Picture => "a picture",
                PartKind::Mask => "a transparency mask",
                PartKind::Fill => "a pattern or gradient",
                PartKind::Appearance => "the look of a comment or form field",
                PartKind::Resources => "a list of pictures and fonts",
            };
            Some((name.to_string(), &part.pages))
        }
        Unread::Annotations(lost) => {
            let name = match lost.count {
                Some(1) => "a comment, link or form field".to_string(),
                Some(n) => format!("{n} comments, links or form fields"),
                None => "comments, links or form fields".to_string(),
            };
            Some((name, std::slice::from_ref(&lost.page)))
        }
    }
}

/// What a file with `pages` of `doc` (0-based; `None` for all) would be without. Missing pages
/// count only when `pages` are all there are: taking some of the pages is no claim to have all.
fn unread_among(doc: &halopdf_cos::Document, pages: Option<&[usize]>) -> (Vec<Unread>, bool) {
    let wanted = pages.map(|pages| pages.iter().copied().collect::<std::collections::HashSet<usize>>());
    let mut gaps = halopdf_organize::gaps(doc);
    if !gaps.is_empty()
        && let Some(taken) = &wanted
        && !halopdf_organize::page_count(doc).is_ok_and(|n| (0..n).all(|page| taken.contains(&page)))
    {
        gaps.clear();
    }
    let survey = Survey::of(doc);
    let left_out = survey.any_left_out() || gaps.iter().any(|gap| gap.left_out);
    let on = |page: &usize| wanted.as_ref().is_none_or(|wanted| wanted.contains(page));
    let mut found: Vec<Unread> = gaps.iter().map(|gap| Unread::Pages(MissingPages::of(gap))).collect();
    found.extend(unread_on(&survey, on));
    (found, left_out)
}

/// What `survey` found on the pages that `on` picks, other pages not named.
fn unread_on(survey: &Survey<'_>, on: impl Fn(&usize) -> bool) -> Vec<Unread> {
    let parts = survey.parts().into_iter().filter_map(|mut part| {
        part.pages.retain(&on);
        (!part.pages.is_empty()).then_some(Unread::Part(part))
    });
    let annotations = survey.annotations.iter().filter(|lost| on(&lost.page)).map(|lost| Unread::Annotations(*lost));
    parts.chain(annotations).collect()
}

/// Refuses to write a file with `pages` of `doc` (0-based; `None` for all) that would be without
/// something on them, or without pages it claims to have.
pub(crate) fn check_whole(source: Option<&str>, doc: &halopdf_cos::Document, pages: Option<&[usize]>) -> Result<(), EditError> {
    let (places, left_out) = unread_among(doc, pages);
    if places.is_empty() {
        return Ok(());
    }
    let ordinary_save_keeps = !rewritten_in_full(doc) && !left_out;
    Err(EditError::MissingPages(PagesMissing { source: source.map(str::to_string), places, ordinary_save_keeps }))
}

/// `doc` as it goes into a file of the user's, the losses told and agreed to: without the marks of
/// a copy of ours that say what it lacks.
pub(crate) fn without_part_marks(doc: &halopdf_cos::Document) -> Result<Cow<'_, halopdf_cos::Document>, EditError> {
    if !unread_parts::marked(doc) {
        return Ok(Cow::Borrowed(doc));
    }
    let mut clean = doc.clone();
    unread_parts::unmark(&mut clean).map_err(|e| EditError::Write(e.to_string()))?;
    Ok(Cow::Owned(clean))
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
    /// Pages whose own content can't be read in full, in page order.
    pub pages: Vec<DamagedPage>,
    /// Places where pages are missing, in page order.
    pub missing: Vec<MissingPages>,
    /// Pages with annotations that can't be read, in page order.
    pub annotations: Vec<LostAnnotations>,
    /// Pictures and other parts of pages and annotations that can't be read, each once however many
    /// pages share it.
    pub parts: Vec<UnreadPart>,
    /// An update of the file, which may have deleted or replaced something, can't be read: its end is
    /// missing, or the index of the file's objects was rebuilt without it. That may show again.
    pub deleted_may_show: bool,
    /// Form fields whose value a script of the document works out ([`halopdf_forms::uncalculated_fields`]):
    /// no script is run, so they keep the value they have.
    pub uncalculated: usize,
}

impl DamageReport {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Every page that is shown without something, in page order: [`Self::pages`], and those a part
    /// is missing from.
    pub fn incomplete(&self) -> Vec<DamagedPage> {
        with_parts(self.pages.clone(), &self.parts)
    }
}

/// `pages` and the ones that `parts` are missing from, in page order.
fn with_parts(mut pages: Vec<DamagedPage>, parts: &[UnreadPart]) -> Vec<DamagedPage> {
    let known: std::collections::HashSet<usize> = pages.iter().map(|found| found.page).collect();
    let more: std::collections::BTreeSet<usize> = parts.iter().flat_map(|part| part.pages.iter().copied()).filter(|p| !known.contains(p)).collect();
    pages.extend(more.into_iter().map(|page| DamagedPage { page, damage: PageDamage::Partial }));
    pages.sort_by_key(|found| found.page);
    pages
}

/// The pages of a document as they were when [`Document::page_check`] was called, to be looked
/// through away from the interface's thread: every page's content is decoded.
pub struct PageCheck {
    doc: halopdf_cos::Document,
    /// The same document as the page view reads it.
    view: PageContents,
    deleted_may_show: bool,
}

impl PageCheck {
    /// The pages with content that can't be read, in page order, the pictures, masks, patterns and
    /// gradients they draw with included, however deep in one another. Fonts are not looked into.
    pub fn run(&self) -> Vec<DamagedPage> {
        self.report().incomplete()
    }

    /// What can't be read, told apart by what it is, and what is missing from the document without
    /// a trace on any page.
    pub fn report(&self) -> DamageReport {
        let missing = halopdf_organize::gaps(&self.doc).iter().map(MissingPages::of).collect();
        let survey = Survey::of(&self.doc);
        let parts = survey.parts();
        let lacking: std::collections::HashSet<usize> = parts.iter().flat_map(|part| part.pages.iter().copied()).collect();
        DamageReport {
            pages: self.among(|_| true, &lacking),
            missing,
            annotations: survey.annotations,
            parts,
            deleted_may_show: self.deleted_may_show,
            uncalculated: halopdf_forms::uncalculated_fields(&self.doc),
        }
    }

    /// The pages `wanted` picks whose own content can't be read in full. Those `lacking` something
    /// they draw with are known to be shown without it, whatever the page view reads of them.
    fn among(&self, wanted: impl Fn(usize) -> bool, lacking: &std::collections::HashSet<usize>) -> Vec<DamagedPage> {
        let pages = halopdf_model::pages(&self.doc);
        // Page by page the two readings are compared, so both have to find the same pages.
        let view = Some(&self.view).filter(|view| view.pages() == pages.len());
        let wanted = pages.iter().enumerate().filter(|(page, _)| wanted(*page));
        let found = wanted.filter_map(|(page, p)| {
            let shown = || view.filter(|_| !lacking.contains(&page)).and_then(|view| view.weight(page));
            damage(&self.doc, &p.dict, shown).map(|damage| DamagedPage { page, damage })
        });
        found.collect()
    }
}

impl Document {
    /// A check of every page for content that can't be read, to run on another thread. `None` for
    /// a document that can't be edited, whose objects are not at hand.
    pub fn page_check(&self) -> Option<PageCheck> {
        self.editor.as_ref().map(|e| PageCheck { doc: e.cos.clone(), view: self.renderer.contents(), deleted_may_show: self.deleted_may_show })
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
        let Some(check) = self.page_check() else { return Vec::new() };
        let mut parts = Survey::of(&check.doc).parts();
        parts.iter_mut().for_each(|part| part.pages.retain(|page| printed.contains(page)));
        let lacking = parts.iter().flat_map(|part| part.pages.iter().copied()).collect();
        with_parts(check.among(|page| printed.contains(&page), &lacking), &parts)
    }
}

/// Set to true in a page's dictionary by [`working_file`]: the page had content that could not be
/// read, and this copy of the document was written without it.
const LEFT_OUT: &[u8] = b"HaloPDFContentLeftOut";

fn left_out(page: &Dict) -> bool {
    page.get(LEFT_OUT) == Some(&Object::Bool(true))
}

fn holds_marks(doc: &halopdf_cos::Document) -> bool {
    !pages_left_out(doc).is_empty() || unread_parts::marked(doc) || halopdf_organize::gaps(doc).iter().any(|gap| gap.left_out)
}

/// For a document just read from a file: one with marks is a copy of ours ([`working_file`]), and
/// marks don't go into a file of the user's. A save that appends to the copy would have them in the
/// part it was appended to, so every save of this document writes the file anew.
pub(crate) fn keep_marks_out(doc: &mut halopdf_cos::Document) {
    if holds_marks(doc) {
        doc.require_full_save();
    }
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

/// The pages of `doc` whose own content a file written anew would lack, in page order. None without a
/// page tree: there is no page to lose then. What they draw with is [`Survey`]'s to find.
///
/// Every page found here is one [`PageCheck::run`] tells of, since both go by [`contents`].
/// The other way round there are more: a stream that breaks off, that no filter here can decode, or
/// that only the page view can't read, is told of, but its bytes are copied as they are.
pub(crate) fn lost_pages(doc: &halopdf_cos::Document) -> Vec<LostPage> {
    let pages = halopdf_model::pages(doc);
    pages.iter().enumerate().filter_map(|(page, p)| Some(LostPage { page, obj: p.obj, loss: contents(doc, &p.dict).lost? })).collect()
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
/// marked, and so is the place of a page that can't be read at all, and of a picture or comment. The
/// mark is all that later tells such a page from an empty one, or that there was one, once the copy
/// is opened in place of the original. A mark never gets into a file of the user's: saves refuse
/// marked pages, and take out the other marks once the user has agreed to go without what they
/// stand for.
pub(crate) fn working_file(doc: &halopdf_cos::Document, opts: &SaveOptions) -> Result<Vec<u8>, EditError> {
    let written = |doc: &halopdf_cos::Document| write_incremental(doc, opts).map_err(|e| EditError::Write(e.to_string()));
    if !rewritten_in_full(doc) {
        return written(doc);
    }
    let lost = lost_pages(doc);
    let missing = halopdf_organize::gaps(doc).iter().any(|gap| !gap.left_out);
    let mut parts = Survey::of(doc).lost();
    parts.retain(|part| !part.left_out);
    if lost.is_empty() && !missing && parts.is_empty() {
        return written(doc);
    }
    let mut marked = doc.clone();
    unread_parts::mark(&mut marked, &parts).map_err(|e| EditError::Write(e.to_string()))?;
    for page in lost {
        marked.update_dict(page.obj, |d| d.set(LEFT_OUT.to_vec(), Object::Bool(true))).map_err(|e| EditError::Write(e.to_string()))?;
    }
    halopdf_organize::mark_gaps(&mut marked)?;
    written(&marked)
}

/// The damage of the content of `page`. `shown` gives the [`content_weight`] the page view reads for it, if known.
fn damage(doc: &halopdf_cos::Document, page: &Dict, shown: impl Fn() -> Option<usize>) -> Option<PageDamage> {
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
        (false, _) if parsed.skipped > 0 => Some(PageDamage::Partial),
        (false, true) => None,
        // Read in full here, so a save keeps or even mends it, but does the page show it? More on the
        // page than here doesn't count: after rebuilding a broken table, the view also finds what
        // an update had taken out.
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
