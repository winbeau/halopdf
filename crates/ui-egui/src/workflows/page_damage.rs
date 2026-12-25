//! Pages whose content the file holds only in part. Each document is looked through once, in the background after it
//! opens, and what is found is told above its pages: the page view draws what it can, and nothing on it says that
//! something is missing. Whole pages, pictures and annotations that can't be read are told of too, what no page shows as
//! missing, such as bookmarks and attached files, and form fields that only a script would bring up to date. The same record answers for the pages about to be printed or cut.

use std::collections::{BTreeSet, HashSet};

use halopdf_engine::{DamageReport, DamagedPage, DocId, LostAnnotations, MissingPages, PageDamage, PartKind, Unread, UnreadPart, print};
use halopdf_host::queue::Priority;

use crate::HaloPdfApp;
use crate::dialogs::missing_pages::rest_told;

/// Most pages the notice names.
const NAMED: usize = 5;

/// What can't be read of one document, kept from the check that found some until the document closes.
pub(crate) struct DamagedPages {
    /// Empty once an edit has removed all of it.
    report: DamageReport,
    /// The document's edit generation they were found in.
    generation: u64,
    /// The notice was closed. It stays closed while the document is open.
    pub(crate) closed: bool,
}

impl DamagedPages {
    /// Whether there is something to tell that the user hasn't put away.
    pub(crate) fn untold(&self) -> bool {
        !self.closed && !self.report.is_empty()
    }

    /// The pages the notice names, 0-based.
    pub(crate) fn named(&self) -> impl Iterator<Item = usize> {
        self.report.incomplete().into_iter().take(NAMED).map(|found| found.page)
    }

    /// The numbers of all the pages shown without something, for Document Properties; `None` when there are none.
    pub(crate) fn listed(&self) -> Option<String> {
        let pages = self.report.incomplete();
        (!pages.is_empty()).then(|| numbers(&pages))
    }

    /// Whether what can't be read is among it, and not only what an old version or a script leaves in doubt.
    pub(crate) fn names_unread(&self) -> bool {
        let DamageReport { pages, missing, annotations, parts, rest, .. } = &self.report;
        !(pages.is_empty() && missing.is_empty() && annotations.is_empty() && parts.is_empty() && rest.is_empty())
    }

    /// What the notice says: a sentence each for the damaged pages, the missing ones, each kind of thing the pages draw
    /// with, and the annotations, and what no page shows as missing as the question before a save names it.
    pub(crate) fn message(&self) -> String {
        let DamageReport { pages, missing, annotations, parts, rest, deleted_may_show, uncalculated } = &self.report;
        let mut told = Vec::new();
        told.extend((!pages.is_empty()).then(|| pages_told(pages)));
        told.extend((!missing.is_empty()).then(|| gaps_told(missing)));
        told.extend(parts_told(parts));
        told.extend((!annotations.is_empty()).then(|| annotations_told(annotations)));
        told.extend(rest_told(rest));
        let rebuilt = tl!(
            "This file is damaged and was reconstructed. The last changes made to it may be missing, and something deleted from it may show again."
        );
        told.extend(deleted_may_show.then(|| rebuilt.to_owned()));
        told.extend(uncalculated_told(*uncalculated));
        in_a_row(&told)
    }

    /// What the print dialog says of the pages `settings` prints; `None` when all of them can be read. A page that can't
    /// be read may print blank even though the page view draws it.
    pub(crate) fn printing(&self, settings: &print::Settings) -> Option<String> {
        if settings.content == print::Content::FormFieldsOnly {
            return None;
        }
        let printed: HashSet<usize> = settings.pages.iter().copied().collect();
        let damaged: Vec<DamagedPage> = self.report.incomplete().into_iter().filter(|found| printed.contains(&found.page)).collect();
        match damaged.as_slice() {
            [] => None,
            [one] => {
                let said = tl!("Page {n} can't be read in full, so it may print blank or incomplete.");
                Some(crate::i18n::fmt(said, &[("n", &(one.page + 1).to_string())]))
            }
            many => {
                let said = tl!("{n} of the pages to print can't be read in full and may print blank or incomplete: {pages}.");
                Some(crate::i18n::fmt(said, &[("n", &many.len().to_string()), ("pages", &first_numbers(many))]))
            }
        }
    }
}

