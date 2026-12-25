//! The question asked before a file is written that would be without something of the document: its file still holds
//! it, but it can't be read (`EditError::MissingPages`). That may be whole pages, what pages draw with, or what no page
//! shows, such as bookmarks. Anything the engine refuses so asks here with what to do after a yes: agree on the user's
//! behalf and do the same thing again.

use std::sync::Arc;

use halopdf_engine::{DocId, EditError, PagesMissing, RestKind, Unread, UnreadRest};
use halopdf_ui::dialog::{DialogId, DialogResult, PromptChoice, StandardPrompt};

use super::HaloPdfApp;
use crate::i18n::fmt;

type Then = Box<dyn FnOnce(&mut HaloPdfApp, &egui::Context, bool)>;

/// What is to be done without the pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Purpose {
    /// Writing a file: a save, a split, an optimised or a signed copy.
    Save,
    /// Combining files.
    Combine,
    /// Inserting a file into the document.
    Insert,
    /// Writing changed copies of files that stay as they are.
    Copy,
}

/// A question waiting for its answer.
pub(crate) struct Question {
    dialog: DialogId,
    then: Then,
}

impl HaloPdfApp {
    /// Asks whether to go on without the pages `missing` tells of, then runs `then` with the answer. After a yes that
    /// agrees in the session ([`halopdf_engine::Session::accept_missing_pages`] and its like) and does again what was
    /// refused. Cancel is the default.
    pub(crate) fn ask_missing_pages(
        &mut self,
        missing: &PagesMissing,
        purpose: Purpose,
        then: impl FnOnce(&mut Self, &egui::Context, bool) + 'static,
    ) {
        let (second, proceed) = match purpose {
            Purpose::Combine => (tl!("The combined file will not have them."), tl!("Combine Without Them")),
            Purpose::Insert => (tl!("The inserted pages will not include them."), tl!("Insert Without Them")),
            Purpose::Copy => (tl!("The new file will not have them. The original file stays as it is."), tl!("Save Without Them")),
            Purpose::Save if missing.ordinary_save_keeps => {
                (tl!("The new file will not have them. Saving over the original file keeps them."), tl!("Save Without Them"))
            }
            Purpose::Save => (
                tl!("The new file will not have them. Only the original file on disk still does: save under another name to keep it."),
                tl!("Save Without Them"),
            ),
        };
        let prompt = StandardPrompt::custom(told(missing))
            .title(tl!("Some content can't be read"))
            .paragraph(second)
            .button(PromptChoice::Proceed, proceed)
            .button(PromptChoice::Cancel, tl!("Cancel"))
            .default_choice(PromptChoice::Cancel)
            .instance(("missing-pages", self.prompts.missing_asked));
        self.prompts.missing_asked = self.prompts.missing_asked.wrapping_add(1);
        let dialog = self.dialogs.open(prompt);
        self.prompts.missing_pages.push(Question { dialog, then: Box::new(then) });
    }

    /// `result` of something done with document `id`, or `None` when it was refused for missing pages: then the user is
    /// asked, and `again` does it once more after a yes.
    pub(crate) fn unless_missing<T>(
        &mut self,
        id: DocId,
        result: Result<T, EditError>,
        again: impl FnOnce(&mut Self, &egui::Context) + 'static,
    ) -> Option<Result<T, EditError>> {
        match result {
            Err(EditError::MissingPages(missing)) => {
                self.ask_missing_pages(&missing, Purpose::Save, move |app, ctx, yes| {
                    if yes {
                        app.session.accept_missing_pages(id);
                        again(app, ctx);
                    }
                });
                None
            }
            result => Some(result),
        }
    }

    /// [`Self::unless_missing`] for files combined: `sources` are their names and the very bytes that were combined.
    pub(crate) fn unless_missing_in<T>(
        &mut self,
        sources: &[(String, Arc<Vec<u8>>)],
        result: Result<T, EditError>,
        again: impl FnOnce(&mut Self, &egui::Context) + 'static,
    ) -> Option<Result<T, EditError>> {
        match result {
            Err(EditError::MissingPages(missing)) => {
                let agreed = incomplete(sources, &missing);
                self.ask_missing_pages(&missing, Purpose::Combine, move |app, ctx, yes| {
                    if yes {
                        agreed.iter().for_each(|bytes| app.session.accept_missing_pages_in(bytes));
                        again(app, ctx);
                    }
                });
                None
            }
            result => Some(result),
        }
    }

