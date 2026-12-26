//! The text selected on the page with the Select tool, which Format text formats as it is: nothing has to be opened first, as
//! in Word. A selection in one paragraph opens it with the first change, with the same letters selected; one over several
//! gives each of them the change, in one step, and stays.

use std::ops::Range;
use std::sync::Arc;

use halopdf_engine::{Document, PageLetters, Unfit};
use halopdf_pages::ui::{TextSelection as PageSelection, TextSpan};
use halopdf_render::PageText;

use crate::canvas::PageSession;
use crate::edit_text_ui::{LineEditor, char_range};
use crate::{HaloPdfApp, QuickTool};

/// What the selection is to Format text.
#[derive(Clone, Debug)]
pub(crate) enum Chosen {
    /// These letters, each paragraph as it would open.
    Text(Vec<LineEditor>),
    /// Text that can't be formatted from here, and why.
    Not(&'static str),
}

/// The selection of a view as it was looked at last.
#[derive(Debug)]
pub(crate) struct Choice {
    /// The document's edits then.
    generation: u64,
    /// `None` while the page is read again after its text was given a format ([`Kept`]).
    selection: Option<PageSelection>,
    /// Whether the text of its page was read.
    read: bool,
    /// `None` when it has no letters, or its page isn't read yet.
    chosen: Option<Chosen>,
}

/// A selection to make again once the page is read: the letters it is of, among all of the page's.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Kept {
    page: usize,
    letters: String,
    range: Range<usize>,
    /// The page is read, and has its letters in another order: text that runs over other text is read together with it. No
    /// selection takes them then, and the paragraphs stay chosen without one.
    lost: bool,
}

/// Where the glyphs of a page's text layer are in its paragraphs, for the document as it was when it was worked out.
#[derive(Debug)]
pub(crate) struct Read {
    generation: u64,
    text: Arc<PageText>,
    pub(crate) letters: Option<PageLetters>,
}

/// The letters of `text`, each with its glyph, spaces left out.
fn letters_of(text: &PageText) -> impl Iterator<Item = (usize, char)> {
    text.glyphs.iter().enumerate().flat_map(|(n, glyph)| glyph.text.chars().filter(|c| !c.is_whitespace()).map(move |c| (n, c)))
}

/// What Format text formats of the page's selection in view `view`, as [`follow`] found it.
pub(crate) fn of(app: &HaloPdfApp, view: usize) -> Option<&Chosen> {
    let shown = app.views.get(view).filter(|_| app.quick_tool == QuickTool::Select)?;
    self::shown(&shown.session, app.session.get(shown.id)?.edit_generation())
}

/// What the selection of `session` is, for the document as it is at `generation`.
pub(crate) fn shown(session: &PageSession, generation: u64) -> Option<&Chosen> {
    let choice = session.chosen.as_ref()?;
    let now = choice.selection == session.text.selection && (choice.selection.is_some() || session.kept.is_some());
    choice.chosen.as_ref().filter(|_| now && choice.generation == generation)
}

/// The paragraphs chosen in `session` that a change is not made of, which is made of `changed`: they have what was picked already.
/// Each comes with how many letters come before it.
pub(crate) fn unchanged(session: &PageSession, doc: &Document, changed: &[LineEditor]) -> Vec<(LineEditor, usize)> {
    let Some(Chosen::Text(all)) = shown(session, doc.edit_generation()) else { return Vec::new() };
    let others = all.iter().filter(|ed| !changed.iter().any(|own| (own.page, own.block) == (ed.page, ed.block)));
    others.map(|ed| (ed.clone(), ed.letters_ahead(&doc.text_blocks(ed.page)))).collect()
}

/// Why the text selected on the page can't be formatted; `None` when it can be, or when none is.
pub(crate) fn why_not(app: &HaloPdfApp) -> Option<&'static str> {
    let (view, _) = app.active_ids()?;
    // Select All of a document takes all of its pages.
    if app.quick_tool == QuickTool::Select && app.views.get(view)?.all_text_active() {
        return Some(over_pages());
    }
    match of(app, view)? {
        Chosen::Not(why) => Some(why),
        Chosen::Text(_) => None,
    }
}

/// Whether the selection changed since [`follow`] looked at it.
pub(crate) fn is_behind(app: &HaloPdfApp) -> bool {
    let Some(session) = app.active_ids().and_then(|(view, _)| app.views.get(view)).map(|view| &view.session) else { return false };
    app.quick_tool == QuickTool::Select && session.kept.is_none() && session.chosen.as_ref().and_then(|c| c.selection) != session.text.selection
}

/// Looks at the selection of the page shown again when it changed, once in each pass before the controls show it. While the
/// button is down it is still being made (`held`).
pub(crate) fn follow(app: &mut HaloPdfApp, held: bool) {
    let Some((view, id)) = app.active_ids() else { return };
    let select = app.quick_tool == QuickTool::Select;
    let Some(doc) = app.session.get(id) else { return };
    let Some(session) = app.views.get_mut(view).map(|view| &mut view.session) else { return };
    let generation = doc.edit_generation();
    if !select {
        (session.chosen, session.kept) = (None, None);
        return;
    }
    if let Some(kept) = session.kept.take() {
        match session.texts.get(&kept.page).filter(|_| session.text.selection.is_none()) {
            // Another selection was made, or another edit.
            _ if session.text.selection.is_some() || session.chosen.as_ref().is_none_or(|choice| choice.generation != generation) => {}
            None => {
                session.kept = Some(kept);
                return;
            }
            Some(_) if kept.lost => {
                session.kept = Some(kept);
                return;
            }
            Some(text) => {
                session.text.selection = again(&kept, text);
                if session.text.selection.is_none() {
                    session.kept = Some(Kept { lost: true, ..kept });
                    return;
                }
                if let Some(choice) = session.chosen.as_mut() {
                    choice.selection = session.text.selection;
                }
            }
        }
    }
    let Some(selection) = session.text.selection else {
        session.chosen = None;
        return;
    };
    let read = session.texts.contains_key(&selection.page);
    let same = |choice: &Choice| (choice.generation, choice.selection, choice.read) == (generation, Some(selection), read);
    if held || session.chosen.as_ref().is_some_and(same) {
        return;
    }
    let chosen = choose(session, doc, &selection);
    session.chosen = Some(Choice { generation, selection: Some(selection), read, chosen });
}