fn pages_told(pages: &[DamagedPage]) -> String {
    if let [DamagedPage { page, damage }] = pages {
        let template = match damage {
            PageDamage::Partial => tl!("Page {n} is damaged: part of its content can't be read and may be missing or drawn wrongly."),
            PageDamage::Whole => tl!("Page {n} is damaged: its content can't be read, so it looks blank."),
        };
        return crate::i18n::fmt(template, &[("n", &(page + 1).to_string())]);
    }
    crate::i18n::fmt(
        tl!("{n} pages are damaged and may lack content: {pages}."),
        &[("n", &pages.len().to_string()), ("pages", &first_numbers(pages))],
    )
}

/// What is said of `n` fields that no script brings up to date.
fn uncalculated_told(n: usize) -> Option<String> {
    let template = match n {
        0 => return None,
        1 => tl!("A form field is calculated by a script. HaloPDF runs no scripts, so it keeps its value when you change others."),
        _ => tl!("{n} form fields are calculated by scripts. HaloPDF runs no scripts, so they keep their values when you change others."),
    };
    Some(crate::i18n::fmt(template, &[("n", &n.to_string())]))
}

/// `sentences` one after another. Chinese and Japanese put no space between them.
fn in_a_row(sentences: &[String]) -> String {
    sentences.join(if sentences.iter().all(|sentence| sentence.ends_with('。')) { "" } else { " " })
}

/// What a file that is about to be written would be without.
pub(crate) fn missing_told(places: &[Unread]) -> String {
    let (mut pages, mut parts, mut annotations) = (Vec::new(), Vec::new(), Vec::new());
    for place in places {
        match place {
            Unread::Pages(gap) => pages.push(*gap),
            Unread::Part(part) => parts.push(part.clone()),
            Unread::Annotations(lost) => annotations.push(*lost),
        }
    }
    let mut told = Vec::new();
    told.extend((!pages.is_empty()).then(|| gaps_told(&pages)));
    told.extend(parts_told(&parts));
    told.extend((!annotations.is_empty()).then(|| annotations_told(&annotations)));
    in_a_row(&told)
}

/// A sentence for each kind of `parts`, with the pages that lack one. Pages share pictures, so there may be one on many
/// pages.
fn parts_told(parts: &[UnreadPart]) -> Vec<String> {
    use PartKind::{Appearance, Fill, Mask, Picture, Resources};
    let told = [Picture, Mask, Fill, Appearance, Resources].into_iter().filter_map(|kind| {
        let of_kind: Vec<&UnreadPart> = parts.iter().filter(|part| part.kind == kind).collect();
        let pages: BTreeSet<usize> = of_kind.iter().flat_map(|part| part.pages.iter().copied()).collect();
        let template = match (kind, of_kind.len()) {
            (_, 0) => return None,
            (Picture, 1) => tl!("A picture on {pages} can't be read and isn't shown."),
            (Picture, _) => tl!("{n} pictures on {pages} can't be read and aren't shown."),
            (Mask, 1) => tl!("A transparency mask on {pages} can't be read, so what it covers is drawn wrongly."),
            (Mask, _) => tl!("{n} transparency masks on {pages} can't be read, so what they cover is drawn wrongly."),
            (Fill, 1) => tl!("A pattern or gradient on {pages} can't be read and isn't shown."),
            (Fill, _) => tl!("{n} patterns or gradients on {pages} can't be read and aren't shown."),
            (Appearance, 1) => tl!("A comment or form field on {pages} isn't shown as it should be: its look can't be read."),
            (Appearance, _) => tl!("{n} comments or form fields on {pages} aren't shown as they should be: their look can't be read."),
            (Resources, _) => tl!("The list of pictures and fonts for {pages} can't be read, so pictures may be missing and fonts replaced."),
        };
        let numbers: Vec<String> = pages.iter().map(|page| (page + 1).to_string()).collect();
        let on = if numbers.len() == 1 { tl!("page {pages}") } else { tl!("pages {pages}") };
        let on = crate::i18n::fmt(on, &[("pages", &first_of(&numbers))]);
        Some(crate::i18n::fmt(template, &[("n", &of_kind.len().to_string()), ("pages", &on)]))
    });
    told.collect()
}

