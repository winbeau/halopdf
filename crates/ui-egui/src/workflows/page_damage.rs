//! Pages whose content the file holds only in part. Each document is looked through once, in the background after it
//! opens, and what is found is told above its pages: the page view draws what it can, and nothing on it says that
//! something is missing. The same record answers for the pages about to be printed or cut.

use std::collections::HashSet;

use craft::host::queue::Priority;
use halopdf_engine::{DamagedPage, DocId, PageDamage, print};

use crate::HaloPdfApp;

/// Most pages the notice names.
const NAMED: usize = 5;

/// The damaged pages of one document, kept from the check that found some until the document closes.
pub(crate) struct DamagedPages {
    /// In page order; empty once an edit has removed them all.
    pages: Vec<DamagedPage>,
    /// The document's edit generation they were found in.
    generation: u64,
    /// The notice was closed. It stays closed while the document is open.
    pub(crate) closed: bool,
}

impl DamagedPages {
    /// Whether there is something to tell that the user hasn't put away.
    pub(crate) fn untold(&self) -> bool {
        !self.closed && !self.pages.is_empty()
    }

    /// The pages the notice names, 0-based.
    pub(crate) fn named(&self) -> impl Iterator<Item = usize> {
        self.pages.iter().take(NAMED).map(|found| found.page)
    }

    /// The numbers of all of them, for Document Properties; `None` when there are none.
    pub(crate) fn listed(&self) -> Option<String> {
        (!self.pages.is_empty()).then(|| numbers(&self.pages))
    }

    /// What the notice says.
    pub(crate) fn message(&self) -> String {
        if let [DamagedPage { page, damage }] = self.pages.as_slice() {
            let template = match damage {
                PageDamage::Partial => tl!("Page {n} is damaged: part of its content can't be read and may be missing or drawn wrongly."),
                PageDamage::Whole => tl!("Page {n} is damaged: its content can't be read, so it looks blank."),
            };
            return crate::i18n::fmt(template, &[("n", &(page + 1).to_string())]);
        }
        crate::i18n::fmt(
            tl!("{n} pages are damaged and may lack content: {pages}."),
            &[("n", &self.pages.len().to_string()), ("pages", &first_numbers(&self.pages))],
        )
    }

    /// What the print dialog says of the pages `settings` prints; `None` when all of them can be read. A page that can't
    /// be read may print blank even though the page view draws it.
    pub(crate) fn printing(&self, settings: &print::Settings) -> Option<String> {
        if settings.content == print::Content::FormFieldsOnly {
            return None;
        }
        let printed: HashSet<usize> = settings.pages.iter().copied().collect();
        let damaged: Vec<DamagedPage> = self.pages.iter().filter(|found| printed.contains(&found.page)).copied().collect();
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

/// The numbers of the first [`NAMED`] of `pages`, and how many more there are.
fn first_numbers(pages: &[DamagedPage]) -> String {
    let named = numbers(pages.get(..NAMED).unwrap_or(pages));
    match pages.len().saturating_sub(NAMED) {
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
        self.page_checks.submit(id, Priority::BACKGROUND, move |_| (generation, halopdf_engine::guard(|| check.run()).unwrap_or_default()));
    }

    /// The first of `pages` of document `id`, all 0-based, whose content can't be read in full. While the background
    /// check still has to tell of the document as it is now, the pages are looked through here.
    pub(crate) fn first_damaged(&mut self, id: DocId, pages: &[usize]) -> Option<usize> {
        self.poll_page_checks();
        let first = |found: &[DamagedPage]| found.iter().map(|found| found.page).find(|page| pages.contains(page));
        if !self.page_checks.contains(&id) {
            // No edit damages a page, so a document nothing was found in is still sound.
            return self.damaged_pages.get(&id).and_then(|known| first(&known.pages));
        }
        let check = self.session.get(id)?.page_check()?;
        first(&halopdf_engine::guard(|| check.run()).unwrap_or_default())
    }

    /// Takes the checks that are done. An edit of a document with damaged pages may have moved or deleted them, so
    /// those documents, and no others, are looked through again after each edit.
    pub(crate) fn poll_page_checks(&mut self) {
        #[cfg(target_arch = "wasm32")]
        self.page_checks.run_inline(1);
        while let Some(done) = self.page_checks.try_recv() {
            let (generation, pages) = done.result;
            if self.session.get(done.key).is_none() {
                continue;
            }
            match self.damaged_pages.get_mut(&done.key) {
                Some(known) => (known.generation, known.pages) = (generation, pages),
                None if pages.is_empty() => {}
                None => {
                    self.damaged_pages.insert(done.key, DamagedPages { pages, generation, closed: false });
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
