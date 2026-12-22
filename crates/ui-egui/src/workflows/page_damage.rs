//! Pages whose content the file holds only in part. Each document is looked through once, in the background after it
//! opens, and what is found is told above its pages: the page view draws what it can, and nothing on it says that
//! something is missing.

use craft::host::queue::Priority;
use halopdf_engine::{DamagedPage, DocId, PageDamage};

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
        let named = numbers(self.pages.get(..NAMED).unwrap_or(&self.pages));
        let pages = match self.pages.len().saturating_sub(NAMED) {
            0 => named,
            more => format!("{named} {}", crate::i18n::fmt(tl!("and {n} more"), &[("n", &more.to_string())])),
        };
        crate::i18n::fmt(tl!("{n} pages are damaged and may lack content: {pages}."), &[("n", &self.pages.len().to_string()), ("pages", &pages)])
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
