//! The question asked before a file is written that would be without pages of the document: its file still holds them,
//! but they can't be read, so they are not among the pages shown (`EditError::MissingPages`). Anything the engine
//! refuses so asks here with what to do after a yes: agree on the user's behalf and do the same thing again.

use std::sync::Arc;

use craft::ui::dialog::{DialogId, DialogResult, PromptChoice, StandardPrompt};
use halopdf_engine::{DocId, EditError, MissingPages, PagesMissing, Session};

use super::HaloPdfApp;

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
        let first = match &missing.source {
            Some(name) => crate::i18n::fmt(tl!("{name} has pages that can't be read."), &[("name", name)]),
            None => crate::workflows::page_damage::missing_told(&missing.places),
        };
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
        let prompt = StandardPrompt::custom(first)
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

/// The bytes of the source `missing` names. Several files may have that name: then those that lack pages just there, or
/// that can't be opened to see it.
fn incomplete(sources: &[(String, Arc<Vec<u8>>)], missing: &PagesMissing) -> Vec<Arc<Vec<u8>>> {
    let named: Vec<_> = sources.iter().filter(|(name, _)| Some(name) == missing.source.as_ref()).map(|(_, bytes)| bytes).collect();
    let one = named.len() == 1;
    named.into_iter().filter(|bytes| one || lacking(bytes).is_none_or(|places| places == missing.places)).cloned().collect()
}

/// Where the file `bytes` lacks pages, when it can be opened.
fn lacking(bytes: &Arc<Vec<u8>>) -> Option<Vec<MissingPages>> {
    let mut session = Session::new();
    let id = session.open("source", None, bytes.clone(), None).ok()?;
    Some(session.get(id)?.page_check()?.report().missing)
}
