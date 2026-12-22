//! Copied pages leave their digital signatures behind and keep what those show as stamps, whether the pages are pasted,
//! extracted, split off or merged. The user is told, as the pages look the same.

use std::sync::Arc;

use halopdf_engine::{Document, Session};

use crate::HaloPdfApp;

/// Whether `doc` has a digital signature on one of `pages` (0-based), or on any page for `None`.
pub(crate) fn on_pages(doc: &Document, pages: Option<&[usize]>) -> bool {
    doc.signatures.iter().any(|s| s.signed && s.page.is_some_and(|page| pages.is_none_or(|pages| pages.contains(&page))))
}

/// [`on_pages`] for the file `bytes`; `pages` picks the pages of a document that has so many.
pub(crate) fn in_file(bytes: &Arc<Vec<u8>>, password: Option<&str>, pages: impl FnOnce(usize) -> Option<Vec<usize>>) -> bool {
    // A signature names the bytes it covers as they stand in the file, so that is never compressed: most files need no
    // opening to tell that they have none.
    if !bytes.split(|b| *b == b'/').any(|rest| rest.starts_with(b"ByteRange")) {
        return false;
    }
    let mut session = Session::new();
    let Ok(id) = session.open("", None, bytes.clone(), password) else { return false };
    session.get(id).is_some_and(|doc| on_pages(doc, pages(doc.info.pages.len()).as_deref()))
}

impl HaloPdfApp {
    /// Says that the pages just copied left digital signatures behind, when they did.
    pub(crate) fn tell_signatures_left(&mut self, left: bool) {
        if left {
            self.notify_tr("The digital signatures on the copied pages stayed behind. Only what they show was kept, as stamps.");
        }
    }
}