    /// Takes the answers given in this pass.
    pub(super) fn missing_pages_pass(&mut self, ctx: &egui::Context) {
        for question in std::mem::take(&mut self.prompts.missing_pages) {
            let Some(answer) = self.dialogs.take_by_id::<StandardPrompt>(question.dialog) else {
                self.prompts.missing_pages.push(question);
                continue;
            };
            let yes = matches!(answer, DialogResult::Ok(answer) if answer.choice == PromptChoice::Proceed);
            (question.then)(self, ctx, yes);
        }
    }
}

/// The bytes of the source `missing` names. Several files may have that name: then those that lack what it tells of, or
/// that can't be opened to see it.
fn incomplete(sources: &[(String, Arc<Vec<u8>>)], missing: &PagesMissing) -> Vec<Arc<Vec<u8>>> {
    let named: Vec<_> = sources.iter().filter(|(name, _)| Some(name) == missing.source.as_ref()).map(|(_, bytes)| bytes).collect();
    let one = named.len() == 1;
    named.into_iter().filter(|bytes| one || missing.is_of(bytes) != Some(false)).cloned().collect()
}

/// What can't be read, a sentence for each kind of thing, after one for the file when it is one of several.
fn told(missing: &PagesMissing) -> String {
    let mut told = Vec::new();
    if let Some(name) = &missing.source {
        let pages = missing.places.iter().any(|place| matches!(place, Unread::Pages(_)));
        let said = if pages { tl!("{name} has pages that can't be read.") } else { tl!("{name} has content that can't be read.") };
        told.push(fmt(said, &[("name", name)]));
    }
    if !missing.places.is_empty() {
        told.push(crate::workflows::page_damage::missing_told(&missing.places));
    }
    told.extend(rest_told(&missing.rest));
    // Chinese puts no space between sentences.
    told.join(if told.iter().all(|sentence| sentence.ends_with('。')) { "" } else { " " })
}

/// What is said of things that no page shows as missing.
pub(crate) fn rest_told(rest: &[UnreadRest]) -> Vec<String> {
    let (mut told, mut parts) = (Vec::new(), Vec::new());
    for UnreadRest { kind, pages } in rest {
        let name = match kind {
            RestKind::Fonts => {
                let said = tl!("The fonts on {pages} can't be read in full, so text there may look different.");
                told.push(fmt(said, &[("pages", &on_pages(pages))]));
                continue;
            }
            RestKind::Colours => {
                let said = tl!("The colours on {pages} can't be read in full and may look different.");
                told.push(fmt(said, &[("pages", &on_pages(pages))]));
                continue;
            }
            RestKind::Page => tl!("other content"),
            RestKind::Bookmarks => tl!("bookmarks"),
            RestKind::Attachments => tl!("attached files"),
            RestKind::Tags => tl!("accessibility tags"),
            RestKind::Destinations => tl!("named destinations"),
            RestKind::Fields => tl!("form fields"),
            RestKind::Layers => tl!("layers"),
            RestKind::PageLabels => tl!("page labels"),
            RestKind::Properties => tl!("document properties"),
            RestKind::Other => tl!("other data"),
        };
        parts.push(if pages.is_empty() { name.to_owned() } else { fmt(tl!("{part} on {pages}"), &[("part", name), ("pages", &on_pages(pages))]) });
    }
    if !parts.is_empty() {
        told.push(fmt(tl!("These can't be read in full: {parts}."), &[("parts", &parts.join(tl!(", ")))]));
    }
    told
}