/// Where the glyphs of `page` are in its paragraphs. `None` until the page is read, and for a document that can't be changed.
pub(crate) fn letters_on<'s>(session: &'s mut PageSession, doc: &Document, page: usize) -> Option<&'s PageLetters> {
    let (text, generation) = (session.texts.get(&page)?, doc.edit_generation());
    let same = |read: &Read| read.generation == generation && Arc::ptr_eq(&read.text, text);
    if !session.read_letters.as_ref().is_some_and(same) {
        session.read_letters = Some(Read { generation, letters: doc.page_letters(page, text), text: text.clone() });
    }
    session.read_letters.as_ref()?.letters.as_ref()
}

/// What `selection` is to Format text. `None` until its page is read.
fn choose(session: &mut PageSession, doc: &Document, selection: &PageSelection) -> Option<Chosen> {
    let page = selection.page;
    if selection.pages().start() != selection.pages().end() {
        return Some(Chosen::Not(over_pages()));
    }
    if !doc.allows_modification() {
        return Some(Chosen::Not(tl!("This document is protected against changes, so its text can't be formatted.")));
    }
    let text = session.texts.get(&page)?.clone();
    // A column, or the rows of a table, are read by where they stand.
    let TextSpan::Run { anchor, head, .. } = selection.span else { return Some(Chosen::Not(apart())) };
    let letters = letters_on(session, doc, page)?;
    let glyphs = anchor.min(head)..anchor.max(head).saturating_add(1).min(text.glyphs.len());
    let stretches = match letters.stretches(&text, glyphs) {
        Ok(stretches) if stretches.is_empty() => return None,
        Ok(stretches) => stretches,
        Err(Unfit::Apart) => return Some(Chosen::Not(apart())),
        Err(Unfit::Elsewhere) => {
            return Some(Chosen::Not(tl!("Some of the selected text is part of a drawing. Choose Edit text and click it first.")));
        }
    };
    let (blocks, lines) = (doc.text_blocks(page), Arc::new(doc.text_lines(page)));
    let which: Vec<usize> = stretches.iter().map(|(block, _)| *block).collect();
    if which.iter().any(|block| blocks.get(*block).is_some_and(|own| own.invisible)) {
        return Some(Chosen::Not(tl!("This text was recognized in a picture. Choose Edit text and click it to change it.")));
    }
    let mut out = Vec::with_capacity(stretches.len());
    for ((block, bytes), form) in stretches.into_iter().zip(doc.paragraph_forms(page, &which)) {
        let own = blocks.get(block)?;
        let mut ed = LineEditor::of((page, block), own, Arc::clone(&lines), doc.level_text(page, block), form).on(doc);
        ed.selection = Some(char_range(&ed.text, &bytes));
        out.push(ed);
    }
    Some(Chosen::Text(out))
}

fn over_pages() -> &'static str {
    tl!("The selection is on several pages. Select text on one page to format it.")
}

fn apart() -> &'static str {
    tl!("Select text that stands together, without leaving out any between, to format it.")
}

/// The selection `kept` tells of, in `text`, which the page has now; `None` when that says something else.
fn again(kept: &Kept, text: &PageText) -> Option<PageSelection> {
    let letters: Vec<(usize, char)> = letters_of(text).collect();
    if !letters.iter().map(|(_, c)| *c).eq(kept.letters.chars()) {
        return None;
    }
    let (from, to) = (letters.get(kept.range.start)?.0, letters.get(kept.range.end.checked_sub(1)?)?.0);
    Some(PageSelection::new(kept.page, TextSpan::run(from, kept.page, to)))
}

/// The selection of `session` as [`again`] finds it once the page is read anew.
pub(crate) fn keep(session: &PageSession) -> Option<Kept> {
    let selection = session.text.selection?;
    let text = session.texts.get(&selection.page)?;
    let TextSpan::Run { anchor, head, .. } = selection.span else { return None };
    let letters: Vec<(usize, char)> = letters_of(text).collect();
    let from = letters.partition_point(|(glyph, _)| *glyph < anchor.min(head));
    let to = letters.partition_point(|(glyph, _)| *glyph <= anchor.max(head));
    Some(Kept { page: selection.page, letters: letters.into_iter().map(|(_, c)| c).collect(), range: from..to, lost: false })
}

impl Kept {
    /// To be looked for again on the page as it is read next.
    pub(crate) fn anew(self) -> Self {
        Kept { lost: false, ..self }
    }

    /// Whether the letters are chosen without a selection that shows them.
    pub(crate) fn is_lost(&self) -> bool {
        self.lost
    }
}

impl Choice {
    /// `paragraphs` as they are after a change made of them, until the page is read again.
    pub(crate) fn after(generation: u64, paragraphs: Vec<LineEditor>) -> Self {
        Choice { generation, selection: None, read: true, chosen: Some(Chosen::Text(paragraphs)) }
    }
}
