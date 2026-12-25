//! Pages whose content the file holds only in part, looked for so that the user hears of them: a
//! viewer draws what it can read of such a page, and nothing on it says that something is missing.
//! The same reading tells a save which pages it would lose ([`lost_pages`]).

use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::Arc;

use halopdf_cos::{DecodeBudget, Dict, ObjRef, Object, SaveOptions, write_full, write_full_looking, write_own_copy};
use halopdf_organize::{Held, held};
use halopdf_render::{PageContents, content_weight};

use crate::unread_parts::{self, Findings, Lost, PartKind, Survey, UnreadPart};
use crate::unread_rest::{self, UnreadRest};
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

/// Why a file wasn't written: it would be without something that the document's file still holds,
/// though no one can read it: pages, pictures, comments, bookmarks. Unlike a page whose own content is damaged,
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
    /// What else is missing, which no page shows as missing, in the order of [`crate::RestKind`].
    pub rest: Vec<UnreadRest>,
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
        let rest: Vec<(String, &[usize])> = self.rest.iter().map(|rest| (rest.named().to_string(), rest.pages.as_slice())).collect();
        if !places.is_empty() {
            write!(f, "Some pages can't be read and aren't shown: {}. ", listed(&places, "in ", " more places"))?;
        }
        if let Some(page) = self.only_page() {
            write!(f, "Page {} has content that can't be read. ", page + 1)?;
            if self.source.is_some() {
                return write!(f, "Leave that page out.");
            }
            let names = |found: &[(String, &[usize])]| listed(&found.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>(), "", " more");
            if !others.is_empty() {
                write!(f, "Not shown: {}. ", names(&others))?;
            }
            if !rest.is_empty() {
                write!(f, "Not read in full: {}. ", names(&rest))?;
            }
        } else {
            let named = |(name, pages): &(String, &[usize])| {
                let numbers: Vec<String> = pages.iter().map(|page| (page + 1).to_string()).collect();
                match numbers.len() {
                    0 => name.clone(),
                    n => format!("{name} on {} {}", if n == 1 { "page" } else { "pages" }, listed(&numbers, "", " more")),
                }
            };
            let names = |found: &[(String, &[usize])]| listed(&found.iter().map(named).collect::<Vec<_>>(), "", " more");
            if !others.is_empty() {
                write!(f, "Some content can't be read and isn't shown: {}. ", names(&others))?;
            }
            if !rest.is_empty() {
                write!(f, "These can't be read in full: {}. ", names(&rest))?;
            }
        }
        let them = if places.is_empty() && rest.is_empty() && others.len() < 2 { "it" } else { "them" };
        write!(f, "A newly written file would not have {them}.")?;
        if self.ordinary_save_keeps && self.source.is_none() {
            write!(f, " An ordinary save over the original file still works and keeps {them}.")?;
        }
        Ok(())
    }
}

impl PagesMissing {
    /// The page that everything is missing from, when it is one.
    fn only_page(&self) -> Option<usize> {
        let places = self.places.iter().map(|place| part_named(place).map(|(_, pages)| pages));
        let mut on = places.chain(self.rest.iter().map(|rest| Some(rest.pages.as_slice())));
        let Some([page]) = on.next()? else { return None };
        on.all(|pages| pages == Some(std::slice::from_ref(page))).then_some(*page)
    }