/// Where pages can't be read at all, and how many when the file says.
fn gaps_told(places: &[MissingPages]) -> String {
    if let [MissingPages { after, count }] = places {
        let template = match (after, count) {
            (0, Some(1)) => tl!("A page before page 1 can't be read and isn't shown."),
            (0, Some(_)) => tl!("{count} pages before page 1 can't be read and aren't shown."),
            (0, None) => tl!("Pages before page 1 can't be read and aren't shown."),
            (_, Some(1)) => tl!("A page after page {n} can't be read and isn't shown."),
            (_, Some(_)) => tl!("{count} pages after page {n} can't be read and aren't shown."),
            (_, None) => tl!("Pages after page {n} can't be read and aren't shown."),
        };
        let count = count.map(|count| count.to_string()).unwrap_or_default();
        return crate::i18n::fmt(template, &[("n", &after.to_string()), ("count", &count)]);
    }
    let after: Vec<String> = places.iter().filter(|place| place.after > 0).map(|place| place.after.to_string()).collect();
    let template = match (after.len() < places.len(), after.len()) {
        (true, 1) => tl!("Pages can't be read and aren't shown before page 1 and after page {pages}."),
        (true, _) => tl!("Pages can't be read and aren't shown before page 1 and after pages {pages}."),
        (false, _) => tl!("Pages can't be read and aren't shown after pages {pages}."),
    };
    crate::i18n::fmt(template, &[("pages", &first_of(&after))])
}

fn annotations_told(lost: &[LostAnnotations]) -> String {
    // One page whose number of them is not known leaves the sum unknown.
    match lost.iter().map(|lost| lost.count).sum::<Option<usize>>() {
        Some(1) => tl!("A comment, link or form field can't be read and isn't shown.").to_owned(),
        Some(n) => crate::i18n::fmt(tl!("{n} comments, links or form fields can't be read and aren't shown."), &[("n", &n.to_string())]),
        None => tl!("Some comments, links or form fields can't be read and aren't shown.").to_owned(),
    }
}

/// The numbers of the first [`NAMED`] of `pages`, and how many more there are.
fn first_numbers(pages: &[DamagedPage]) -> String {
    first_of(&pages.iter().map(|found| (found.page + 1).to_string()).collect::<Vec<_>>())
}

fn first_of(numbers: &[String]) -> String {
    let named = numbers.get(..NAMED).unwrap_or(numbers).join(", ");
    match numbers.len().saturating_sub(NAMED) {
        0 => named,
        more => format!("{named} {}", crate::i18n::fmt(tl!("and {n} more"), &[("n", &more.to_string())])),
    }
}

fn numbers(pages: &[DamagedPage]) -> String {
    pages.iter().map(|found| (found.page + 1).to_string()).collect::<Vec<_>>().join(", ")
}

impl HaloPdfApp {
    /// Looks through the pages of document `id` in the background. A document that can't be edited can't be looked
    /// through either.
    pub(crate) fn check_pages(&mut self, id: DocId) {
        let Some((generation, check)) = self.session.get(id).and_then(|doc| Some((doc.edit_generation(), doc.page_check()?))) else { return };
        self.page_checks.submit(id, Priority::BACKGROUND, move |_| (generation, halopdf_engine::guard(|| check.report()).unwrap_or_default()));
    }

    /// The first of `pages` of document `id`, all 0-based, whose content can't be read in full. While the background
    /// check still has to tell of the document as it is now, the pages are looked through here.
    pub(crate) fn first_damaged(&mut self, id: DocId, pages: &[usize]) -> Option<usize> {
        self.poll_page_checks();
        let first = |found: &[DamagedPage]| found.iter().map(|found| found.page).find(|page| pages.contains(page));
        if !self.page_checks.contains(&id) {
            // No edit damages a page, so a document nothing was found in is still sound.
            return self.damaged_pages.get(&id).and_then(|known| first(&known.report.incomplete()));
        }
        let check = self.session.get(id)?.page_check()?;
        first(&halopdf_engine::guard(|| check.run()).unwrap_or_default())
    }

    /// Takes the checks that are done. An edit of a document with damaged pages may have moved or deleted them, so
    /// those documents, and no others, are looked through again after each edit.
    pub(crate) fn poll_page_checks(&mut self) {
        while let Some(done) = self.page_checks.try_recv() {
            let (generation, report) = done.result;
            if self.session.get(done.key).is_none() {
                continue;
            }
            match self.damaged_pages.get_mut(&done.key) {
                Some(known) => (known.generation, known.report) = (generation, report),
                None if report.is_empty() => {}
                None => {
                    self.damaged_pages.insert(done.key, DamagedPages { report, generation, closed: false });
                }
            }
        }
        let session = &self.session;
        self.damaged_pages.retain(|id, _| session.get(*id).is_some());
        let changed =
            |(id, known): (&DocId, &DamagedPages)| session.get(*id).is_some_and(|doc| doc.edit_generation() != known.generation).then_some(*id);
        let again: Vec<DocId> = self.damaged_pages.iter().filter_map(changed).filter(|id| !self.page_checks.contains(id)).collect();
        for id in again {
            self.check_pages(id);
        }
    }
}