/// The first of `pages`, 0-based, by their numbers, and how many more there are.
fn on_pages(pages: &[usize]) -> String {
    const NAMED: usize = 5;
    let numbers: Vec<String> = pages.iter().take(NAMED).map(|page| (page + 1).to_string()).collect();
    let mut numbers = numbers.join(", ");
    if let Some(more) = pages.len().checked_sub(NAMED).filter(|more| *more > 0) {
        numbers = format!("{numbers} {}", fmt(tl!("and {n} more"), &[("n", &more.to_string())]));
    }
    fmt(if pages.len() == 1 { tl!("page {pages}") } else { tl!("pages {pages}") }, &[("pages", &numbers)])
}

#[cfg(test)]
mod tests {
    use halopdf_engine::{MissingPages, PartKind, Session, UnreadPart};

    use super::*;

    fn missing(source: Option<&str>, places: Vec<Unread>, rest: &[(RestKind, &[usize])]) -> PagesMissing {
        let rest = rest.iter().map(|(kind, pages)| UnreadRest { kind: *kind, pages: pages.to_vec() }).collect();
        PagesMissing { source: source.map(Into::into), places, rest, ordinary_save_keeps: true }
    }

    /// Each kind of thing is named, with its pages where it has any.
    #[test]
    fn the_question_names_what_no_page_shows() {
        use RestKind::{Attachments, Bookmarks, Colours, Fonts, Page};
        let picture = Unread::Part(UnreadPart { kind: PartKind::Picture, pages: vec![0] });
        let cases = [
            (missing(None, Vec::new(), &[(Bookmarks, &[])]), "These can't be read in full: bookmarks."),
            (
                missing(None, Vec::new(), &[(Page, &[2]), (Bookmarks, &[]), (Attachments, &[0, 1])]),
                "These can't be read in full: other content on page 3, bookmarks, attached files on pages 1, 2.",
            ),
            (
                missing(None, vec![picture.clone()], &[(Fonts, &[0, 1, 2, 3, 4, 5, 6]), (Colours, &[1])]),
                "A picture on page 1 can't be read and isn't shown. The fonts on pages 1, 2, 3, 4, 5 and 2 more can't be read in full, so text there may look different. The colours on page 2 can't be read in full and may look different.",
            ),
            (
                missing(Some("a.pdf"), Vec::new(), &[(Bookmarks, &[])]),
                "a.pdf has content that can't be read. These can't be read in full: bookmarks.",
            ),
            (
                missing(Some("a.pdf"), vec![MissingPages { after: 1, count: Some(2) }.into(), picture], &[]),
                "a.pdf has pages that can't be read. 2 pages after page 1 can't be read and aren't shown. A picture on page 1 can't be read and isn't shown.",
            ),
        ];
        for (missing, expected) in cases {
            assert_eq!(told(&missing), expected);
        }
    }

    /// Of two files of one name, a yes is for the one that lacks what was told, whatever that is. Otherwise nothing is
    /// agreed to, and the same question comes again after every yes.
    #[test]
    fn a_yes_is_for_the_file_that_lacks_what_was_told() {
        let file = |catalog: &str| {
            let objects = [
                &format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>"),
                "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 9 9] >>",
                "<< /Type /Page /Parent 2 0 R >>",
                "<< /Cut (off",
            ];
            let (mut out, mut table) = ("%PDF-1.7\n".to_string(), "0000000000 65535 f \n".to_string());
            for (i, object) in objects.iter().enumerate() {
                table += &format!("{:010} 00000 n \n", out.len());
                out += &format!("{} 0 obj\n{object}\nendobj\n", i + 1);
            }
            let start = out.len();
            Arc::new(format!("{out}xref\n0 5\n{table}trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n").into_bytes())
        };
        let (sound, other, lacking) = (file(""), file("/PageLabels 4 0 R"), file("/Outlines 4 0 R"));
        let sources: Vec<(String, Arc<Vec<u8>>)> = [&sound, &other, &lacking].map(|bytes| ("scan.pdf".to_string(), bytes.clone())).to_vec();
        let Err(EditError::MissingPages(missing)) = Session::new().combine(&[sources[0].clone(), sources[2].clone()]) else {
            panic!("the bookmarks can't be read, so the user is asked");
        };
        let agreed = incomplete(&sources, &missing);
        assert!(matches!(agreed.as_slice(), [one] if Arc::ptr_eq(one, &lacking)), "{} of 3", agreed.len());
    }
}