    /// Whether this can be about the PDF `bytes`: it lacks all that is told here. For telling several files of one
    /// name apart. `None` when it can't be opened to see.
    pub fn is_of(&self, bytes: &Arc<Vec<u8>>) -> Option<bool> {
        let doc = crate::guard(|| crate::open_source("", bytes)).ok()?.ok()?;
        let Some(lacks) = unread_among(&doc, Taken::Pages(None)) else { return Some(false) };
        // Of a choice of its pages less is told than of all.
        let within = |some: &[usize], all: &[usize]| some.iter().all(|page| all.contains(page));
        let place = |told: &Unread| {
            lacks.places.iter().any(|place| match (told, place) {
                (Unread::Part(told), Unread::Part(part)) => told.kind == part.kind && within(&told.pages, &part.pages),
                _ => told == place,
            })
        };
        let rest = |told: &UnreadRest| lacks.rest.iter().any(|rest| told.kind == rest.kind && within(&told.pages, &rest.pages));
        Some(self.places.iter().all(place) && self.rest.iter().all(rest))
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

/// What of a document goes into a file written from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Taken<'a> {
    /// The document itself.
    Everything,
    /// Copies of these pages, 0-based; `None` for all of them.
    Pages(Option<&'a [usize]>),
}

/// What a file with `taken` of `doc` would be without; `None` when that is nothing. Missing pages, and what belongs to the
/// whole document, count only when all its pages are taken: taking some of them is no claim to have all.
fn unread_among(doc: &halopdf_cos::Document, taken: Taken<'_>) -> Option<PagesMissing> {
    let wanted = match taken {
        Taken::Pages(Some(pages)) => Some(pages.iter().copied().collect::<HashSet<usize>>()),
        Taken::Pages(None) | Taken::Everything => None,
    };
    let whole = wanted.as_ref().is_none_or(|taken| halopdf_organize::page_count(doc).is_ok_and(|n| (0..n).all(|page| taken.contains(&page))));
    let gaps = if whole { halopdf_organize::gaps(doc) } else { Vec::new() };
    let mut places: Vec<Unread> = gaps.iter().map(|gap| Unread::Pages(MissingPages::of(gap))).collect();
    // What a copy of ours says it lacks already.
    let mut rest = unread_rest::noted(doc);
    let noted = !rest.is_empty();
    let on = |page: &usize| wanted.as_ref().is_none_or(|wanted| wanted.contains(page));
    // Pages taken one by one, each into a file of its own, must not cost a look through the whole document each.
    let lost = if whole || unread_rest::any_lost_on(doc, on) { unread_parts::lost(doc) } else { Vec::new() };
    // Of a sound document nothing more is looked at.
    if !lost.is_empty() {
        let survey = Survey::of(doc);
        let found = survey.findings();
        places.extend(unread_on(found.parts, &survey.annotations, on));
        rest.extend(rest_of(doc, &survey, found.rest, &lost));
    }
    rest = unread_rest::joined(rest.into_iter());
    if taken != Taken::Everything {
        rest = rest.into_iter().filter_map(|rest| rest.copied(on, whole)).collect();
    }
    if places.is_empty() && rest.is_empty() {
        return None;
    }
    let left_out = noted || gaps.iter().any(|gap| gap.left_out) || lost.iter().any(|lost| lost.left_out);
    Some(PagesMissing { source: None, places, rest, ordinary_save_keeps: !rewritten_in_full(doc) && !left_out })
}

/// What can't be read of `doc` and no page shows as missing: what `survey` has `found` of it on its way through the pages, and
/// the `lost` objects that it didn't come by.
fn rest_of(doc: &halopdf_cos::Document, survey: &Survey<'_>, mut found: Vec<UnreadRest>, lost: &[Lost]) -> Vec<UnreadRest> {
    let mut left: HashSet<u32> = lost.iter().map(|lost| lost.obj.num).collect();
    survey.objects().for_each(|num| {
        left.remove(&num);
    });
    if !left.is_empty() {
        found.extend(unread_rest::told(doc, left));
    }
    found
}

/// What was found on the pages that `on` picks, other pages not named.
fn unread_on(parts: Vec<UnreadPart>, annotations: &[LostAnnotations], on: impl Fn(&usize) -> bool) -> Vec<Unread> {
    let parts = parts.into_iter().filter_map(|mut part| {
        part.pages.retain(&on);
        (!part.pages.is_empty()).then_some(Unread::Part(part))
    });
    let annotations = annotations.iter().filter(|lost| on(&lost.page)).map(|lost| Unread::Annotations(*lost));
    parts.chain(annotations).collect()
}

/// Refuses to write a file with `taken` of `doc` that would be without something of it. `source` is the name of `doc` when it
/// is one of several files to take from.
pub(crate) fn check_whole(source: Option<&str>, doc: &halopdf_cos::Document, taken: Taken<'_>) -> Result<(), EditError> {
    match unread_among(doc, taken) {
        None => Ok(()),
        Some(missing) => Err(EditError::MissingPages(PagesMissing { source: source.map(str::to_string), ..missing })),
    }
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
    /// Pages whose own content, or that of a drawing on them, can't be read in full, in page order.
    pub pages: Vec<DamagedPage>,
    /// Places where pages are missing, in page order.
    pub missing: Vec<MissingPages>,
    /// Pages with annotations that can't be read, in page order.
    pub annotations: Vec<LostAnnotations>,
    /// Pictures and other parts of pages and annotations that can't be read, each once however many
    /// pages share it.
    pub parts: Vec<UnreadPart>,
    /// What else can't be read, which no page shows as missing: bookmarks, attached files and the like, in the order of
    /// [`crate::RestKind`].
    pub rest: Vec<UnreadRest>,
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
        with_partial(self.pages.clone(), self.parts.iter().flat_map(|part| part.pages.iter().copied()))
    }
}

/// `pages` and those of `more` that aren't among them, in page order.
fn with_partial(mut pages: Vec<DamagedPage>, more: impl IntoIterator<Item = usize>) -> Vec<DamagedPage> {
    let known: HashSet<usize> = pages.iter().map(|found| found.page).collect();
    let more: std::collections::BTreeSet<usize> = more.into_iter().filter(|page| !known.contains(page)).collect();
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
    /// gradients they draw with included, however deep in one another. Not those with a font or colours that
    /// can't be read: everything on them is shown.
    pub fn run(&self) -> Vec<DamagedPage> {
        self.report().incomplete()
    }

    /// What can't be read, told apart by what it is, and what is missing from the document without
    /// a trace on any page.
    pub fn report(&self) -> DamageReport {
        let missing = halopdf_organize::gaps(&self.doc).iter().map(MissingPages::of).collect();
        let survey = Survey::with_broken(&self.doc);
        let Findings { parts, broken, rest } = survey.findings();
        let rest = rest_of(&self.doc, &survey, rest, &unread_parts::lost(&self.doc));
        let lacking: HashSet<usize> = parts.iter().flat_map(|part| part.pages.iter().copied()).collect();
        DamageReport {
            pages: with_partial(self.among(|_| true, &lacking), broken),
            missing,
            annotations: survey.annotations,
            parts,
            rest: unread_rest::joined(unread_rest::noted(&self.doc).into_iter().chain(rest)),
            deleted_may_show: self.deleted_may_show,
            uncalculated: halopdf_forms::uncalculated_fields(&self.doc),
        }
    }

    /// The pages `wanted` picks whose own content can't be read in full. Those `lacking` something
    /// they draw with are known to be shown without it, whatever the page view reads of them.
    fn among(&self, wanted: impl Fn(usize) -> bool, lacking: &HashSet<usize>) -> Vec<DamagedPage> {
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
        let printed: HashSet<usize> = settings.pages.iter().copied().collect();
        let Some(check) = self.page_check() else { return Vec::new() };
        let Findings { parts, broken, .. } = Survey::with_broken(&check.doc).findings();
        let lacking: HashSet<usize> = parts.into_iter().flat_map(|part| part.pages).filter(|page| printed.contains(page)).collect();
        let found = check.among(|page| printed.contains(&page), &lacking);
        with_partial(found, broken.into_iter().filter(|page| printed.contains(page)).chain(lacking.iter().copied()))
    }
}

/// Set to true in a page's dictionary by [`working_file`]: the page had content that could not be
/// read, and this copy of the document was written without it.
const LEFT_OUT: &[u8] = b"HaloPDFContentLeftOut";

fn left_out(page: &Dict) -> bool {
    page.get(LEFT_OUT) == Some(&Object::Bool(true))
}

/// Set to true in the trailer of a [`working_file`] that has something in its earlier part which the user has deleted: no
/// file of the user's may be appended to that.
const REWRITE: &[u8] = b"HaloPDFRewrite";

fn holds_marks(doc: &halopdf_cos::Document) -> bool {
    !pages_left_out(doc).is_empty() || unread_parts::marked(doc) || halopdf_organize::gaps(doc).iter().any(|gap| gap.left_out)
}

/// For a document just read from a file: one with marks is a copy of ours ([`working_file`]), and
/// marks don't go into a file of the user's. A save that appends to the copy would have them in the
/// part it was appended to, so every save of this document writes the file anew.
pub(crate) fn keep_marks_out(doc: &mut halopdf_cos::Document) {
    if doc.trailer().contains(REWRITE) {
        doc.trailer_mut().remove(REWRITE);
        doc.require_full_save_of_files();
    }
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

/// Whether a save writes `doc` out in full ([`halopdf_cos::write_incremental`]): it has no cross-reference chain to
/// append to, or its old bytes may not stay in the file.
pub(crate) fn rewritten_in_full(doc: &halopdf_cos::Document) -> bool {
    doc.reconstructed() || doc.encryption_changed() || doc.full_save_required()
}

/// [`rewritten_in_full`] for a copy for the application's own use, which may still hold pages that were deleted.
pub(crate) fn copied_in_full(doc: &halopdf_cos::Document) -> bool {
    doc.reconstructed() || doc.encryption_changed() || doc.full_copy_required()
}

/// `doc` written anew, or `None` when that file would be without something of it, or `doc` is without something
/// already. The writing itself tells, so for a sound document this takes no longer than writing it.
pub(crate) fn written_whole(doc: &halopdf_cos::Document, opts: &SaveOptions) -> Result<Option<Vec<u8>>, EditError> {
    if unread_parts::marked(doc) || !lost_pages(doc).is_empty() || !halopdf_organize::gaps(doc).is_empty() {
        return Ok(None);
    }
    let mut whole = true;
    let file = write_full_looking(doc, opts, &mut |_, read| whole &= read.is_ok());
    if whole { file.map(Some).map_err(|e| EditError::Write(e.to_string())) } else { Ok(None) }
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
    let failed = |e: halopdf_cos::CosError| EditError::Write(e.to_string());
    if !copied_in_full(doc) {
        if !rewritten_in_full(doc) {
            return write_own_copy(doc, opts).map_err(failed);
        }
        let mut noted = doc.clone();
        noted.trailer_mut().set(REWRITE.to_vec(), Object::Bool(true));
        return write_own_copy(&noted, opts).map_err(failed);
    }
    if let Some(file) = written_whole(doc, opts)? {
        return Ok(file);
    }
    let mut marked = doc.clone();
    unread_parts::mark(&mut marked).map_err(failed)?;
    for page in lost_pages(doc) {
        marked.update_dict(page.obj, |d| d.set(LEFT_OUT.to_vec(), Object::Bool(true))).map_err(failed)?;
    }
    halopdf_organize::mark_gaps(&mut marked)?;
    write_full(&marked, opts).map_err(failed)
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
