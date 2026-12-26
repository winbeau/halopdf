//! Edit a PDF ▸ Edit text & images: boxes around the paragraphs and images already on the page.
//! Click a paragraph to edit it in place (⌘Enter or clicking away applies and rewraps it to the
//! box, Esc cancels); drag it to move it, or drag the handle on its left or right edge to rewrap
//! it to a new width. Click an image to select it: drag to move, drag a corner to resize (keeping
//! its proportions), right-click for rotate, flip, replace, save and delete; Delete removes it.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use egui::epaint::text::CharIndex;
use egui::{Pos2, Rect, Vec2, pos2, vec2};
use halopdf_behavior::CanvasView;
use halopdf_behavior::edit_history::{EditHistory, Step};
use halopdf_behavior::geometry::quad::{BoxAllow, BoxHandles, BoxRules, BoxState, ScaleRule};
use halopdf_behavior::kurbo::{BezPath, Point, Rect as DocRect, Shape as _};
use halopdf_behavior::value::{EditEvent, GestureId, Mixed};
use halopdf_draw::ui::transform::TransformBox;
use halopdf_engine::{Edit, FontSource, LetterFonts, LevelText, TextFormat, TextTurn};
use halopdf_pages::ui::PageBody;
use halopdf_render::DocInfo;
use halopdf_text::ui::editor::{CaretLine, EditKind, EditorEnd, HostLine, HostRun, TextEditor, TextEditorHost, TextSelection, click_selection};
use halopdf_theme::variant::Tone;
use halopdf_ui::canvas_controls::SelectionOutline;
use halopdf_ui::contract::{Bind, Props as _, Show as _};
use halopdf_ui::fonts::FontRef;
use halopdf_ui::runtime::focus::FocusRequest;

use crate::canvas::page_parts::{Owner, PagePartsOutput};
use crate::canvas::{PageGeometry, PageSession, PageXform};
use crate::format_text_ui::format::Format;
use crate::format_text_ui::painter;

// PLAN: at the base `image.rs` imports `ACCENT`, `Color32`, `Stroke` and `PagePointer` from here; they
// leave with the old overlay (pdf-edit-w9's rewrite takes theme roles instead).
mod background;
mod draft;
mod image;
mod latest;
mod layout;
mod letters;
mod press;
mod scan;
mod sideways;
mod slant;
mod typing;
mod unread;

pub(crate) use background::TextBackground;
use draft::{ParagraphCover, ParagraphText};
pub use image::{CropMode, ImageAction, ImageSelection};
pub(crate) use image::{
    PictureGuides, PictureMenu, delete_picture, picture_context, picture_controls, picture_menu, picture_parts, picture_press, user_to_screen,
};
#[doc(hidden)]
pub use latest::wait_for_drafts;
pub(crate) use layout::editor_font;
#[cfg(test)]
use layout::{DARK_EDITOR_FILL, contrast, editor_fill, editor_job};
use layout::{color32, editor_galley, line_shapes, look_of, source_look};
use letters::OpenLetters;
use press::draw_move;
pub(crate) use press::{Stroke, page_parts, paragraph_press};
pub(crate) use scan::format_stays;
use scan::{Carried, Picture, Placed};
pub(crate) use sideways::{Lying, Reread};
use slant::Slant;
pub(crate) use slant::{TextFrame, text_at};
pub(crate) use typing::Look;
use typing::{Dressed, Typing};
pub(crate) use unread::Unread;

/// What an edit box shows text for: a page paragraph, or text added in this session.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum TextTarget {
    Block(usize),
    Added(usize),
}

/// How many faint Edit-text outlines are drawn per page per frame. CAD plots can draw
/// ~1000 tiny images on one page; stroking all of them every frame (plus a hover query
/// per box) stalls the UI. Past this, only the selected and hovered boxes are outlined:
/// hit-testing still covers every image, so nothing becomes unselectable.
pub(crate) const MAX_OUTLINES: usize = 250;

/// The char offset of byte `at` in `text`; the end when `at` is past it or inside a char.
fn char_of(text: &str, at: usize) -> usize {
    text.get(..at).map_or_else(|| text.chars().count(), |head| head.chars().count())
}

/// The byte offset of char `at` in `text`; the end when `at` is past it.
fn byte_of(text: &str, at: usize) -> usize {
    text.char_indices().nth(at).map_or(text.len(), |(byte, _)| byte)
}

/// The bytes of `text` that `selection` selects: the editor's selection is in chars, and the engine
/// (formatting ranges, source runs) addresses bytes.
pub(crate) fn selected_bytes(text: &str, selection: &TextSelection) -> Range<usize> {
    let chars = selection.range();
    byte_of(text, chars.start)..byte_of(text, chars.end)
}

/// The selection of `bytes` of `text`, in chars: what [`selected_bytes`] turns back.
pub(crate) fn char_range(text: &str, bytes: &Range<usize>) -> TextSelection {
    TextSelection::new(char_of(text, bytes.start), char_of(text, bytes.end))
}

/// The word, in chars of `text`, that a click nearest char `at` is on: on the one before `at` with `before`. Chinese and Japanese
/// are parted by a dictionary, other writing at its spaces and signs.
pub(crate) fn word_near(text: &str, at: usize, before: bool) -> Range<usize> {
    let letter = |n: usize| halopdf_engine::unspaced_word(text, byte_of(text, n));
    let on = if before { at.checked_sub(1) } else { Some(at) };
    // At the end of the text, or before a sign, it is the word that ends there.
    let word =
        on.and_then(letter).or_else(|| at.checked_sub(1).filter(|_| !text.chars().nth(at).is_some_and(char::is_alphanumeric)).and_then(letter));
    word.map_or_else(|| click_selection(text, at, before, 0..0, 2), |bytes| char_of(text, bytes.start)..char_of(text, bytes.end))
}

/// How many letters `text` has: rows and spaces come and go as it wraps elsewhere, and its letters stay.
fn letter_count(text: &str) -> usize {
    text.chars().filter(|c| !c.is_whitespace()).count()
}

/// Where the text of an open paragraph is after a change of its format: the paragraph of `blocks` with the first of the
/// letters that `selection` of `before` selects, and those of them it has, in its own offsets. `ahead` letters of the page
/// come before the text. It may wrap elsewhere, and letters of very different sizes can make it several paragraphs. `None`
/// when the page has other letters there, and the offsets would name them.
fn found_again(
    blocks: &[halopdf_engine::TextBlock],
    ahead: usize,
    before: &str,
    selection: Option<TextSelection>,
) -> Option<(usize, Option<TextSelection>)> {
    let letters: Vec<char> = before.chars().filter(|c| !c.is_whitespace()).collect();
    let places = blocks.iter().enumerate().flat_map(|(n, block)| block.editor_text.chars().enumerate().map(move |(i, c)| (n, i, c)));
    let places: Vec<(usize, usize, char)> = places.filter(|(.., c)| !c.is_whitespace()).skip(ahead).take(letters.len()).collect();
    if letters.is_empty() || !places.iter().map(|(.., c)| c).eq(&letters) {
        return None;
    }
    let Some(selection) = selection else { return places.first().map(|(n, ..)| (*n, None)) };
    // How many of the letters are before an offset: a selection starts at the one after them, and ends behind the last.
    let passed = |at: usize| before.chars().take(at).filter(|c| !c.is_whitespace()).count();
    let range = selection.range();
    let (from, to) = (passed(range.start), passed(range.end));
    if from >= to {
        // A caret stays behind the letter it is after.
        let place = to.checked_sub(1).and_then(|i| places.get(i)).map(|(n, i, _)| (*n, i + 1));
        let (n, at) = place.or_else(|| places.first().map(|(n, i, _)| (*n, *i)))?;
        return Some((n, Some(TextSelection::caret_at(at))));
    }
    let (n, start, _) = *places.get(from)?;
    let end = places.get(from..to)?.iter().rfind(|(own, ..)| *own == n).map_or(start, |(_, i, _)| i + 1);
    Some((n, Some(if selection.caret >= selection.anchor { TextSelection::new(start, end) } else { TextSelection::new(end, start) })))
}

/// Format text ▸ Superscript or Subscript on `text`: on the `selection`, or all of it without one
/// ([`halopdf_engine::text_script::toggle`]). A selection follows the converted characters and keeps
/// which end is the caret. Whether the text changed.
pub(crate) fn toggle_script(text: &mut String, selection: &mut Option<TextSelection>, script: halopdf_engine::text_script::Script) -> bool {
    if selection.is_some_and(|s| s.is_empty()) {
        *selection = None;
    }
    let bytes = selection.as_ref().map(|s| selected_bytes(text, s));
    let Some((toggled, range)) = halopdf_engine::text_script::toggle(text, bytes.as_ref(), script) else { return false };
    if let Some(old) = *selection {
        let (start, end) = (char_of(&toggled, range.start), char_of(&toggled, range.end));
        *selection = Some(if old.caret >= old.anchor { TextSelection::new(start, end) } else { TextSelection::new(end, start) });
    }
    *text = toggled;
    true
}

/// What a paragraph box's text, selection and rows' alignments were at one point of its typing.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Typed {
    /// The paragraph's text.
    pub text: String,
    /// The selection, in chars of `text`.
    pub selection: Option<TextSelection>,
    /// The rows' own alignments, one for each line of `text`.
    pub aligns: Vec<Option<halopdf_engine::TextAlign>>,
    /// The letters that were typed in a look of their own.
    looks: Vec<Dressed>,
}

impl Typed {
    /// `text` with `selection` and the rows' `aligns`: the one way a box builds its value.
    pub(crate) fn of(text: String, selection: Option<TextSelection>, aligns: Vec<Option<halopdf_engine::TextAlign>>) -> Self {
        Typed { text, selection, aligns, looks: Vec::new() }
    }
}

/// A run of typing or deleting that is one undo step so far.
#[derive(Clone, Debug)]
struct OpenRun {
    kind: EditKind,
    id: GestureId,
    from: Typed,
}

/// As many texts as the box's alignment memory keeps, as many as its history does.
const ALIGN_MEMORY: usize = 100;

/// One open text box's Undo and Redo, over [`EditHistory`]. A run of typing, or of deleting, is one
/// step; a paste or a composition's commit is one step by itself. The rows' alignments by text are
/// kept beside it, since a step puts text back and its alignments must come with it. The history
/// lives as long as the box's session and starts from the text the page has: nothing of another
/// paragraph, nor of the text before a format, can come back.
#[derive(Clone, Debug)]
pub(crate) struct TypingHistory {
    history: EditHistory<Typed>,
    /// The box as of its last record, the `before` of the next one.
    current: Typed,
    /// The text before the first provisional IME composition update.
    composition_before: Option<Typed>,
    run: Option<OpenRun>,
    next_gesture: GestureId,
    /// Each text the box has shown through its own typing, with its rows' alignments then, oldest
    /// first. A picked alignment makes them stale ([`Self::pick_align`]).
    seen: Vec<(String, Vec<Option<halopdf_engine::TextAlign>>)>,
}

impl TypingHistory {
    /// A history that starts at `text`.
    pub(crate) fn new(text: Typed) -> Self {
        TypingHistory {
            history: EditHistory::new(&text),
            current: text,
            composition_before: None,
            run: None,
            next_gesture: GestureId::new(0),
            seen: Vec::new(),
        }
    }

    /// The box went to `now` through an edit of `kind`. Its aligns are already followed to the new
    /// text ([`halopdf_engine::paragraph_align::remap_at`]).
    pub(crate) fn record(&mut self, kind: EditKind, now: Typed) {
        let before = std::mem::replace(&mut self.current, now.clone());
        self.remember(&before.text, &before.aligns);
        self.remember(&now.text, &now.aligns);
        match kind {
            EditKind::Typed | EditKind::Deleted => {
                self.composition_before = None;
                if self.run.as_ref().is_none_or(|run| run.kind != kind) {
                    self.end_run(&before);
                    let id = self.next_gesture;
                    self.next_gesture = id.next();
                    // The step's name is never shown: a box's history has no menu.
                    self.history.record(&EditEvent::begin(id, Mixed::Same(before.clone()), Arc::from(""), None));
                    self.run = Some(OpenRun { kind, id, from: before });
                }
            }
            // The marked text of a composition is in the box but no step: its commit is the one.
            EditKind::Composing => {
                self.end_run(&before);
                self.composition_before.get_or_insert(before);
            }
            _ => {
                self.end_run(&before);
                let before = if kind == EditKind::Committed {
                    self.composition_before.take().unwrap_or(before)
                } else {
                    self.composition_before = None;
                    before
                };
                self.history.record(&EditEvent::set(Mixed::Same(before), now, Arc::from(""), None));
            }
        }
    }

    /// Steps `now` back or forward. False when there is nowhere to go. The rows' alignments follow:
    /// a text the box showed gets back the alignments it had then, so Undo bringing back a deleted row
    /// brings back its alignment; a new text follows the edit.
    pub(crate) fn step(&mut self, now: &mut Typed, step: Step) -> bool {
        let last = self.current.clone();
        self.end_run(&last);
        let before = now.clone();
        if !self.history.step(now, step) {
            return false;
        }
        self.follow_rows(&before, now);
        self.current = now.clone();
        self.composition_before = None;
        true
    }

    /// An alignment was picked: the alignments of the texts the box showed are stale, and a step
    /// follows the edit on the current ones instead, so Undo never takes back the pick.
    #[cfg(test)]
    pub(crate) fn pick_align(&mut self) {
        self.seen.clear();
    }

    /// Whether an Undo would change the box.
    #[cfg(test)]
    pub(crate) fn can_undo(&self) -> bool {
        self.run.is_some() || self.history.can_undo()
    }

    /// A format was applied: the page has `now`, and the box starts again from it, so a Redo cannot put
    /// back typing that was undone before the format.
    pub(crate) fn restart(&mut self, now: Typed) {
        self.history = EditHistory::new(&now);
        self.current = now;
        self.composition_before = None;
        self.run = None;
        self.seen.clear();
    }

    /// What came after `then` can't stay, and no Undo brings it back.
    fn take_back(&mut self, then: Typed) {
        // A run goes on from there. Anything else is a step of its own by now.
        if self.run.is_none() {
            self.history.step(&mut then.clone(), Step::Undo);
        }
        self.current = then;
        self.composition_before = None;
    }

    /// Whether a Redo would change the box.
    pub(crate) fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// Closes the open run as one step ending at `last`.
    fn end_run(&mut self, last: &Typed) {
        if let Some(run) = self.run.take() {
            self.history.record(&EditEvent::commit(run.id, Mixed::Same(run.from), last.clone()));
        }
    }

    fn remember(&mut self, text: &str, aligns: &[Option<halopdf_engine::TextAlign>]) {
        self.seen.retain(|(seen, _)| seen != text);
        self.seen.push((text.to_owned(), aligns.to_vec()));
        if self.seen.len() > ALIGN_MEMORY {
            self.seen.remove(0);
        }
    }

    /// `now` is what a step left of the box that was `before`: its aligns come from the memory of its
    /// text, else follow the edit with the caret saying which of two same rows changed.
    fn follow_rows(&mut self, before: &Typed, now: &mut Typed) {
        self.remember(&before.text, &before.aligns);
        let caret = now.selection.map(|s| byte_of(&now.text, s.caret));
        let restored = self.seen.iter().rev().find(|(text, _)| *text == now.text);
        now.aligns = match restored {
            Some((_, was)) => was.clone(),
            None => halopdf_engine::paragraph_align::remap_at(&before.text, &now.text, &before.aligns, caret),
        };
        let aligns = now.aligns.clone();
        self.remember(&now.text, &aligns);
    }
}

/// A paragraph being edited.
#[derive(Clone, Debug)]
pub struct LineEditor {
    /// The session's selection in chars of `text`; an empty one is the caret.
    pub selection: Option<TextSelection>,
    /// The font of the page that was picked, by resource name.
    pub font_resource: Option<String>,
    /// The font file that was picked.
    font_file: Option<Arc<Vec<u8>>>,
    /// What the font that was picked is called.
    font_name: Option<String>,
    pub page: usize,
    pub block: usize,
    pub text: String,
    original: String,
    /// Where it is on screen, in the coordinates of its own that `slant` gives.
    rect: Rect,
    /// How it runs on screen.
    slant: Slant,
    /// The original PDF rectangle, in user space as `turn` turns it. It is converted again each frame so the editor
    /// stays attached while the page is zoomed, scrolled, or rotated.
    source_rect: [f32; 4],
    /// How the page is turned for the paragraph to run level.
    turn: TextTurn,
    multiline: bool,
    /// The paragraph and the lines of its page, on the page turned by `turn`.
    source: Option<(halopdf_engine::TextBlock, Arc<Vec<halopdf_engine::TextLine>>)>,
    /// The draft extends outside the source container; its frame follows the live draft bounds.
    pub overflow: bool,
    /// The initial source container width in screen pixels.
    max_width: f32,
    /// Current screen-space size. Recomputed from the current page transform before painting.
    size: f32,
    /// Take the keyboard focus on the next frame.
    pub focus: bool,
    /// The Format text panel's values, and what the paragraph had (to send only changes).
    pub look: halopdf_engine::AddedText,
    look0: halopdf_engine::AddedText,
    /// A standard family was picked from the font list. The family guessed from a PDF font name
    /// (Calibri reads as Helvetica) can be the one picked, so comparing `look` with `look0` alone
    /// would miss the choice.
    family_chosen: bool,
    /// Where the page has text that changes of the format, which are on the page at once, made the paragraph run over.
    ran_over: Vec<[f64; 4]>,
    /// What those changes did to what is below it.
    crowded: Crowded,
    size_chosen: bool,
    color_chosen: bool,
    /// Letters of several sizes each take the next one up, or down.
    size_step: Option<bool>,
    /// Underline, strikethrough, line spacing (× size; 0 = the paragraph's own), paragraph spacing (pt),
    /// character spacing (pt) and horizontal scale (%), and what they were.
    pub extras: Extras,
    extras0: Extras,
    /// How the paragraph is set on its page, and what there is of it to set.
    pub(crate) form: halopdf_engine::ParagraphForm,
    /// What was picked at the caret, for the letters typed next.
    typing: Option<Typing>,
    /// The letters typed in a look of their own that aren't on the page yet.
    typed: Vec<Dressed>,
    /// The box's own Undo and Redo, which starts from the text the page has.
    pub(crate) history: TypingHistory,
    /// The word that two clicks selected, while the button is down: a drag goes on by words.
    by_word: Option<Range<usize>>,
    /// Applied, it moves what is below it down by as much as it got longer.
    make_room: bool,
    /// Where the card with that offer is on screen. A press there doesn't leave the text.
    offer: Option<Rect>,
    /// Typed over a scan that can't be redrawn, it would hide no other text.
    alone: bool,
}

/// Two editors are equal when they hold the same paragraph in the same state: the history is a
/// record of how it got there, not part of what it is.
impl PartialEq for LineEditor {
    fn eq(&self, other: &Self) -> bool {
        self.selection == other.selection
            && self.font_resource == other.font_resource
            && self.font_file == other.font_file
            && self.page == other.page
            && self.block == other.block
            && self.text == other.text
            && self.original == other.original
            && (self.rect, self.slant) == (other.rect, other.slant)
            && self.source_rect == other.source_rect
            && self.multiline == other.multiline
            && self.source == other.source
            && self.overflow == other.overflow
            && self.max_width == other.max_width
            && self.size == other.size
            && self.focus == other.focus
            && self.look == other.look
            && self.look0 == other.look0
            && self.family_chosen == other.family_chosen
            && self.size_chosen == other.size_chosen
            && self.color_chosen == other.color_chosen
            && self.size_step == other.size_step
            && self.extras == other.extras
            && self.extras0 == other.extras0
            && self.form == other.form
            && self.typing == other.typing
            && self.typed == other.typed
    }
}

/// What changes of a paragraph's format, which are on the page at once, did to what stands below it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Crowded {
    /// How much longer they made the paragraph, without moving anything down.
    grown: halopdf_engine::Grown,
    /// It lies over text, or over a picture, a rule or a fill, since.
    text: bool,
    drawing: bool,
    /// A part of it is past the edge of the page since.
    off_page: bool,
}

impl Crowded {
    /// Whether it is in the way of anything.
    fn reaches_out(&self) -> bool {
        /// Longer by less it isn't, in points.
        const LEAST: f64 = 1.0;
        self.grown.lower > LEAST || self.grown.over_above && self.grown.higher > LEAST
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extras {
    pub underline: bool,
    pub strike: bool,
    pub line_spacing: f64,
    /// Space between paragraphs in points (a line break in the box starts one); 0 = unset (a
    /// new paragraph gets half the size; rows the page had keep their space).
    pub paragraph_spacing: f64,
    pub char_spacing: f64,
    pub scale: f64,
}

impl Default for Extras {
    fn default() -> Self {
        Extras { underline: false, strike: false, line_spacing: 0.0, paragraph_spacing: 0.0, char_spacing: 0.0, scale: 100.0 }
    }
}

impl LineEditor {
    /// Paragraph `l`, which is `block` of `page` and set as `form` says, as it opens. `lines` are the page's, and `level` is the
    /// paragraph on its page turned for it, when it doesn't run level.
    pub(crate) fn of(
        (page, block): (usize, usize),
        l: &halopdf_engine::TextBlock,
        lines: Arc<Vec<halopdf_engine::TextLine>>,
        level: Option<LevelText>,
        form: halopdf_engine::ParagraphForm,
    ) -> Self {
        let (text, look) = (l.editor_text.clone(), look_of(l));
        let Lies { turn, rect, source } = Lies::of(l, lines, level);
        let mut ed = LineEditor {
            selection: None,
            font_resource: None,
            font_file: None,
            font_name: None,
            page,
            block,
            history: TypingHistory::new(Typed::of(text.clone(), None, look.aligns.clone())),
            text: text.clone(),
            original: text,
            rect: Rect::ZERO,
            slant: Slant::default(),
            source_rect: rect.map(|v| v as f32),
            turn,
            multiline: l.rows.len() > 1,
            source: Some(source),
            overflow: false,
            max_width: 0.0,
            size: l.size as f32,
            focus: true,
            look: look.clone(),
            look0: look,
            family_chosen: false,
            ran_over: Vec::new(),
            crowded: Crowded::default(),
            size_chosen: false,
            color_chosen: false,
            size_step: None,
            extras: Extras::default(),
            extras0: Extras::default(),
            form: Default::default(),
            typing: None,
            typed: Vec::new(),
            by_word: None,
            make_room: false,
            offer: None,
            alone: !l.invisible,
        };
        ed.set_as(form);
        ed
    }

    /// What Format text's font list shows: the chosen page font, a standard family picked
    /// instead, or the paragraph's own font (its `/BaseFont` without the subset tag).
    pub(crate) fn font_shown(&self, sources: &[(String, String)]) -> String {
        if let Some(face) = self.font_resource.as_ref().and_then(|r| sources.iter().find(|(res, _)| res == r)).map(|(_, face)| face) {
            return face.clone();
        }
        if self.look.family != self.look0.family || self.family_chosen {
            return self.look.family.label().to_string();
        }
        let base = self.source.as_ref().map(|(block, _)| block.base_font.as_str()).unwrap_or_default();
        // "ABCDEF+Calibri" is a subset of Calibri.
        let name = halopdf_engine::strip_subset_tag(base);
        if name.is_empty() { tl!("Keep source fonts").to_string() } else { name.to_string() }
    }

    /// A font file picked from the font list or loaded, called `name`, for the letters it has.
    pub(crate) fn choose_font_file(&mut self, bytes: Arc<Vec<u8>>, name: &str) {
        self.keep_source_font();
        self.font_file = Some(bytes);
        self.font_name = Some(name.to_owned());
    }

    /// A font of the page picked by its resource name, called `name`.
    pub(crate) fn choose_page_font(&mut self, resource: String, name: Option<String>) {
        self.font_resource = Some(resource);
        self.font_name = name;
    }

    /// Whether the letters to change have one that the font file `bytes` has.
    pub(crate) fn takes_any_of(&self, bytes: &[u8]) -> bool {
        let letters = self.text.get(self.changed_letters().unwrap_or(0..self.text.len())).unwrap_or_default();
        let mut seen = std::collections::HashSet::new();
        letters.chars().filter(|c| !c.is_whitespace() && seen.insert(*c)).any(|c| halopdf_fonts::embedding::covers(bytes, c.encode_utf8(&mut [0; 4])))
    }

    /// Back to the paragraph's own font: no page font chosen and the family it started with.
    pub(crate) fn keep_source_font(&mut self) {
        self.font_resource = None;
        self.font_file = None;
        self.font_name = None;
        self.look.family = self.look0.family;
        self.family_chosen = false;
    }

    /// A standard family picked from the font list, replacing the paragraph's font even when it
    /// is the family the paragraph's font name reads as.
    pub(crate) fn choose_family(&mut self, family: halopdf_engine::FontFamily) {
        self.font_resource = None;
        self.look.family = family;
        self.family_chosen = true;
    }

    pub(crate) fn has_changes(&self) -> bool {
        self.changes_with(&self.text)
    }

    /// Whether anything typed is in it.
    pub fn has_typing(&self) -> bool {
        self.text != self.original
    }

    /// Whether the paragraph with `text` in it differs from what was opened.
    fn changes_with(&self, text: &str) -> bool {
        text != self.original
            || self.look != self.look0
            || self.extras != self.extras0
            || self.family_chosen
            || self.size_chosen
            || self.color_chosen
            || self.size_step.is_some()
            || !self.typed.is_empty()
    }

    /// Whether `text`, laid out as it is set now, is what the page has.
    fn is_as_on_page(&self, text: &str) -> bool {
        text == self.original && self.look == self.look0 && self.extras == self.extras0 && self.typed.is_empty()
    }

    /// Extra width permitted by the editor. Source containers now remain fixed.
    pub fn growth(&self) -> Option<f32> {
        (self.max_width > self.rect.width()).then_some(self.max_width)
    }

    /// Whether the edited text differs from the original (unsaved changes).
    pub fn has_unsaved_text(&self) -> bool {
        self.text != self.original || !self.typed.is_empty()
    }

    /// The box as its history sees it.
    pub(crate) fn typed(&self) -> Typed {
        Typed { looks: self.typed.clone(), ..Typed::of(self.text.clone(), self.selection, self.look.aligns.clone()) }
    }

    /// Finds out from `doc` whether it may be typed over its scan, when it is on one.
    pub(crate) fn on(mut self, doc: &halopdf_engine::Document) -> Self {
        self.alone = !self.over_scan()
            || match (&self.source, doc.info.pages.get(self.page)) {
                (Some((own, lines)), Some(info)) if self.turn.is_none() => halopdf_engine::hides_only_itself(info, own, lines),
                _ => doc.may_be_typed_over(self.page, self.block),
            };
        self
    }

    /// Whether it is text of a scan whose format can't be changed: that would hide other text.
    pub(crate) fn format_stays(&self) -> bool {
        self.over_scan() && !self.alone
    }

    /// What was typed since `then` can't stay.
    fn take_back(&mut self, then: Typed) {
        self.history.take_back(then.clone());
        (self.text, self.look.aligns, self.typed, self.selection) = (then.text, then.aligns, then.looks, then.selection);
        self.caret_moved();
    }

    /// Nothing that was typed can stay.
    fn take_back_all(&mut self) {
        let end = self.original.chars().count();
        let at = self.selection.map_or(end, |s| s.range().start.min(end));
        self.take_back(Typed::of(self.original.clone(), Some(TextSelection::caret_at(at)), self.look0.aligns.clone()));
    }

    /// The box's own Undo, or Redo. Whether there was a step to take.
    pub(crate) fn step_typing(&mut self, step: Step) -> bool {
        let mut now = self.typed();
        if !self.history.step(&mut now, step) {
            return false;
        }
        // A selection of the text before means other letters now; the editor sets a caret.
        (self.text, self.look.aligns, self.typed, self.selection) = (now.text, now.aligns, now.looks, None);
        self.caret_moved();
        true
    }

    /// The formatting the panel changed.
    pub fn style(&self) -> halopdf_engine::BlockStyle {
        let (l, o) = (&self.look, &self.look0);
        // A font of the page or of a file: what it has no letters for stays readable. The bundled Thai face is chosen by name.
        let page_font = self.font_resource.as_ref().filter(|name| !name.starts_with("builtin:"));
        let font = self.font_file.clone().map(FontSource::File).or_else(|| page_font.cloned().map(FontSource::Page));
        let mut style = halopdf_engine::BlockStyle {
            resource: self.font_resource.clone().filter(|_| page_font.is_none()),
            family: (l.family != o.family || self.family_chosen).then_some((l.family, l.bold, l.italic)),
            size: (self.size_chosen || l.size != o.size).then_some(l.size),
            color: (self.color_chosen || l.color != o.color).then_some(l.color),
            // The whole paragraph's alignment when it was picked, or when the rows' own were
            // dropped for it (the rows are where those put them, so leaving it out keeps them there).
            align: (l.align != o.align || l.aligns.is_empty() && !o.aligns.is_empty()).then_some(l.align),
            underline: (self.extras.underline != self.extras0.underline).then_some(self.extras.underline),
            strike: (self.extras.strike != self.extras0.strike).then_some(self.extras.strike),
            line_spacing: (self.extras.line_spacing != self.extras0.line_spacing && self.extras.line_spacing > 0.0)
                .then_some(self.extras.line_spacing),
            paragraph_spacing: (self.extras.paragraph_spacing != self.extras0.paragraph_spacing).then_some(self.extras.paragraph_spacing),
            char_spacing: (self.extras.char_spacing != self.extras0.char_spacing).then_some(self.extras.char_spacing),
            scale: (self.extras.scale != self.extras0.scale).then_some(self.extras.scale),
            ..Default::default()
        };
        // Bold and italic of the font the letters are in; a family that was picked says them itself.
        if style.family.is_none() {
            (style.bold, style.italic) = ((l.bold != o.bold).then_some(l.bold), (l.italic != o.italic).then_some(l.italic));
        }
        // Rows aligned on their own, sent with every rewrite of the paragraph while it is open
        // (a colour or size change too): nothing in the page records them, so a rewrite without
        // them would undo them. Alone, they are sent only when they changed.
        if l.aligns != o.aligns || self.text != self.original || style != halopdf_engine::BlockStyle::default() {
            style.aligns = l.aligns.clone();
        }
        let letters = style.family.is_some()
            || style.bold.is_some()
            || style.italic.is_some()
            || style.resource.is_some()
            || style.size.is_some()
            || style.color.is_some()
            || style.underline.is_some()
            || style.strike.is_some()
            || style.char_spacing.is_some()
            || style.scale.is_some()
            || font.is_some();
        // A font is given to a range of letters, though that is all of them.
        let changed = self.changed_letters().or_else(|| font.is_some().then_some(0..self.text.len()));
        if let Some(range) = changed.filter(|_| letters) {
            (style.family, style.bold, style.italic) = (None, None, None);
            let range = halopdf_engine::RangeStyle {
                range,
                family: None,
                bold: (l.bold != o.bold).then_some(l.bold),
                italic: (l.italic != o.italic).then_some(l.italic),
                resource: style.resource.take(),
                size: style.size.take(),
                color: style.color.take(),
                underline: style.underline.take(),
                strike: style.strike.take(),
                char_spacing: style.char_spacing.take(),
                scale: style.scale.take(),
                fonts: font.map(LetterFonts::all).unwrap_or_default(),
                ..Default::default()
            };
            let family = (l.family != o.family || self.family_chosen).then_some(l.family);
            style.ranges = match family {
                Some(family) => self.in_family(range, family),
                None => vec![range],
            };
        }
        if let Some(up) = self.size_step {
            style.ranges = self.stepped(up);
        }
        style.ranges = typing::laid_over(&self.typed, style.ranges);
        (style.room, style.owed) = (self.make_room, if self.make_room { self.crowded.grown.lower } else { 0.0 });
        style
    }

    /// The edit that gives the paragraph what was picked for it.
    pub(crate) fn format_edit(&self) -> Edit {
        Edit::EditTextBlock { page: self.page, block: self.block, text: self.text.clone(), style: self.style() }
    }

    /// The paragraph with [`Self::format_edit`].
    pub(crate) fn with_its_edit(self) -> (Self, Edit) {
        let edit = self.format_edit();
        (self, edit)
    }

    /// A picked colour is the text's even where it is the one shown for a selection of several.
    pub(crate) fn choose_color(&mut self, rgb: [f64; 3]) {
        self.look.set_color(rgb);
        self.color_chosen = true;
    }

    /// Gives letters of several sizes the next size up or down each. Whether that changes any.
    pub(crate) fn step_sizes(&mut self, up: bool) -> bool {
        self.size_step = (!self.stepped(up).is_empty()).then_some(up);
        self.size_step.is_some()
    }

    /// The runs the letters to change are in, each with the next size up or down from its own.
    fn stepped(&self, up: bool) -> Vec<halopdf_engine::RangeStyle> {
        let (Some((block, lines)), Some(changed)) = (&self.source, self.changed_letters()) else { return Vec::new() };
        let runs = block.edited_spans(&self.text).into_iter().filter_map(|(span, line)| {
            let range = span.start.max(changed.start)..span.end.min(changed.end);
            let size = crate::format_text_ui::next_size(lines.get(line)?.size, up)?;
            (range.start < range.end).then(|| halopdf_engine::RangeStyle { range, size: Some(size), ..Default::default() })
        });
        runs.collect()
    }

    /// An explicit size commit also normalizes a mixed selection to the displayed value.
    pub(crate) fn choose_size(&mut self, size: f64) {
        self.look.size = size;
        self.size_chosen = true;
    }

    /// After applying formatting: the paragraph now has it. The selection stays, so the next
    /// format or keystroke acts on the same characters, which [`Self::take_up`] finds again.
    pub fn applied(&mut self) {
        self.forget_picks();
        self.typed.clear();
        self.look0 = self.look.clone();
        self.extras0 = self.extras;
        self.original = self.text.clone();
        // The page now has this text: the box's history restarts, even when the format left the
        // text as it was, so a Redo from before can't put undone typing back on top of it.
        self.history.restart(self.typed());
        self.focus = true;
    }

    /// Nothing is picked for its letters any more.
    fn forget_picks(&mut self) {
        (self.size_chosen, self.color_chosen, self.family_chosen) = (false, false, false);
        (self.size_step, self.font_resource, self.font_file, self.font_name) = (None, None, None, None);
    }

    /// Takes `form` for how the paragraph is set on its page.
    pub(crate) fn set_as(&mut self, form: halopdf_engine::ParagraphForm) {
        self.form = form;
        if let Some(align) = form.align {
            (self.look.align, self.look0.align) = (align, align);
        }
    }

    /// Whether all of the text is one paragraph.
    pub(crate) fn is_one_paragraph(&self) -> bool {
        self.source.as_ref().is_none_or(|(block, _)| block.paragraph_in(&self.text, 0).len() == self.text.len())
    }

    /// Whether the selection is in some only of the paragraphs that are edited together here, and these can be aligned alone.
    /// Text on a scan can't, nor text that is turned.
    pub(crate) fn aligns_alone(&self) -> bool {
        let touched = || {
            let (block, _) = self.source.as_ref().filter(|(block, _)| !block.invisible && block.rotation.abs() < 0.5)?;
            let picked = selected_bytes(&self.text, &self.selection.filter(|s| !s.is_empty())?);
            let last = self.text.get(picked.clone())?.char_indices().next_back()?.0 + picked.start;
            Some(block.paragraph_in(&self.text, picked.start).start..block.paragraph_in(&self.text, last).end)
        };
        touched().is_some_and(|touched| touched != (0..self.text.len()))
    }

    /// A change of its format is on the page, which has the paragraph as `now` tells.
    pub(crate) fn grew(&mut self, now: &halopdf_engine::TextEditLayout) {
        let Crowded { grown, text, drawing, off_page } = &mut self.crowded;
        (grown.lower, grown.higher) = (grown.lower + now.lower(), grown.higher + now.higher());
        grown.over_above |= now.over_above;
        (*text, *drawing) = (*text || now.over_text || !self.ran_over.is_empty(), *drawing || now.over_drawing);
        *off_page = now.off_page && (*off_page || !now.was_off_page);
        if !self.crowded.reaches_out() {
            self.crowded = Crowded { grown: halopdf_engine::Grown { over_above: false, ..self.crowded.grown }, ..Crowded::default() };
        }
    }

    /// How much longer changes of its format made it without room for that.
    pub(crate) fn grown(&self) -> halopdf_engine::Grown {
        self.crowded.grown
    }

    /// Whether changes of its format made it run over what is below: over text, and over anything drawn.
    pub(crate) fn runs_over(&self) -> (bool, bool) {
        (self.crowded.text, self.crowded.drawing)
    }

    /// Whether changes of its format put a part of it past the edge of the page.
    pub(crate) fn is_off_page(&self) -> bool {
        self.crowded.off_page
    }

    /// Whether the open paragraph, whose box ends at `bottom` on screen, lies over text, or else over anything drawn: as its draft
    /// does, `draft`, or as changes of its format left it. What is typed since tells for itself.
    fn lies_over(&self, draft: (bool, bool), bottom: f32) -> (bool, bool) {
        let text = draft.0 || self.crowded.text && !self.has_unsaved_text();
        (text, !text && (draft.1 || self.crowded.drawing && bottom > self.rect.bottom() - 1.0))
    }

    /// What is below has gone down.
    pub(crate) fn has_room(&mut self) {
        self.crowded = Crowded::default();
        self.ran_over.clear();
    }

    /// Where it is on screen, with its page there by `xf`.
    pub(crate) fn frame(&self, xf: &PageXform, info: &DocInfo) -> TextFrame {
        xf.turned_frame(info, self.page, self.turn, self.source_rect.map(f64::from))
    }

    /// Whether what is below it can make room for it: it runs level, and its page isn't shown turned.
    pub(crate) fn has_a_below(&self, info: &DocInfo) -> bool {
        self.turn.is_none() && info.pages.get(self.page).is_some_and(|page| page.rotation % 360 == 0)
    }

    /// How many letters of the page come before this paragraph's, of the page's `blocks`.
    pub(crate) fn letters_ahead(&self, blocks: &[halopdf_engine::TextBlock]) -> usize {
        blocks.iter().take(self.block).map(|block| letter_count(&block.editor_text)).sum()
    }

    /// Takes the paragraph up as the page of `doc` has it after a change of its format, with the same letters selected: one of
    /// `blocks`, all of the page's, as `lines` are. `ahead` is [`Self::letters_ahead`] from before the change. Whether the page
    /// has it.
    pub(crate) fn take_up(
        &mut self,
        doc: &halopdf_engine::Document,
        (blocks, lines): (&[halopdf_engine::TextBlock], Arc<Vec<halopdf_engine::TextLine>>),
        ahead: usize,
    ) -> bool {
        let before = self.text.clone();
        let found = found_again(blocks, ahead, &before, self.selection);
        let at = found.map_or(self.block, |(at, _)| at);
        let Some(block) = blocks.get(at) else { return false };
        let Lies { turn, rect, source: (block, lines) } = Lies::of(block, lines, doc.level_text(self.page, at));
        // What it lay over when it was opened is as the page was made.
        let given = self.source.as_ref().map_or_else(Vec::new, |(block, lines)| block.lies_over(lines));
        let ran_over = std::mem::take(&mut self.ran_over);
        self.ran_over = block.lies_over(&lines);
        self.ran_over.retain(|now| ran_over.iter().any(|r| same_place(r, now)) || !given.iter().any(|r| same_place(r, now)));
        self.block = at;
        (self.source_rect, self.turn) = (rect.map(|v| v as f32), turn);
        self.multiline = block.rows.len() > 1;
        self.text = block.editor_text.clone();
        self.source = Some((block, lines));
        if self.text != before {
            let caret = self.selection.map(|_| TextSelection::caret_at(self.text.chars().count()));
            self.selection = found.and_then(|(_, selection)| selection).or(caret);
        }
        for look in [&mut self.look, &mut self.look0] {
            look.aligns = halopdf_engine::paragraph_align::remap(&before, &self.text, &look.aligns);
        }
        self.original = self.text.clone();
        self.history.restart(self.typed());
        true
    }

    /// How the selected letters are set, or at a caret what a letter typed there gets, with the name of their font as the
    /// font box shows it and the standard family it is most like. A value that differs among them is `None`.
    pub(crate) fn letters(&self, sources: &[(String, String)]) -> (TextFormat, Option<String>, Option<halopdf_engine::FontFamily>) {
        let look = &self.look;
        let Some((block, lines)) = &self.source else {
            let text = TextFormat {
                font: None,
                size: Some(look.size),
                color: Some(look.color),
                bold: Some(look.bold),
                italic: Some(look.italic),
                underline: Some(self.extras.underline),
                strike: Some(self.extras.strike),
                char_spacing: Some(self.extras.char_spacing),
                scale: Some(self.extras.scale),
            };
            return (text, Some(self.font_shown(sources)), Some(look.family));
        };
        let picked = self.font_resource.is_some() || look.family != self.look0.family || self.family_chosen;
        // How a stretch that was typed in one look is set.
        let of = |range: Range<usize>, own: Option<&Look>| {
            let text = block.format_of(lines, &self.text, range);
            let line = text.font.as_ref().and_then(|(font, _)| block.lines.iter().filter_map(|i| lines.get(*i)).find(|line| line.font == *font));
            let family = line.map(|line| look_of_line(line).family);
            let font = line.zip(family).zip(text.font.as_ref()).map(|((line, family), (_, name))| {
                if picked { self.font_shown(sources) } else { crate::format_text_ui::format::font_name(line, name, sources, family) }
            });
            match own {
                Some(own) => (own.over(text), own.font.clone().or(font), own.family().or(family)),
                None => (text, font, family),
            }
        };
        let end = self.text.len();
        let range = self.selection.map_or(end..end, |s| selected_bytes(&self.text, &s));
        if range.is_empty() {
            let typed = self.look_at(&range).cloned().unwrap_or_default();
            return of(range, Some(&self.typing().map_or(typed.clone(), |typing| typed.with(&typing.look))));
        }
        let inked = |range: &Range<usize>| self.text.get(range.clone()).is_some_and(|text| !text.trim().is_empty());
        let mut parts = self.parts(&range);
        if parts.iter().any(|(range, _)| inked(range)) {
            parts.retain(|(range, _)| inked(range));
        }
        let all = parts.into_iter().map(|(range, own)| of(range, own));
        all.reduce(|a, b| (shared(a.0, b.0), a.1.filter(|font| b.1.as_ref() == Some(font)), a.2.filter(|family| b.2 == Some(*family))))
            .unwrap_or_default()
    }

    /// Takes `format` for what the selected text has, so that a pick is told by how it differs. What the letters don't share
    /// counts as off, and as the paragraph's own size and colour.
    pub(crate) fn sync(&mut self, format: &Format) {
        let text = &format.text;
        let size = text.size.unwrap_or(if self.look.size > 0.0 { self.look.size } else { 12.0 });
        let family = format.family.unwrap_or(self.look.family);
        let color = text.color.unwrap_or(self.look.color);
        for look in [&mut self.look, &mut self.look0] {
            (look.size, look.family, look.color) = (size, family, color);
            (look.bold, look.italic) = (text.bold.unwrap_or(false), text.italic.unwrap_or(false));
        }
        for extras in [&mut self.extras, &mut self.extras0] {
            (extras.underline, extras.strike) = (text.underline.unwrap_or(false), text.strike.unwrap_or(false));
            (extras.char_spacing, extras.scale) = (text.char_spacing.unwrap_or(SEVERAL), text.scale.unwrap_or(SEVERAL));
        }
    }

    /// Whether the paragraph, which reaches as far as `draft`, still lies over text that changes of its format made it run over.
    fn is_over_text(&self, draft: Option<[f64; 4]>) -> bool {
        let Some([left, bottom, right, top]) = draft else { return false };
        self.ran_over.iter().any(|r| {
            let height = top.min(r[3]) - bottom.max(r[1]);
            right.min(r[2]) - left.max(r[0]) > 1.0 && height > (r[3] - r[1]) * 0.35
        })
    }

    /// The bytes a change of the letters is for: the selected ones, or all of them at a caret. `None` leaves it to the
    /// paragraph as a whole, which is set in one style, or can only be changed as a whole.
    fn changed_letters(&self) -> Option<Range<usize>> {
        if let Some(selection) = self.selection.filter(|s| !s.is_empty()) {
            let range = selected_bytes(&self.text, &selection);
            return Some(range).filter(|range| !(self.only_as_a_whole() && *range == (0..self.text.len())));
        }
        let (block, lines) = self.source.as_ref()?;
        let mut runs = block.lines.iter().filter_map(|i| lines.get(*i));
        let first = runs.next()?;
        let mixed = runs.any(|l| (&l.font, l.size, l.color) != (&first.font, first.size, first.color));
        (mixed && !self.only_as_a_whole() && !block.invisible && !self.text.is_empty()).then_some(0..self.text.len())
    }

    /// Whether the letters can only be changed all at once: those of text that runs from right to left, and of slanted text that
    /// isn't the same paragraph once its page is turned for it.
    pub(crate) fn only_as_a_whole(&self) -> bool {
        let turned = self.source.as_ref().is_some_and(|(block, _)| block.rotation.abs() >= 0.5);
        turned || self.text.chars().any(|c| matches!(u32::from(c), 0x0590..=0x08FF | 0xFB1D..=0xFEFC))
    }

    /// `range` in a family that was picked, which leaves bold letters bold and italic ones italic.
    fn in_family(&self, range: halopdf_engine::RangeStyle, family: halopdf_engine::FontFamily) -> Vec<halopdf_engine::RangeStyle> {
        /// The engine takes 1024 ranges.
        const MOST: usize = 1000;
        let whole = |range: &halopdf_engine::RangeStyle| halopdf_engine::RangeStyle {
            family: Some((family, self.look.bold, self.look.italic)),
            bold: None,
            italic: None,
            ..range.clone()
        };
        let Some((block, lines)) = &self.source else { return vec![whole(&range)] };
        let mut out: Vec<halopdf_engine::RangeStyle> = Vec::new();
        for (span, line) in block.edited_spans(&self.text) {
            let (start, end) = (span.start.max(range.range.start), span.end.min(range.range.end));
            let Some(line) = lines.get(line).filter(|_| start < end) else { continue };
            let style = (family, range.bold.unwrap_or(line.bold), range.italic.unwrap_or(line.italic));
            match out.last_mut().filter(|last| last.range.end == start && last.family == Some(style)) {
                Some(last) => last.range.end = end,
                None => out.push(halopdf_engine::RangeStyle { range: start..end, family: Some(style), ..whole(&range) }),
            }
        }
        if out.is_empty() || out.len() > MOST { vec![whole(&range)] } else { out }
    }
}

/// What the spacing or the scale of letters is taken for that don't share one: no value that can be picked.
const SEVERAL: f64 = f64::MIN;

/// What the formats `a` and `b` share.
pub(crate) fn shared(a: TextFormat, b: TextFormat) -> TextFormat {
    fn same<T: PartialEq>(a: Option<T>, b: &Option<T>) -> Option<T> {
        a.filter(|a| b.as_ref() == Some(a))
    }
    TextFormat {
        font: same(a.font, &b.font),
        size: same(a.size, &b.size),
        color: same(a.color, &b.color),
        bold: same(a.bold, &b.bold),
        italic: same(a.italic, &b.italic),
        underline: same(a.underline, &b.underline),
        strike: same(a.strike, &b.strike),
        char_spacing: same(a.char_spacing, &b.char_spacing),
        scale: same(a.scale, &b.scale),
    }
}

/// Whether two boxes on the page are that of one piece of text, before and after a change elsewhere.
fn same_place(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.5)
}

fn look_of_line(l: &halopdf_engine::TextLine) -> halopdf_engine::AddedText {
    source_look(&l.base_font, l.size, l.color, l.bold, l.italic)
}

/// How a paragraph lies on its page, and the paragraph and its page's lines on the page turned for it.
struct Lies {
    turn: TextTurn,
    /// Its box there.
    rect: [f64; 4],
    source: (halopdf_engine::TextBlock, Arc<Vec<halopdf_engine::TextLine>>),
}

impl Lies {
    /// Of `block`, one of the page's `lines`, which is `level` on the page turned for it.
    fn of(block: &halopdf_engine::TextBlock, lines: Arc<Vec<halopdf_engine::TextLine>>, level: Option<LevelText>) -> Self {
        let turn = TextTurn::of(&block.frame);
        match level {
            Some(level) => Lies { turn, rect: level.block.rect, source: (level.block, Arc::new(level.lines)) },
            None if turn.is_none() => Lies { turn, rect: block.rect, source: (block.clone(), lines) },
            None => Lies { turn, rect: turn.level_rect(&block.frame), source: (block.clone(), lines) },
        }
    }
}

/// How far beyond a closed paragraph's box its frame is caught (screen pixels), along all of it: wide enough to catch without
/// aiming for the hairline (#2203). The hover that shows the width frame reaches as far.
const EDGE_REACH: f32 = 8.0;
/// How far outside an open paragraph's frame the pointer still means the frame (screen pixels):
/// the frame's Move cursor shows, and a press there takes hold of the box (`object_ui`).
pub(crate) const FRAME_REACH: f32 = 8.0;

/// The room between a paragraph's letters and its box (screen pixels).
const ROOM: f32 = 2.0;

/// The box of `block`, a paragraph of `page`, on screen, with a little room around its text.
pub(crate) fn paragraph_box(xf: &PageXform, info: &DocInfo, page: usize, block: &halopdf_engine::TextBlock) -> TextFrame {
    xf.block_frame(info, page, block).expand(ROOM)
}

/// The boxes of `blocks`, the paragraphs of `page`.
pub(crate) fn paragraph_boxes(xf: &PageXform, info: &DocInfo, page: usize, blocks: &[halopdf_engine::TextBlock]) -> Vec<TextFrame> {
    blocks.iter().map(|block| paragraph_box(xf, info, page, block)).collect()
}

/// The box of the paragraph `ed` on its page as a path, for an outline.
pub(crate) fn paragraph_outline(view: &CanvasView, xf: &PageXform, info: &DocInfo, ed: &LineEditor) -> BezPath {
    ed.frame(xf, info).expand(ROOM).path(view)
}

pub(crate) fn user_box(xf: &PageXform, info: &DocInfo, page: usize, r: Rect) -> [f64; 4] {
    let p = &info.pages[page];
    let (a, b) = (xf.screen_to_view(r.min), xf.screen_to_view(r.max));
    let (u, v) = (p.view_to_user(a.0, a.1), p.view_to_user(b.0, b.1));
    [u[0].min(v[0]) as f64, u[1].min(v[1]) as f64, u[0].max(v[0]) as f64, u[1].max(v[1]) as f64]
}

/// The paragraphs of `page` as the document has them now.
pub(crate) fn blocks_of(session: &PageSession, doc: &halopdf_engine::Document, page: usize) -> Vec<halopdf_engine::TextBlock> {
    match session.edit_lines.get(&page) {
        Some((generation, blocks)) if *generation == doc.edit_generation() => blocks.clone(),
        _ => doc.text_blocks(page),
    }
}

/// [`blocks_of`], kept for the next call while the document is unchanged.
fn page_blocks(session: &mut PageSession, doc: &halopdf_engine::Document, page: usize) -> Vec<halopdf_engine::TextBlock> {
    let blocks = blocks_of(session, doc, page);
    session.edit_lines.insert(page, (doc.edit_generation(), blocks.clone()));
    blocks
}

/// The words and runs of `page` as the document has them now, which its paragraphs count.
pub(crate) fn lines_of(session: &PageSession, doc: &halopdf_engine::Document, page: usize) -> Arc<Vec<halopdf_engine::TextLine>> {
    match session.source_lines.get(&page) {
        Some((generation, lines)) if *generation == doc.edit_generation() => Arc::clone(lines),
        _ => Arc::new(doc.text_lines(page)),
    }
}

/// [`lines_of`], kept for the next call while the document is unchanged.
fn page_lines(session: &mut PageSession, doc: &halopdf_engine::Document, page: usize) -> Arc<Vec<halopdf_engine::TextLine>> {
    let lines = lines_of(session, doc, page);
    session.source_lines.insert(page, (doc.edit_generation(), Arc::clone(&lines)));
    lines
}

/// A click on paragraph `block` of `page`.
pub(crate) fn open_by_click(
    session: &mut PageSession,
    doc: &halopdf_engine::Document,
    page: usize,
    block: usize,
    geo: PageGeometry<'_>,
) -> Option<Edit> {
    let blocks = page_blocks(session, doc, page);
    session.image_selection = None;
    // Text being typed is finished first; text that can't be drawn stays where it is being typed (#125).
    let mut finished = None;
    if session.content.draft.is_some() {
        if session.content.hold_blocked() {
            return None;
        }
        finished = session.content.finish_draft(doc.added());
        session.content.selected = None;
    }
    // A click that moves the editor to another paragraph applies the open one first, so its typed
    // text is not dropped with the switched-away editor (#2022). A click on the open box's own frame
    // keeps it open instead.
    if session.line_editor.as_ref().is_some_and(|e| e.has_changes()) {
        if session.line_editor.as_ref().is_some_and(|open| open.page == page && open.block == block) {
            return finished;
        }
        let applied = take_paragraph_edit(session);
        // The clicked box opens next frame, from the document with that edit applied.
        session.pending_text_open = blocks.get(block).map(|l| (page, halopdf_engine::BlockKey::of(l)));
        return applied.or(finished);
    }
    open_editor(session, doc, page, block, geo);
    finished
}

/// Open `block` on `page` in the inline editor. The box's geometry and source are read from the
/// document's current inventory.
fn open_editor(session: &mut PageSession, doc: &halopdf_engine::Document, page: usize, block: usize, geo: PageGeometry<'_>) {
    session.pending_text_open = None;
    (session.lying, session.open_reread) = (None, None);
    let blocks = page_blocks(session, doc, page);
    let (Some(l), Some(xf)) = (blocks.get(block), session.page_xform(page, geo)) else { return };
    if doc.info.pages.get(page).is_none() {
        return;
    }
    let source_lines = page_lines(session, doc, page);
    if let Some(lying) = Lying::of(&doc.info, page, &blocks, &source_lines, l, session.stacked.get(&page).copied()) {
        session.image_selection = None;
        session.line_editor = None;
        session.lying = Some(lying);
        return;
    }
    session.image_selection = None;
    // Where it is on screen is worked out each frame, as it is shown.
    let level = doc.level_text(page, block);
    let form = level.as_ref().and_then(|level| level.form).or_else(|| doc.paragraph_form(page, block)).unwrap_or_default();
    let mut ed = LineEditor::of((page, block), l, source_lines, level, form).on(doc);
    let TextFrame { rect: b, slant } = paragraph_box(&xf, &doc.info, page, l);
    // Screen pixels per point, from the box's width.
    let scale = (b.width() - 2.0 * ROOM) / (ed.source_rect[2] - ed.source_rect[0]).max(1.0);
    // How far the editor box may grow: a single-line paragraph's rewrite grows to the
    // page's right edge, a multi-line paragraph rewraps to its own width.
    let right = xf.rect.right().min(geo.viewport.right()) - 6.0;
    (ed.rect, ed.slant, ed.max_width) = (b, slant, if l.rows.len() == 1 { (right - b.left()).max(b.width()) } else { b.width() });
    ed.size = (l.size as f32 * scale).clamp(8.0, 72.0);
    session.line_editor = Some(ed);
}

/// A paragraph box's rect in document units.
fn doc_rect(view: &CanvasView, screen: Rect) -> DocRect {
    DocRect::from_points(view.to_doc(screen.min), view.to_doc(screen.max))
}

/// A rect in document units as a path, for the outline controls.
fn rect_path(rect: DocRect) -> BezPath {
    rect.to_path(0.1)
}

/// Edit text's paragraph controls on the pages of `body`: the faint outline of every closed
/// paragraph, the box being dragged, the width frame of the paragraph under the pointer, and the open
/// paragraph's editor. The press and the hover are the pass's part output's (`parts`): the press when
/// its owner is a paragraph, and the `(page, block)` of the paragraph under the pointer. Returns the
/// edit a rewrap or an applied paragraph gives.
// A paragraph's width-frame handles count as that paragraph for the hover, so the frame stays shown
// while the pointer crosses onto a handle and through its drag.
pub(crate) fn paragraph_controls(
    ui: &mut egui::Ui,
    body: &PageBody<'_>,
    session: &mut PageSession,
    doc: &halopdf_engine::Document,
    parts: &PagePartsOutput,
    geo: PageGeometry<'_>,
    tool: crate::QuickTool,
) -> Option<Edit> {
    let press = parts.press.as_ref().filter(|p| matches!(p.owner, Owner::Paragraph { .. }));
    let hovered = match parts.hovered {
        Some((Owner::Paragraph { block } | Owner::Frame { block, .. }, page)) => Some((page, block)),
        _ => None,
    };
    let mut edit = None;
    for placed in body.pages {
        let page = placed.page;
        let xf = geo.xform_of(placed);
        let blocks = page_blocks(session, doc, page);
        let boxes = paragraph_boxes(&xf, &doc.info, page, &blocks);
        let lines = page_lines(session, doc, page);
        open_waiting(session, doc, page, (&blocks, &boxes, &lines), geo);
        press::settle(session);
        outline_closed(ui, body, session, page, (&blocks, &boxes), xf.rect.intersect(geo.viewport));
        draw_move(ui, body, session, doc, (page, &blocks), (press, geo), tool);
        let held = blocks
            .iter()
            .enumerate()
            .find_map(|(block, _)| halopdf_ui::runtime::pointer::active_part(ui.ctx(), width_frame_id(ui, page, block)).map(|_| (page, block)));
        let framed = held
            .or(hovered)
            .filter(|(p, _)| *p == page)
            .and_then(|(_, block)| blocks.get(block).zip(boxes.get(block).copied()).map(|(l, b)| (block, l, b)))
            .filter(|(_, l, _)| Lying::of(&doc.info, page, &blocks, &lines, l, session.stacked.get(&page).copied()).is_none());
        // Over the letters a press is for them: the handles wait for the pointer at a side.
        let (pointer, pressing) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down() || i.pointer.primary_released()));
        // On the text of another paragraph that runs another way, as a row that a watermark ends beside, the press is for that
        // one. The hover can still be the watermark's, from the pass before, and its handles there would keep it.
        let meant = || pointer.and_then(|at| text_at(&xf, &doc.info, page, (&blocks, &boxes, &lines), at)).and_then(|meant| boxes.get(meant));
        let framed = framed.filter(|(_, _, b)| held.is_some() && pressing || !meant().is_some_and(|meant| meant.runs_otherwise(*b)));
        let framed = match framed {
            Some((_, _, b)) if !(held.is_some() && pressing) && !pointer.is_some_and(|at| press::at_side(b, at)) => {
                if session.line_editor.as_ref().is_none_or(|ed| ed.page != page) && !session.objects.holds(page) && !session.brush.on {
                    let line = [b.path(&body.view)];
                    let _ = SelectionOutline::solid(tl!("Edit text & images").to_string(), &line).show_at(ui, xf.rect.intersect(geo.viewport));
                }
                None
            }
            framed => framed,
        };
        let mut clicked = None;
        edit = edit.or_else(|| width_frame(ui, body, session, doc, page, framed, geo, &mut clicked));
        match clicked {
            // A click beside the first or the last letters is one on the text, not on its edge.
            // Text of a scan has no frame of its own to click on, and the box round it can end before its last letter does.
            Some((block, on)) if on || blocks.get(block).is_some_and(|block| block.invisible) => {
                edit = edit.or_else(|| open_by_click(session, doc, page, block, geo));
            }
            Some((block, _)) => crate::object_ui::select_box(session, doc, page, block),
            None => {}
        }
    }
    let edit = edit.or_else(|| editor_session(ui, body, session, doc, geo)).or_else(|| sideways::ask(ui, body, session, doc, geo));
    unread::note(ui, body, session, doc, geo);
    if session.brush.on && ui.rect_contains_pointer(body.rect) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    }
    edit
}

fn width_frame_id(ui: &egui::Ui, page: usize, block: usize) -> egui::Id {
    ui.make_persistent_id(("paragraph-width", page, block))
}

/// Opens the paragraph a switching click, or a click on grouped text, asked for once the document is
/// ready for it.
fn open_waiting(
    session: &mut PageSession,
    doc: &halopdf_engine::Document,
    page: usize,
    (blocks, boxes, lines): slant::PageText<'_>,
    geo: PageGeometry<'_>,
) {
    let open_here = session.line_editor.as_ref().is_some_and(|e| e.page == page);
    // Nor before a paragraph that waits for its scan has been applied.
    let gate = !session.objects.input_blocked() && session.finish_when_read == Finish::No;
    // A box a switching click asked for opens now, once the edit queued with that click has
    // applied and `blocks`/`boxes` are the document's new inventory (#2022).
    if gate
        && !open_here
        && let Some((open_page, key)) = session.pending_text_open.clone()
        && open_page == page
    {
        // The edit may have regrouped the page: open the paragraph that was clicked, wherever it
        // is now, and none if it was merged into another (#2516).
        match key.find(blocks, 0) {
            Some(block) => {
                open_editor(session, doc, page, block, geo);
                press_is_on(session, page, block);
            }
            None => session.pending_text_open = None,
        }
    }
    if gate
        && session.line_editor.is_none()
        && let Some(block) = sideways::read_again(session, page, blocks)
    {
        open_editor(session, doc, page, block, geo);
    }
    // A click on grouped text prepared the page: the paragraph now at the point clicked opens, and
    // none if the point is on the group's artwork. A preparation that failed left the page as it
    // was, where no paragraph is at that point. It is taken either way, once the queued
    // preparation has run; this control also runs in the pass that queued it.
    let open_here = session.line_editor.as_ref().is_some_and(|e| e.page == page);
    if session.pending_edit.is_none()
        && let Some((_, [x, y])) = session.grouped_text_click.take_if(|(p, _)| *p == page)
        && gate
        && !open_here
        && let Some(xf) = session.page_xform(page, geo)
        && let at = user_to_screen(&xf, &doc.info, page, x, y)
        && let Some(block) = text_at(&xf, &doc.info, page, (blocks, boxes, lines), at)
    {
        open_editor(session, doc, page, block, geo);
        press_is_on(session, page, block);
    }
}

/// The press that waited for its paragraph has it: `block` of `page`.
fn press_is_on(session: &mut PageSession, page: usize, block: usize) {
    if let Some(stroke) = session.stroke.as_mut().filter(|stroke| stroke.page == page) {
        stroke.block = block;
    }
}

/// Whether a paragraph may only be artwork that text recognition took for a letter or two. It could
/// be a page number as well, so it still opens; only its outline waits for the pointer.
pub(crate) fn maybe_artwork(block: &halopdf_engine::TextBlock) -> bool {
    block.invisible && block.text.chars().filter(|c| !c.is_whitespace()).count() <= 3
}

/// Which of `blocks`, whose boxes are `boxes`, have no outline while the pointer is elsewhere: text along a slant that lies over
/// other text or is there several times, as the marks of a watermark are. With an outline round every mark of a page, crossing
/// those of its rows, none of them could be told from the others.
fn quiet_marks(blocks: &[halopdf_engine::TextBlock], boxes: &[TextFrame]) -> Vec<bool> {
    /// With more text along slants than this on a page, as a plan has, none of it is outlined.
    const MOST: usize = 120;
    /// As many times the same text is a watermark.
    const OFTEN: usize = 3;
    let mut quiet = vec![false; blocks.len()];
    let slanted: Vec<usize> = boxes.iter().enumerate().filter(|(_, b)| b.is_along_a_slant()).map(|(i, _)| i).collect();
    let words = |i: usize| blocks.get(i).map(|block| block.text.split_whitespace().collect::<String>()).unwrap_or_default();
    let texts: Vec<String> = slanted.iter().take(MOST).map(|i| words(*i)).collect();
    for (at, i) in slanted.iter().enumerate() {
        let (Some(own), Some(quiet)) = (boxes.get(*i), quiet.get_mut(*i)) else { continue };
        let Some(text) = texts.get(at).filter(|_| slanted.len() <= MOST) else {
            *quiet = true;
            continue;
        };
        // One that the edge of the page cuts has a part of the others' text.
        let same = |other: &&String| !text.is_empty() && !other.is_empty() && (other.contains(text.as_str()) || text.contains(other.as_str()));
        let crosses = |other: &TextFrame| own.runs_otherwise(*other) && own.shrink(ROOM).meets(other.shrink(ROOM).bounds());
        *quiet = texts.iter().filter(same).count() >= OFTEN || boxes.iter().any(crosses);
    }
    quiet
}

/// The faint outline of every closed paragraph on `page`, one control with every path.
fn outline_closed(
    ui: &mut egui::Ui,
    body: &PageBody<'_>,
    session: &PageSession,
    page: usize,
    (blocks, boxes): (&[halopdf_engine::TextBlock], &[TextFrame]),
    clip: Rect,
) {
    let open = session.line_editor.as_ref().filter(|e| e.page == page).map(|e| e.block);
    let quiet = quiet_marks(blocks, boxes);
    let is_quiet = |i: usize| quiet.get(i).copied().unwrap_or_default();
    let shown = blocks.iter().zip(boxes).enumerate().filter(|(i, (block, _))| Some(*i) != open && !maybe_artwork(block) && !is_quiet(*i));
    let paths: Vec<BezPath> = shown.take(MAX_OUTLINES).map(|(_, (_, b))| b.path(&body.view)).collect();
    if !paths.is_empty() {
        let _ = SelectionOutline::faint(tl!("Edit text & images").to_string(), &paths).color(crate::object_ui::accent_ink(ui, 0.9)).show_at(ui, clip);
    }
}

/// The width frame of `framed`, the paragraph under the pointer and its box: the left and right edge
/// handles, no corners, which go along its text. The box keeps its own drag between passes, so nothing is held here. Its
/// release rewraps the paragraph to the new width, moving it with its left side. `clicked` is the paragraph a click on it was
/// at, and whether that was on its box rather than beside it. Not while a
/// paragraph is open on the page, nor while the objects selected together or added content being moved
/// hold the page.
#[allow(clippy::too_many_arguments)]
fn width_frame(
    ui: &mut egui::Ui,
    body: &PageBody<'_>,
    session: &PageSession,
    doc: &halopdf_engine::Document,
    page: usize,
    framed: Option<(usize, &halopdf_engine::TextBlock, TextFrame)>,
    geo: PageGeometry<'_>,
    clicked: &mut Option<(usize, bool)>,
) -> Option<Edit> {
    let info = &doc.info;
    let xf = session.page_xform(page, geo)?;
    let open_here = session.line_editor.as_ref().is_some_and(|e| e.page == page);
    if open_here || session.brush.on || session.objects.holds(page) {
        return None;
    }
    let (block, l, b) = framed?;
    let start = doc_rect(&body.view, b.rect);
    let quad = b.corners().map(|corner| body.view.to_doc(corner));
    let state = BoxState::new(quad, quad[0].midpoint(quad[2]));
    // `TransformBox::text_frame`'s rules, showing the left and right handles only, each side grabbed
    // anywhere along the paragraph's height.
    let rules = BoxRules::default()
        .with_scale(ScaleRule::Free)
        .with_aspect_linked(false)
        .with_allow(BoxAllow::new(false, false, false).with_warp(false))
        .with_min_side(4.0)
        .with_handles(BoxHandles::Sides)
        .with_edge_band(EDGE_REACH);
    let output = TransformBox::text_frame(tl!("Width").to_string(), Bind::given(state), start)
        .id(width_frame_id(ui, page, block))
        .rules(rules)
        .round_handles(true)
        .show_at(ui, body.rect);
    if let Some((_, point)) = output.clicked {
        *clicked = Some((block, b.contains(body.view.to_screen(point))));
    }
    let after = output.edit.events.iter().find_map(|event| match event {
        EditEvent::Commit { after, .. } | EditEvent::Set { after, .. } => Some(*after),
        _ => None,
    })?;
    let corner = |i: usize| b.slant.own(body.view.to_screen(after.quad[i]));
    let preview = b.with(Rect::from_two_pos(corner(0), corner(2)));
    // A click on a handle with no drag leaves the box where it was.
    if preview == b {
        return None;
    }
    // The new width in user space: the box's change, added to the paragraph's own. A moved start of the rows moves the
    // paragraph with it, along them.
    let info = info.pages.get(page)?;
    let along = |from: Pos2, to: Pos2| {
        let (from, to) = (slant::user_at(&xf, info, from), slant::user_at(&xf, info, to));
        (0..2).map(|i| (to[i] - from[i]) * l.frame.along[i]).sum::<f64>()
    };
    let ([left, right, ..], [new_left, new_right, ..]) = (b.corners(), preview.corners());
    let wide = if l.frame.is_level() { l.rect[2] - l.rect[0] } else { l.frame.size[0] };
    let width = wide + along(new_left, new_right) - along(left, right);
    let shift = along(left, new_left);
    let offset = (shift != 0.0).then(|| l.frame.along.map(|way| way * shift));
    let style = halopdf_engine::BlockStyle { width: Some(width), offset, ..Default::default() };
    // `editor_text` has a newline for every visual row, so a wrap would come back as a hard break and
    // a wider box would not reflow it. `reflow_text` rejoins a wrap and keeps a newline that was typed.
    Some(Edit::EditTextBlock { page, block, text: l.reflow_text.clone(), style })
}

/// The open paragraph's text for [`TextEditor`]: the editor's text, laid out as the page lays it out
/// (source runs, faces, OCR size) at the page's scale, mapped to document units through the canvas
/// view. Every edit goes into the box's own history.
struct ParagraphHost<'a> {
    ctx: &'a egui::Context,
    ed: &'a mut LineEditor,
    faces: &'a BTreeMap<String, FontRef>,
    view: CanvasView,
    /// Screen pixels per page point.
    scale: f32,
    /// The layout width, in screen pixels.
    width: f32,
    /// Where the start of the laid-out text's top is, in the coordinates of `slant`.
    origin: Pos2,
    /// How the laid-out text runs on screen.
    slant: Slant,
    galley: Option<Arc<egui::Galley>>,
    xf: PageXform,
    /// The draft set on the page, where its characters are, and how those of the text go with them: it can be one from before the
    /// last keys. `None`: they are where the editor lays them out.
    placed: Option<(Arc<Placed>, Carried)>,
    /// The text can't be changed. Whether that was tried.
    locked: bool,
    tried: bool,
}

/// The chars each row of `galley` holds, without its line break.
fn row_ranges(galley: &egui::Galley) -> Vec<Range<usize>> {
    let mut at = 0;
    galley
        .rows
        .iter()
        .map(|placed| {
            let range = at..at + placed.row.glyphs.len();
            at = range.end + usize::from(placed.ends_with_newline);
            range
        })
        .collect()
}

/// Where column `column` of a row starts, from its glyphs' `(x, advance)`: the end of the row past its last.
fn x_at(columns: &[(f32, f32)], column: usize) -> f32 {
    columns.get(column).map(|c| c.0).or_else(|| columns.last().map(|c| c.0 + c.1)).unwrap_or(0.0)
}

fn doc_pos(p: Point) -> Pos2 {
    pos2(p.x as f32, p.y as f32)
}

/// The galley cursor at char `offset`.
fn cursor_at(offset: usize) -> egui::text::CCursor {
    egui::text::CCursor::new(CharIndex(offset))
}

impl ParagraphHost<'_> {
    /// The laid-out text, laid out again once an edit has changed it.
    fn galley(&mut self) -> Arc<egui::Galley> {
        let (ctx, ed, faces, scale, width) = (self.ctx, &*self.ed, self.faces, self.scale, self.width);
        Arc::clone(self.galley.get_or_insert_with(|| editor_galley(ctx, ed, faces, &ed.text, scale, width)))
    }

    /// The draft set on the page. `None` leaves the positions to the galley.
    fn placed(&self) -> Option<(Arc<Placed>, Carried)> {
        self.placed.clone()
    }

    /// A point of the page's view space in document units.
    fn page_to_doc(&self, x: f32, y: f32) -> Point {
        self.view.to_doc(self.xf.norm_to_screen(x / self.xf.pw, y / self.xf.ph))
    }

    /// A point of the set draft `placed` in document units.
    fn placed_to_doc(&self, placed: &Placed, x: f32, y: f32) -> Point {
        let (x, y) = placed.on_page(x, y);
        self.page_to_doc(x, y)
    }

    /// The upright box in document units round one along the text, whose corners these are.
    fn round(corners: [Point; 4]) -> Rect {
        Rect::from_points(&corners.map(doc_pos))
    }

    /// The line of row `row` of the set draft `placed`, whose characters go with those of `text` as `carried` says.
    fn scan_line(&self, text: &str, (placed, carried): (&Placed, Carried), row: &scan::ScanRow) -> HostLine {
        let chars = carried.since(row.chars.start)..carried.since(row.chars.end);
        let line: String = text.chars().skip(chars.start).take(chars.len()).collect();
        let (left, right) = (row.x(0), row.x(row.cells.len()));
        let corners = [(left, row.top), (right, row.top), (right, row.bottom), (left, row.bottom)];
        let rect = Self::round(corners.map(|(x, y)| self.placed_to_doc(placed, x, y)));
        let long = |points: f32| self.view.doc_len(points * self.xf.zoom()) as f32;
        let x = |at: usize| row.x(carried.before(at).saturating_sub(row.chars.start));
        let positions = chars.clone().map(|at| long(x(at) - left)).collect();
        let widths = chars.clone().map(|at| long(x(at + 1) - x(at))).collect();
        let runs = vec![HostRun::new(0..line.len(), false, positions, widths)];
        // The usual share of a line above its baseline.
        HostLine::new(line, chars, rect, rect.top() + 0.8 * rect.height(), runs)
    }

    /// A point of the laid-out text (screen pixels from its top left) in document units.
    fn to_doc(&self, p: Vec2) -> Point {
        self.view.to_doc(self.slant.to_screen(self.origin + p))
    }

    /// A point in document units as the laid-out text's screen pixels from its top left.
    fn galley_offset(&self, p: Point) -> Vec2 {
        self.slant.own(self.view.to_screen(p)) - self.origin
    }

    /// The cursor at char `offset` on laid-out line `line`: at a soft wrap the offset ends one line
    /// and starts the next.
    fn cursor(&mut self, offset: usize, line: Option<usize>) -> egui::text::CCursor {
        let galley = self.galley();
        let mut cursor = cursor_at(offset);
        if let Some(line) = line
            && galley.layout_from_cursor(cursor).row != line
        {
            cursor.prefer_next_row = true;
        }
        cursor
    }

    /// The word at `at` on screen.
    fn word_on(&mut self, at: Pos2) -> Range<usize> {
        let at = self.view.to_doc(at);
        let (offset, line) = self.hit(at);
        // On the side of the caret that the text comes from, whichever way it runs.
        let before = self.caret(offset, Some(line)).is_some_and(|caret| (at - caret.top).cross(caret.bottom - caret.top) < 0.0);
        word_near(&self.ed.text, offset, before)
    }

    /// Two clicks select a word of the dictionary in writing without spaces between words, where the editor takes all of it up
    /// to a sign, and a drag from there goes on by words. `given` was the `selection` before this pass.
    fn select_by_word(&mut self, ctx: &egui::Context, given: TextSelection, selection: &mut TextSelection) {
        let (pressed, down, at) = ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.latest_pos()));
        let Some(at) = at.filter(|_| down) else {
            self.ed.by_word = None;
            return;
        };
        if pressed {
            let (word, taken) = (self.word_on(at), selection.range());
            // Three clicks can take the same letters as two would.
            let second = !selection.is_empty() && *selection != given && given.range() != word;
            let whole = click_selection(&self.ed.text, word.start, false, 0..0, 2);
            self.ed.by_word = Some(word.clone()).filter(|word| second && taken == whole && *word != whole);
        }
        if let Some(from) = self.ed.by_word.clone() {
            let to = self.word_on(at);
            *selection =
                if to.start < from.start { TextSelection::new(from.end, to.start) } else { TextSelection::new(from.start, to.end.max(from.end)) };
        }
    }

    /// The screen-pixel rows `range` covers, from the galley's top left, as `(left, right, top, bottom)`.
    fn pieces(&mut self, range: Range<usize>) -> Vec<[f32; 4]> {
        let galley = self.galley();
        let mut out = Vec::new();
        for (placed, chars) in galley.rows.iter().zip(row_ranges(&galley)) {
            let (start, end) = (range.start.max(chars.start), range.end.min(chars.end));
            if start >= end {
                continue;
            }
            let columns: Vec<(f32, f32)> = placed.row.glyphs.iter().map(|g| (g.pos.x, g.advance_width)).collect();
            let (left, right) = (x_at(&columns, start - chars.start), x_at(&columns, end - chars.start));
            out.push([placed.pos.x + left, placed.pos.x + right, placed.pos.y, placed.pos.y + placed.row.size.y]);
        }
        out
    }
}

impl TextEditorHost for ParagraphHost<'_> {
    fn text(&self) -> &str {
        &self.ed.text
    }

    fn replace(&mut self, range: Range<usize>, text: &str, kind: EditKind) -> Option<usize> {
        if self.locked {
            self.tried = true;
            return None;
        }
        let before = self.ed.text.clone();
        let bytes = byte_of(&before, range.start)..byte_of(&before, range.end);
        let text = &self.ed.as_typed(text, kind);
        self.ed.typed = self.ed.typed_over(&bytes, text.len());
        self.ed.text.replace_range(bytes, text);
        let caret = range.start + text.chars().count();
        // Rows aligned on their own keep their alignment; the caret, at the edit's end, says which of
        // two same rows changed.
        let caret_byte = byte_of(&self.ed.text, caret);
        for look in [&mut self.ed.look, &mut self.ed.look0] {
            look.aligns = halopdf_engine::paragraph_align::remap_at(&before, &self.ed.text, &look.aligns, Some(caret_byte));
        }
        self.ed.selection = Some(TextSelection::caret_at(caret));
        let now = self.ed.typed();
        self.ed.history.record(kind, now);
        self.galley = None;
        if let Some((placed, carried)) = &mut self.placed {
            *carried = placed.carried(&self.ed.text);
        }
        Some(text.chars().count())
    }

    fn hit(&mut self, at: Point) -> (usize, usize) {
        if let Some((placed, carried)) = self.placed() {
            let (x, y) = placed.own(self.xf.screen_to_view(self.view.to_screen(at)));
            let row = placed.row_near(y);
            return placed.rows.get(row).map_or((0, 0), |r| (carried.since(r.at(x)), row));
        }
        let galley = self.galley();
        let cursor = galley.cursor_from_pos(self.galley_offset(at));
        (cursor.index.0, galley.layout_from_cursor(cursor).row)
    }

    fn caret(&mut self, offset: usize, line: Option<usize>) -> Option<CaretLine> {
        if let Some((placed, carried)) = self.placed() {
            let offset = carried.before(offset);
            let row = placed.rows.get(placed.row_at(offset, line))?;
            let column = offset.saturating_sub(row.chars.start);
            let (x, [top, bottom]) = (row.x(column), row.caret(column));
            return Some(CaretLine::new(self.placed_to_doc(&placed, x, top), self.placed_to_doc(&placed, x, bottom)));
        }
        let cursor = self.cursor(offset, line);
        let rect = self.galley().pos_from_cursor(cursor);
        Some(CaretLine::new(self.to_doc(rect.left_top().to_vec2()), self.to_doc(rect.left_bottom().to_vec2())))
    }

    fn selection_quads(&mut self, range: Range<usize>) -> Vec<[Point; 4]> {
        if let Some((placed, carried)) = self.placed() {
            let range = carried.before(range.start)..carried.before(range.end);
            let corners = |[left, right, top, bottom]: [f32; 4]| [(left, top), (right, top), (right, bottom), (left, bottom)];
            return placed.pieces(&range).into_iter().map(|piece| corners(piece).map(|(x, y)| self.placed_to_doc(&placed, x, y))).collect();
        }
        self.pieces(range)
            .into_iter()
            .map(|[left, right, top, bottom]| {
                [self.to_doc(vec2(left, top)), self.to_doc(vec2(right, top)), self.to_doc(vec2(right, bottom)), self.to_doc(vec2(left, bottom))]
            })
            .collect()
    }

    fn underline_segments(&mut self, range: Range<usize>) -> Vec<[Point; 2]> {
        if let Some((placed, carried)) = self.placed() {
            let pieces = placed.pieces(&(carried.before(range.start)..carried.before(range.end))).into_iter();
            return pieces.map(|[left, right, _, bottom]| [left, right].map(|x| self.placed_to_doc(&placed, x, bottom))).collect();
        }
        self.pieces(range).into_iter().map(|[left, right, _, bottom]| [self.to_doc(vec2(left, bottom)), self.to_doc(vec2(right, bottom))]).collect()
    }

    fn lines(&mut self) -> Vec<HostLine> {
        if let Some((placed, carried)) = self.placed() {
            return placed.rows.iter().map(|row| self.scan_line(&self.ed.text, (&placed, carried), row)).collect();
        }
        let galley = self.galley();
        let text = self.ed.text.clone();
        let mut lines = Vec::new();
        for (placed, chars) in galley.rows.iter().zip(row_ranges(&galley)) {
            let line: String = text.chars().skip(chars.start).take(chars.len()).collect();
            let own = Rect::from_min_size(placed.pos, placed.row.size);
            let rect = Self::round([own.left_top(), own.right_top(), own.right_bottom(), own.left_bottom()].map(|p| self.to_doc(p.to_vec2())));
            let baseline = placed.row.glyphs.first().map_or(placed.row.size.y, |g| g.pos.y);
            let baseline = doc_pos(self.to_doc(vec2(placed.pos.x, placed.pos.y + baseline))).y;
            let positions = placed.row.glyphs.iter().map(|g| self.view.doc_len(g.pos.x) as f32).collect();
            let widths = placed.row.glyphs.iter().map(|g| self.view.doc_len(g.advance_width) as f32).collect();
            lines.push(HostLine::new(line.clone(), chars, rect, baseline, vec![HostRun::new(0..line.len(), false, positions, widths)]));
        }
        lines
    }

    fn line_range(&mut self, line: usize) -> Range<usize> {
        if let Some((placed, carried)) = self.placed() {
            return placed.rows.get(line).map_or(0..0, |row| carried.since(row.chars.start)..carried.since(row.chars.end));
        }
        let galley = self.galley();
        row_ranges(&galley).get(line).cloned().unwrap_or(0..0)
    }

    /// The page's rows are one paragraph, though its text has a line break after each for the editor.
    fn paragraph(&mut self, offset: usize) -> Range<usize> {
        let text = &self.ed.text;
        let Some((block, _)) = &self.ed.source else { return halopdf_text::ui::editor::paragraph_of(text, offset) };
        let bytes = block.paragraph_in(text, byte_of(text, offset));
        char_of(text, bytes.start)..char_of(text, bytes.end)
    }

    fn line_step(&mut self, offset: usize, lines: i32) -> usize {
        if let Some((placed, carried)) = self.placed() {
            let at = carried.before(offset);
            let from = placed.row_at(at, None);
            let to = (from as i64 + i64::from(lines)).clamp(0, placed.rows.len().saturating_sub(1) as i64) as usize;
            let (Some(row), Some(target)) = (placed.rows.get(from), placed.rows.get(to)) else { return offset };
            return carried.since(target.at(row.x(at.saturating_sub(row.chars.start))));
        }
        let galley = self.galley();
        let ranges = row_ranges(&galley);
        let row = galley.layout_from_cursor(cursor_at(offset)).row;
        let target = (row as i64 + i64::from(lines)).clamp(0, ranges.len().saturating_sub(1) as i64) as usize;
        let (Some(placed), Some(range)) = (galley.rows.get(target), ranges.get(target)) else { return offset };
        let x = galley.pos_from_cursor(cursor_at(offset)).min.x;
        let at = galley.cursor_from_pos(vec2(x, placed.pos.y + placed.row.size.y / 2.0)).index.0;
        at.clamp(range.start, range.end)
    }

    fn line_edge(&mut self, offset: usize, end: bool) -> usize {
        if let Some((placed, carried)) = self.placed() {
            let row = placed.rows.get(placed.row_at(carried.before(offset), None));
            return row.map_or(offset, |row| carried.since(if end { row.chars.end } else { row.chars.start }));
        }
        let galley = self.galley();
        let row = galley.layout_from_cursor(cursor_at(offset)).row;
        row_ranges(&galley).get(row).map_or(offset, |range| if end { range.end } else { range.start })
    }
}

/// The open paragraph's editor: its changed text over the page without it, and a [`TextEditor`] session
/// for the selection, the caret and the keys. Returns the edit once the text is applied.
fn editor_session(
    ui: &mut egui::Ui,
    body: &PageBody<'_>,
    session: &mut PageSession,
    doc: &halopdf_engine::Document,
    geo: PageGeometry<'_>,
) -> Option<Edit> {
    let info = &doc.info;
    let page = session.line_editor.as_ref()?.page;
    let xf = session.page_xform(page, geo)?;
    info.pages.get(page)?;
    let (block, invisible) = {
        let ed = session.line_editor.as_ref()?;
        (ed.block, ed.source.as_ref().is_some_and(|(b, _)| b.invisible))
    };
    // An OCR word is invisible text over a scan: the textless background still shows the scanned
    // word, so the editor covers it, as the applied edit will.
    let background_ready = session.text_background.ready(page, block) && !invisible;
    // The measured extent of this paragraph's draft: a click straight from another paragraph
    // opens this one after the frame's measuring, which was the other one's.
    let draft = session.text_background.draft_for(page, block);
    let slow = session.text_background.scan.slow(ui.ctx());
    // The editor draws on its page only, as the page itself does: a paragraph running past the
    // page's edge (a converter relying on the page clip) must not cover the next page or the
    // tool bars (#3061).
    let page_clip = xf.rect.intersect(geo.viewport);
    let ctx = ui.ctx().clone();
    let under = under_pointer(&ctx, session, doc, (page, block), &xf);
    let coming = session.text_background.is_coming();
    let ed = session.line_editor.as_mut()?;
    // A phrase over a scan is redrawn in the scan: nothing goes over the page.
    session.text_background.scan.settle(doc, ed);
    let scan = session.text_background.scan.open(doc, ed);
    // Other text is drawn by the page too, over the page without the paragraph.
    let OpenLetters { placed: letters, drawn, waiting: as_it_was } = session.text_background.scan.letters.open(ed, background_ready);
    // A cover would lie over what slanted text crosses, if only for a moment: the page stays as it was until it is there without it.
    let as_it_was = as_it_was || coming && !invisible && !background_ready && !ed.turn.is_none() && ed.has_changes();
    let letters = letters.filter(|_| drawn || as_it_was || !ed.has_changes());
    // Reproject the source box every frame. The page may have been zoomed, scrolled or rotated
    // while the format panel was open.
    let own = ed.frame(&xf, info);
    (ed.rect, ed.slant) = (own.rect, own.slant);
    ed.max_width = ed.rect.width();
    let [start, _, end, _] = ed.source_rect;
    let scale = (ed.rect.width() / (end - start).abs().max(0.01)).max(0.01);
    let draft_rect = draft.and_then(|draft| draft.rect).map(|r| xf.turned_frame(info, page, ed.turn, r).within(own.slant));
    ed.size = (ed.look.size as f32 * scale).clamp(1.0, 300.0);
    let text_color = color32(ed.look.color);
    // A one-row draft grows toward the page's edge.
    let room = (own.room_in(xf.rect) - 36.0 * scale).max(ed.rect.width());
    // The layout in the paragraph's source faces, and the cover under the editor until the textless
    // page is ready.
    let cover = ed.has_changes() && !background_ready && !scan.redraws() && !as_it_was;
    let refused = scan.refused;
    let laid = ParagraphCover::new(doc, ed, scale, room, draft_rect, cover).show_at(ui, page_clip);
    let (faces, width) = (laid.faces, laid.width);
    let text = scan.placed.as_ref().or(letters.as_ref()).map_or(own.with(laid.live), |placed| xf.view_frame(&placed.frame(), placed.bounds()));
    let live = text.bounds();
    let framed = text.expand(ROOM);
    let frame = [framed.path(&body.view)];
    let _ = SelectionOutline::solid(tl!("Text editing line").to_string(), &frame).show_at(ui, page_clip);
    ed.overflow = laid.overflow && !scan.redraws();
    let editor_rect = area_of(text, page_clip, under)?;
    let len = ed.text.chars().count();
    let mut selection = ed.selection.map_or_else(|| TextSelection::caret_at(len), |s| TextSelection::new(s.anchor.min(len), s.caret.min(len)));
    let origin = ed.rect.min;
    // An editor opened in this pass takes the keys at once. The press that opened it may lie in the
    // paragraph's reach outside the editor, where the editor sees a click away: it doesn't apply it.
    let fresh = std::mem::replace(&mut ed.focus, false);
    let redraws = scan.redraws();
    let typed_off = letters.as_ref().map_or(draft.is_some_and(|draft| draft.off_page), |placed| placed.leaves_page());
    let over_text = scan
        .placed
        .as_ref()
        .zip(ed.source.as_ref())
        .zip(info.pages.get(page))
        .map(|((placed, source), info)| placed.runs_over(info, ed.turn, source));
    let over_text = over_text.or_else(|| match &letters.as_ref()?.picture {
        Picture::Letters(preview) => Some(preview.layout.over_text || ed.is_over_text(preview.layout.draft_rect)),
        Picture::Scan(_) => None,
    });
    // A table's lines or a picture, that no text of the page tells of.
    let over_drawing = matches!(letters.as_ref().map(|l| &l.picture), Some(Picture::Letters(preview)) if preview.layout.over_drawing);
    let (waiting, covers, by_page) = (scan.waiting, scan.covers, letters.is_some());
    let carried = scan.placed.or(letters).map(|placed| {
        let carried = placed.carried(&ed.text);
        (placed, carried)
    });
    let (output, galley, tried) = {
        let mut host = ParagraphHost {
            ctx: &ctx,
            ed: &mut *ed,
            faces: &faces,
            view: body.view,
            scale,
            width,
            origin,
            slant: own.slant,
            galley: None,
            xf,
            placed: carried,
            locked: refused.is_some(),
            tried: false,
        };
        if let Some(stroke) = session.stroke.filter(|stroke| (stroke.page, stroke.block) == (page, block)) {
            let mut at = |(x, y): (f32, f32)| host.hit(host.page_to_doc(x, y)).0;
            selection = TextSelection::new(at(stroke.from), at(stroke.end_in_editor(session.text.selection.is_some())));
            if stroke.released {
                session.stroke = None;
                if session.brush.on {
                    session.brush.done = Some(painter::Painted::Text);
                }
                ctx.request_repaint();
            }
        }
        let given = selection;
        // Escape cancels and selects the paragraph's box (Acrobat); ⌘Enter and a press on the page
        // background apply.
        // The focus reveal and hit area must stay on this page, even when the paragraph extends beyond it.
        let editor = TextEditor::new(tl!("Text editing line").to_string(), &mut host, Bind::bound(&mut selection)).esc_commits(false);
        let editor = if fresh { editor.request_focus(FocusRequest::Take) } else { editor };
        let output = crate::format_text_ui::keys::show_at(editor, ui, editor_rect, &mut session.format_keys);
        host.select_by_word(&ctx, given, &mut selection);
        let galley = host.galley();
        (output, galley, host.tried)
    };
    if let Some(why) = refused.filter(|_| tried) {
        session.text_background.scan.refuse(why, ed);
    }
    let taken_back = session.text_background.scan.refused(ed);
    // What was picked at the caret is for what is typed there.
    if !output.changed && ed.selection.is_some_and(|was| was != selection) {
        ed.caret_moved();
    }
    ed.selection = Some(selection);
    let on_offer =
        ed.offer.is_some_and(|card| ctx.input(|i| i.pointer.press_origin().or(i.pointer.interact_pos()).is_some_and(|at| card.contains(at))));
    let ended = output.ended.filter(|end| !((fresh || on_offer) && *end == EditorEnd::Commit));
    let ended = if session.brush.on { brush_over(&ctx, &mut session.brush, session.stroke.is_some(), &output, ended) } else { ended };
    if session.brush.stop {
        ed.focus = true;
    }
    let held = output.response.is_pointer_button_down_on();
    if drag_goes_out(&ctx, session, doc, page, (&xf, framed), held) {
        return None;
    }
    let ed = session.line_editor.as_mut()?;
    let mut lined = Vec::new();
    if redraws {
        if output.changed {
            // The page was painted before the text changed.
            ctx.request_repaint();
            // Typing goes on, so the paragraph wasn't left after all.
            if session.finish_when_read == Finish::Left {
                session.finish_when_read = Finish::No;
            }
        }
    } else if by_page || as_it_was {
        // The page was painted before the text changed.
        if output.changed {
            ctx.request_repaint();
        }
    } else if ed.has_changes() {
        lined = line_shapes(ed, &galley).into_iter().map(|shape| own.slant.shape(shape)).collect();
        ParagraphText::new(own.slant.to_screen(origin), own.slant.angle(), Arc::clone(&galley), text_color, lined.clone()).show_at(ui, page_clip);
    }
    let over_text = over_text.or(draft.map(|draft| draft.over_text || ed.is_over_text(draft.rect))).unwrap_or_default();
    let bottom = text.within(own.slant).bottom();
    let (over_text, over_drawing) = ed.lies_over((over_text, over_drawing), bottom);
    let off_page = typed_off || ed.is_off_page() && !xf.rect.contains_rect(live);
    let notes = [
        (waiting && (slow || session.finish_when_read != Finish::No)).then(|| (Tone::Info, tl!("Reading the scan…"))),
        covers.then(|| (Tone::Warn, tl!("This line can't be redrawn to match the scan. The new text will be typed over it."))),
        taken_back.map(|why| (Tone::Warn, why)).or(refused.map(|why| (Tone::Info, why))),
        off_page.then(|| (Tone::Warn, past_the_page())),
        over_text.then(|| (Tone::Warn, tl!("This text runs over the text below or beside it."))),
        over_drawing.then(|| (Tone::Warn, tl!("This text runs over what is drawn below or beside it."))),
    ];
    // What is below can go down where the paragraph got longer.
    let lower = bottom > ed.rect.bottom() + 1.0 || ed.crowded.reaches_out();
    let offer = ((over_text || over_drawing) && lower && !ed.over_scan() && ed.has_a_below(info)).then(|| tl!("Move what is below down"));
    let (card, taken) = editor_notes(ui, live, geo.viewport, &notes.into_iter().flatten().collect::<Vec<_>>(), offer);
    ed.offer = card.filter(|_| offer.is_some());
    // With nothing typed since, the last change of its format is made again with room, and the paragraph stays open.
    let again = taken && !ed.has_changes();
    ed.make_room = taken && !again;
    ed.focus |= again;
    session.wants_room |= again;
    let ended = if taken { (!again).then_some(EditorEnd::Commit) } else { ended };
    if redraws || as_it_was {
        session.text_background.no_look();
    } else if let Some(mut picture) = session.text_background.scan.letters.shape(&xf, ctx.pixels_per_point()).filter(|_| by_page && drawn) {
        // Once applied, the picture stays until the page is drawn with it.
        let at = own.slant.to_screen(origin);
        picture.translate(-at.to_vec2());
        let nothing = ctx.fonts_mut(|fonts| fonts.layout_no_wrap(String::new(), editor_font(&ed.look, 1.0), text_color));
        session.text_background.remember(&xf, page, block, (nothing, 0.0, vec![picture]), at, text_color);
    } else {
        let look = (galley, own.slant.angle(), lined);
        session.text_background.remember(&xf, page, block, look, own.slant.to_screen(origin), text_color);
    }
    match ended {
        None => None,
        Some(EditorEnd::Cancel) => {
            // The draft is discarded, but not the paragraph: its box is selected, as in Acrobat, so
            // Delete removes it without aiming for the frame.
            let ed = session.line_editor.take()?;
            session.objects.select_paragraph_next(ed.page, ed.block);
            None
        }
        Some(_) => take_paragraph_edit(session),
    }
}

/// What the pointer, or a press that is held where it began, is over while a paragraph is open.
#[derive(Clone, Copy)]
struct UnderPointer {
    at: Pos2,
    /// Another text of the page that takes a press there before the open one, and runs another way: words that a watermark lies
    /// over, or a letter of a watermark between two rows of words.
    other: bool,
}

/// What the pointer is over while paragraph `block` of `page` is open.
fn under_pointer(
    ctx: &egui::Context,
    session: &PageSession,
    doc: &halopdf_engine::Document,
    (page, block): (usize, usize),
    xf: &PageXform,
) -> Option<UnderPointer> {
    let at = ctx.input(|i| i.pointer.press_origin().or(i.pointer.latest_pos()))?;
    let blocks = blocks_of(session, doc, page);
    let boxes = paragraph_boxes(xf, &doc.info, page, &blocks);
    // A press that opened the paragraph goes on in it.
    let own = session.stroke.is_some() || session.drag_from.is_some();
    let lines = lines_of(session, doc, page);
    let over = text_at(xf, &doc.info, page, (&blocks, &boxes, &lines), at).filter(|over| *over != block && !own);
    let other = over.and_then(|over| boxes.get(over)).zip(boxes.get(block)).is_some_and(|(over, open)| over.runs_otherwise(*open));
    Some(UnderPointer { at, other })
}

/// The upright box that takes the presses for the open `text`, with the pointer over `under`. An editor entirely outside `page`,
/// the part of its page that is in view, has no visible or interactive area.
fn area_of(text: TextFrame, page: Rect, under: Option<UnderPointer>) -> Option<Rect> {
    let shown = text.bounds().intersect(page);
    // Level text fills the box round it. Beside the frame of slanted text, in the box round that, a press is for what lies
    // there, and so is one on other text that comes first: only a spot in the middle, which the pointer isn't at, is the
    // editor's then.
    let beside = under.is_some_and(|under| under.other || !text.is_level() && !text.expand(ROOM).contains(under.at));
    let spot = || Rect::from_center_size(shown.clamp(text.bounds().center()), Vec2::splat(1.0)).intersect(shown);
    shown.is_positive().then(|| if beside { spot() } else { shown })
}

/// Follows a press that began in the open text, whose editor is at `text` of `page` and has the button (`held`): a drag can go on
/// into the next paragraph ([`press::go_over`]). Whether it did and is over: the paragraph is closed then.
fn drag_goes_out(
    ctx: &egui::Context,
    session: &mut PageSession,
    doc: &halopdf_engine::Document,
    page: usize,
    (xf, text): (&PageXform, TextFrame),
    held: bool,
) -> bool {
    /// Less far the pointer hasn't gone anywhere (screen pixels).
    const STILL: f32 = 4.0;
    let (origin, pointer, up) = ctx.input(|i| (i.pointer.press_origin(), i.pointer.latest_pos(), i.pointer.primary_released()));
    if held && session.stroke.is_none() && !session.brush.on {
        let began = origin.filter(|from| text.contains(*from));
        session.drag_from = began.map(|from| xf.screen_to_view(from)).or(session.drag_from);
    }
    let dragged = session.drag_from.zip(pointer).filter(|(from, to)| xf.norm_to_screen(from.0 / xf.pw, from.1 / xf.ph).distance(*to) > STILL);
    session.drag_from = session.drag_from.filter(|_| !up);
    let Some((from, to)) = dragged else { return false };
    ctx.request_repaint();
    press::go_over(session, doc, page, (from, xf.screen_to_view(to)), up) && up
}

/// What Format painter's brush does in the open text: a press there paints what it goes over once it is released, and Escape
/// or typing puts the brush down. How the editor ended, unless that was for the brush.
fn brush_over(
    ctx: &egui::Context,
    brush: &mut painter::Brush,
    pressed_closed: bool,
    output: &halopdf_text::ui::editor::TextEditorOutput,
    ended: Option<EditorEnd>,
) -> Option<EditorEnd> {
    brush.in_editor |= output.response.is_pointer_button_down_on() && !pressed_closed;
    if brush.in_editor && ctx.input(|i| i.pointer.primary_released()) {
        (brush.in_editor, brush.done) = (false, Some(painter::Painted::Text));
        ctx.request_repaint();
    }
    brush.stop |= output.changed || ended == Some(EditorEnd::Cancel);
    ended.filter(|end| *end != EditorEnd::Cancel)
}

/// Why a changed text was refused, in the user's language. `None` for a reason that has no words of its own there.
pub(crate) fn refusal(error: &halopdf_engine::EditError) -> Option<&'static str> {
    match error.to_string().as_str() {
        "the source font cannot show the replacement text" => Some(tl!("the source font cannot show the replacement text")),
        "there isn't enough room at the end of the page for what is below" => {
            Some(tl!("there isn't enough room at the end of the page for what is below"))
        }
        "something on the page reaches from beside the paragraph to what is below it, so that can't be moved by itself" => {
            Some(tl!("something on the page reaches from beside the paragraph to what is below it, so that can't be moved by itself"))
        }
        "the text beside it goes on below, so what is below can't be moved by itself" => {
            Some(tl!("the text beside it goes on below, so what is below can't be moved by itself"))
        }
        "the paragraphs moved after the first one was changed" => {
            Some(tl!("the selected paragraphs can't be changed together. Change them one at a time"))
        }
        other if scan::refusal(other).is_some() => scan::refusal(other),
        other if other.contains("what is below") => Some(tl!("what is below can't be moved on this page")),
        _ => None,
    }
}

/// What is said of text that nobody sees all of.
pub(crate) fn past_the_page() -> &'static str {
    tl!("Part of this text is past the edge of the page.")
}

/// Says `notes` about the open paragraph beside its edit box `live`: under the box, or over it where the view ends. They
/// take no press and no key from the editor, but for a press on `offer`, a button of the last one. Where that is, and
/// whether it was taken.
pub(crate) fn editor_notes(
    ui: &mut egui::Ui,
    live: Rect,
    viewport: Rect,
    notes: &[(Tone, &'static str)],
    offer: Option<&'static str>,
) -> (Option<Rect>, bool) {
    use halopdf_ui::notices::{Notice, NoticeAction, NoticeLayout};
    /// The height of a note of one line, in points, and of one with a button.
    const NOTE: f32 = 48.0;
    const OFFER: f32 = 84.0;
    let Some(last) = notes.len().checked_sub(1) else { return (None, false) };
    let high = NOTE * last as f32 + if offer.is_some() { OFFER } else { NOTE };
    beside(ui, live, viewport, high, |ui| {
        let mut out = (None, false);
        for (i, (tone, note)) in notes.iter().enumerate() {
            let notice = Notice::new(*tone, *note).layout(NoticeLayout::Card);
            let notice = match offer.filter(|_| i == last) {
                Some(offer) => notice.action(NoticeAction::new(offer)),
                None => notice,
            };
            let shown = notice.show(ui);
            out = (Some(shown.response.rect), shown.action.is_some());
        }
        out
    })
}

/// Shows `cards`, about `high` points together, beside the box `live`: under it, or over it where the view ends.
fn beside<R>(ui: &mut egui::Ui, live: Rect, viewport: Rect, high: f32, cards: impl FnOnce(&mut egui::Ui) -> R) -> R {
    /// Between the box and the cards, in points.
    const GAP: f32 = 6.0;
    let left = live.left().clamp(viewport.left(), viewport.right());
    let (rect, layout) = if live.bottom() + high <= viewport.bottom() {
        let top = pos2(left, (live.bottom() + GAP).max(viewport.top()));
        (Rect::from_min_max(top, viewport.max), egui::Layout::top_down(egui::Align::Min))
    } else {
        let bottom = pos2(viewport.right(), (live.top() - GAP).clamp(viewport.top(), viewport.bottom()));
        (Rect::from_min_max(pos2(left, viewport.top()), bottom), egui::Layout::bottom_up(egui::Align::Min))
    };
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect).layout(layout).sense(egui::Sense::hover()), cards).inner
}

/// Whether the open paragraph's edit is applied as soon as the scan under it is read, and why.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Finish {
    /// The paragraph is being typed in.
    #[default]
    No,
    /// It was left with a click or a key.
    Left,
    /// A command or another tool needs it applied.
    Asked,
}

/// Whether the open paragraph's edit has to wait until the scan under it is read, which it does from now on: applying
/// it would read the scan and hold up the interface.
pub(crate) fn waits_for_scan(session: &mut PageSession, why: Finish) -> bool {
    let holds = session.line_editor.as_ref().is_some_and(|ed| session.text_background.scan.holds(ed));
    if holds {
        session.finish_when_read = session.finish_when_read.max(why);
    }
    holds
}

/// Close the paragraph and keep its draft available for restoration if applying the edit fails. `None` as well when
/// the edit waits for the scan under it ([`waits_for_scan`]).
pub(crate) fn take_paragraph_edit(session: &mut PageSession) -> Option<Edit> {
    if waits_for_scan(session, Finish::Left) {
        return None;
    }
    let ed = session.line_editor.take()?;
    let edit = finished_edit(ed.clone())?;
    session.applied_editor = Some(LineEditor { make_room: false, ..ed });
    Some(edit)
}

/// The edit a closed paragraph editor applies, or `None` when nothing in it changed.
pub(crate) fn finished_edit(ed: LineEditor) -> Option<Edit> {
    let style = ed.style();
    (ed.text != ed.original || style != halopdf_engine::BlockStyle::default()).then_some(Edit::EditTextBlock {
        page: ed.page,
        block: ed.block,
        text: ed.text,
        style,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Color32;
    use halopdf_engine::TextAlign::{Center, Right};
    use halopdf_ui::primitives::textures::{Revision, TextureState};

    /// A box's text and its rows' alignments, as its history holds them.
    fn typed(text: &str, aligns: &[Option<halopdf_engine::TextAlign>]) -> Typed {
        Typed::of(text.into(), None, aligns.to_vec())
    }

    /// The box `from` went to `after` through a deletion or typing as the host does: the rows'
    /// alignments follow the text, and the edit is recorded.
    fn edit(history: &mut TypingHistory, now: &mut Typed, kind: EditKind, after: &str) {
        let aligns = halopdf_engine::paragraph_align::remap(&now.text, after, &now.aligns);
        *now = Typed::of(after.into(), None, aligns);
        history.record(kind, now.clone());
    }

    /// After a change of its format a text can wrap elsewhere, or be more than one paragraph when its letters differ very
    /// much in size: the same letters are selected, as many of them as are in the paragraph that has the first.
    #[test]
    fn the_selected_letters_are_found_again() {
        let mut session = halopdf_engine::Session::new();
        let bytes = std::sync::Arc::new(two_paragraphs());
        let id = session.open("two.pdf", None, bytes, None).unwrap();
        let blocks = session.get(id).unwrap().text_blocks(0);
        let [alpha, iota] = blocks.as_slice() else { panic!("{blocks:?}") };
        // As it was in one, in other rows; two letters of the page are before it.
        let whole = format!("{}\n{}", alpha.editor_text.replace(' ', "\n"), iota.editor_text);
        let before = whole.strip_prefix("Al").unwrap();
        let at = |word: &str| before.find(word).unwrap();
        let find = |from: usize, to: usize| found_again(&blocks, 2, before, Some(TextSelection::new(from, to)));
        let text = |found: Option<(usize, Option<TextSelection>)>| {
            let (n, selection) = found.expect("the same letters");
            let selection = selection.expect("a selection");
            let taken: String = blocks[n].editor_text.chars().skip(selection.range().start).take(selection.range().len()).collect();
            (n, taken, selection.caret >= selection.anchor)
        };
        assert_eq!(text(find(at("beta"), at("delta"))), (0, "beta gamma".to_owned(), true));
        assert_eq!(text(find(at("kappa"), at("Iota"))), (1, "Iota".to_owned(), false), "selected backwards");
        assert_eq!(text(find(at("theta"), at("lambda"))), (0, "theta".to_owned(), true), "the rest is in the next paragraph");
        // A caret stays behind the letter it is after.
        let caret = at("Iota") + 4;
        assert_eq!(find(caret, caret), Some((1, Some(TextSelection::caret_at(4)))));
        // Other letters, or no selection.
        assert_eq!(found_again(&blocks, 2, "pha betta", None), None);
        assert_eq!(found_again(&blocks, 2, "pha beta", None), Some((0, None)));
    }

    /// Two paragraphs, one above the other, close enough that the reach of their edges overlaps.
    fn two_paragraphs() -> Vec<u8> {
        page_of(&[
            "/P BMC BT /F1 12 Tf 20 160 Td (Alpha beta gamma delta epsilon zeta eta theta) Tj ET EMC",
            "/P BMC BT /F2 9 Tf 20 143 Td (Iota kappa lambda mu nu xi omicron pi rho) Tj ET EMC",
        ])
    }

    /// A page of 400 × 300 points showing `streams`, with Helvetica as `F1` and Times as `F2`.
    fn page_of(streams: &[&str]) -> Vec<u8> {
        let body = streams.join("\n");
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [4 0 R] /Count 1 /MediaBox [0 0 400 300] >>".to_string(),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Resources << /Font << /F1 3 0 R /F2 6 0 R >> >> >>".to_string(),
            format!("<< /Length {} >>\nstream\n{body}\nendstream", body.len()),
            // A second face gives each paragraph its own appearance.
            "<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman >>".to_string(),
        ];
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut offsets = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
        }
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
        for o in offsets {
            out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
        out
    }

    /// Where an edge's reach above or below its box overlaps the next paragraph's edge, the
    /// paragraph the pointer is level with takes the press, whichever is drawn on top (the play
    /// session "resize grown neighbor" at 50% zoom). Driven through the page body: a press at a
    /// side edge level with one paragraph rewraps that paragraph and no other.
    #[test]
    fn an_edge_goes_to_the_box_the_pointer_is_level_with() {
        let mut app = crate::HaloPdfApp::for_unit_tests();
        app.open_bytes(&egui::Context::default(), "two.pdf", None, two_paragraphs()).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(vec2(1400.0, 900.0)).build_eframe(move |cc| {
            crate::HaloPdfApp::install_runtime(&cc.egui_ctx);
            app
        });
        h.run_steps(4);
        let ctx = h.ctx.clone();
        assert!(h.state_mut().execute(&ctx, "edit.edit_text"));
        h.run_steps(2);
        let blocks = |h: &egui_kittest::Harness<'static, crate::HaloPdfApp>| {
            let s = h.state();
            s.session.get(s.views[0].id).unwrap().text_blocks(0)
        };
        let rows_of = |h: &egui_kittest::Harness<'static, crate::HaloPdfApp>, start: &str| {
            blocks(h).into_iter().find(|b| b.text.starts_with(start)).map(|b| b.rows.len())
        };
        let before = blocks(&h);
        assert_eq!(before.len(), 2, "the fixture has two paragraphs: {before:?}");
        let (upper_rows, lower_rows) = (rows_of(&h, "Alpha").unwrap(), rows_of(&h, "Iota").unwrap());
        let r = h.state().views[0].page_screen_rect(0).expect("on screen");
        let k = r.width() / 400.0;
        let screen = |x: f64, y: f64| pos2(r.left() + x as f32 * k, r.top() + (300.0 - y as f32) * k);
        let drag = |h: &mut egui_kittest::Harness<'static, crate::HaloPdfApp>, from: Pos2, to: Pos2| {
            h.hover_at(from);
            h.run_steps(1);
            h.drag_at(from);
            h.run_steps(1);
            for step in 1..=5 {
                h.hover_at(from + (to - from) * (step as f32 / 5.0));
                h.run_steps(1);
            }
            h.drop_at(to);
            h.run_steps(4);
        };
        // The upper paragraph's right edge, at the height of its bottom row, where the lower
        // paragraph's reach also arrives: it is the upper one that narrows.
        let upper = before.iter().find(|b| b.text.starts_with("Alpha")).unwrap().rect;
        let edge = screen(upper[2], upper[1] + 1.0) + vec2(2.0, 0.0);
        drag(&mut h, edge, edge - vec2((upper[2] - upper[0] - 60.0) as f32 * k, 0.0));
        assert!(rows_of(&h, "Alpha").unwrap() > upper_rows, "the paragraph the pointer was level with rewrapped");
        assert_eq!(rows_of(&h, "Iota"), Some(lower_rows), "its neighbour kept its width");
        // And the lower paragraph's, at the height of its top row, where the upper one's reach arrives.
        let lower = blocks(&h).into_iter().find(|b| b.text.starts_with("Iota")).unwrap().rect;
        let edge = screen(lower[2], lower[3] - 1.0) + vec2(2.0, 0.0);
        let after_upper = rows_of(&h, "Alpha").unwrap();
        drag(&mut h, edge, edge - vec2((lower[2] - lower[0] - 50.0) as f32 * k, 0.0));
        assert!(rows_of(&h, "Iota").unwrap() > lower_rows, "the lower paragraph rewrapped");
        assert_eq!(rows_of(&h, "Alpha"), Some(after_upper), "the upper one kept its width");
    }

    /// Formatting applied restarts the box's history: a Redo past the format can't bring back typing
    /// from before it, nor an alignment from before it (FredApps on bfc6f8b1).
    #[test]
    fn formatting_applied_restarts_the_alignments_by_text() {
        let mut now = typed("A\nB", &[None, Some(Right)]);
        let mut history = TypingHistory::new(now.clone());
        edit(&mut history, &mut now, EditKind::Deleted, "A");
        assert!(history.step(&mut now, Step::Undo));
        assert_eq!(now.aligns, [None, Some(Right)], "Undo brings the deleted row back aligned");
        // Formatting applied: the page has "A\nB", and the box starts again from it.
        history.restart(now.clone());
        let mut redone = now.clone();
        assert!(!history.step(&mut redone, Step::Redo), "nothing from before the format is left to redo");
        assert_eq!(redone, now);
        // Typing after the format starts from what the page has: Undo brings back the row with the
        // alignment the format left it, and nothing older.
        edit(&mut history, &mut now, EditKind::Deleted, "A");
        assert!(history.step(&mut now, Step::Undo));
        assert_eq!(now.aligns, [None, Some(Right)]);
        assert!(!history.step(&mut now, Step::Undo), "no step reaches back before the format");
    }

    /// Undo back to a text the box showed brings its rows' alignments back, unless an alignment
    /// was picked since: then the older alignments are stale, and the edit is followed instead, so
    /// Undo never takes back the pick.
    #[test]
    fn typing_history_restores_alignments_unless_one_was_picked_since() {
        let mut now = typed("A\nB\nC", &[None, Some(Center), Some(Right)]);
        let mut history = TypingHistory::new(now.clone());
        edit(&mut history, &mut now, EditKind::Deleted, "A\nC");
        assert_eq!(now.aligns, [None, Some(Right)], "the deleted row's entry goes");
        assert!(history.step(&mut now, Step::Undo));
        assert_eq!(now.aligns, [None, Some(Center), Some(Right)], "Undo brings it back");
        edit(&mut history, &mut now, EditKind::Deleted, "A\nC");
        // An alignment picked for the first row, with no typing.
        now.aligns = vec![Some(Right), Some(Right)];
        history.pick_align();
        let picked = now.aligns.clone();
        assert!(history.step(&mut now, Step::Undo));
        assert_eq!(now.text, "A\nB\nC");
        assert_eq!(now.aligns, halopdf_engine::paragraph_align::remap("A\nC", "A\nB\nC", &picked), "the pick stays");
    }

    /// A run of typing is one step, a run of deleting another, and a paste (or a composition's
    /// commit) a step of its own: a wrong grouping undoes a word at a time, or a whole paragraph.
    #[test]
    fn the_typing_history_of_a_box_steps_a_run_as_one_gesture_and_a_paste_as_one_step() {
        let mut now = typed("", &[]);
        let mut history = TypingHistory::new(now.clone());
        for text in ["a", "ab", "abc"] {
            edit(&mut history, &mut now, EditKind::Typed, text);
        }
        edit(&mut history, &mut now, EditKind::Pasted, "abcdef");
        for text in ["abcde", "abcd"] {
            edit(&mut history, &mut now, EditKind::Deleted, text);
        }
        edit(&mut history, &mut now, EditKind::Composing, "abcdx");
        edit(&mut history, &mut now, EditKind::Committed, "abcdé");
        let mut undone = Vec::new();
        while history.step(&mut now, Step::Undo) {
            undone.push(now.text.clone());
        }
        assert_eq!(undone, ["abcd", "abcdef", "abc", ""], "the commit, the deleting, the paste, the typing");
        assert!(!history.can_undo() && history.can_redo());
        assert!(history.step(&mut now, Step::Redo));
        assert_eq!(now.text, "abc", "the typing comes back whole");
    }

    /// An app with one text document open, and an editor on its first paragraph.
    fn preview_app() -> (crate::HaloPdfApp, LineEditor) {
        let mut app = crate::HaloPdfApp::for_unit_tests();
        let bytes = app.session.create_from_text("Preview", "Preview text").unwrap();
        app.open_bytes(&egui::Context::default(), "preview.pdf", None, bytes.as_ref().clone()).unwrap();
        let doc = app.session.get(app.views[0].id).unwrap();
        let block = doc.text_blocks(0).remove(0);
        let ed = LineEditor {
            selection: None,
            font_resource: None,
            font_file: None,
            font_name: None,
            page: 0,
            block: 0,
            text: block.text.clone(),
            original: block.text.clone(),
            rect: Rect::NOTHING,
            slant: Slant::default(),
            turn: TextTurn::default(),
            source_rect: block.rect.map(|v| v as f32),
            multiline: block.rows.len() > 1,
            source: None,
            overflow: false,
            max_width: 400.0,
            size: block.size as f32,
            focus: true,
            look: look_of(&block),
            look0: look_of(&block),
            family_chosen: false,
            ran_over: Vec::new(),
            crowded: Crowded::default(),
            size_chosen: false,
            color_chosen: false,
            size_step: None,
            extras: Extras::default(),
            extras0: Extras::default(),
            form: Default::default(),
            typing: None,
            typed: Vec::new(),
            history: TypingHistory::new(Typed::of(block.text.clone(), None, vec![None, None])),
            by_word: None,
            make_room: false,
            offer: None,
            alone: true,
        };
        (app, ed)
    }

    #[test]
    fn review_committing_the_shown_size_applies_it_to_a_mixed_selection() {
        let (_app, mut ed) = preview_app();
        ed.selection = Some(TextSelection::new(0, 2));
        let mut format = Format::of(&crate::format_text_ui::Target::Paragraph(Box::new(ed.clone())), &[]);
        format.text.size = None;
        ed.sync(&format);
        let shown = ed.look.size;
        ed.choose_size(shown);
        assert!(ed.has_changes());
        assert_eq!(ed.style().ranges[0].size, Some(shown));
        ed.applied();
        assert!(ed.style().ranges.is_empty());
    }

    #[test]
    fn review_a_caret_only_script_formats_the_whole_draft() {
        let mut text = "x2".to_string();
        let mut caret = Some(TextSelection::caret_at(1));
        assert!(toggle_script(&mut text, &mut caret, halopdf_engine::text_script::Script::Super));
        assert_eq!(text, "ˣ²");
        assert_eq!(caret, None);
    }

    #[test]
    fn picking_the_family_the_font_name_reads_as_still_changes_the_font() {
        // A Calibri paragraph reads as Helvetica; picking Helvetica from the list used to leave
        // `look` equal to what the paragraph had, so no family change was sent and Calibri stayed.
        let (_app, mut ed) = preview_app();
        let family = ed.look0.family;
        assert_eq!(ed.style().family, None, "nothing chosen yet");
        ed.choose_family(family);
        assert_eq!(ed.style().family, Some((family, ed.look.bold, ed.look.italic)));
        assert!(ed.has_changes());
        assert_eq!(ed.font_shown(&[]), family.label());
        ed.keep_source_font();
        assert_eq!(ed.style().family, None, "Keep source fonts withdraws the choice");
        ed.choose_family(family);
        ed.applied();
        assert_eq!(ed.style().family, None, "an applied choice is the paragraph's font now");
    }

    #[test]
    fn a_loaded_font_is_applied_to_the_paragraph_being_edited() {
        // Loading a font used to only register it on the page: the paragraph kept its source
        // face until the font was found again in the document-font menu (#2591).
        let (mut app, ed) = preview_app();
        app.views[0].session.line_editor = Some(ed);
        let inter = include_bytes!("../../../../assets/fonts/Inter-Regular.ttf").to_vec();
        app.use_files(&egui::Context::default(), crate::files::FilePurpose::TextFont { page: 0 }, vec![("Inter-Regular.ttf".into(), inter)]);
        let doc = app.session.get(app.views[0].id).unwrap();
        let lines = doc.text_lines(0);
        assert_eq!(lines.iter().map(|l| l.text.as_str()).collect::<String>(), "Preview text");
        assert!(lines.iter().all(|l| l.base_font == "Inter-Regular"), "{:?}", lines.iter().map(|l| &l.base_font).collect::<Vec<_>>());
        assert!(app.views[0].session.line_editor.is_some(), "the paragraph stays open for editing");
    }

    #[test]
    fn save_applies_the_paragraph_open_in_the_editor() {
        // Save wrote the file without the paragraph still open in the editor (#3496).
        let (mut app, mut ed) = preview_app();
        ed.text = "Text preview".into();
        app.views[0].session.line_editor = Some(ed);

        // A new document asks where to save; the paragraph is applied before it asks.
        assert!(!app.save_active(&egui::Context::default(), crate::SaveTarget::InPlace));
        assert!(app.views[0].session.line_editor.is_none());
        let doc = app.session.get(app.views[0].id).unwrap();
        assert_eq!(doc.text_lines(0).iter().map(|l| l.text.as_str()).collect::<String>(), "Text preview");
    }

    #[test]
    fn a_refused_text_box_does_not_lose_the_open_paragraph() {
        let (mut app, mut ed) = preview_app();
        ed.text = "Text preview".into();
        app.views[0].session.line_editor = Some(ed);
        let draft = crate::content_ui::TextDraft::new(9, None, [20.0, 20.0, 120.0, 40.0], "Typed text".into(), crate::content_ui::default_style());
        app.views[0].session.content.draft = Some(draft.clone());

        assert!(!app.commit_typing_in(&egui::Context::default(), app.views[0].id));
        assert_eq!(app.views[0].session.content.draft, Some(draft), "the refused text box stays open");
        assert!(app.views[0].session.line_editor.is_none(), "the paragraph was applied");
        let doc = app.session.get(app.views[0].id).unwrap();
        assert_eq!(doc.text_lines(0).iter().map(|l| l.text.as_str()).collect::<String>(), "Text preview");
    }

    /// Typing in a recognised phrase whose words OCR sized at 15, 9 and 11 pt lays every word out
    /// at the phrase's one size, as the engine redraws it (#3313); each word used its own.
    #[test]
    fn typing_in_an_ocr_phrase_lays_every_word_out_at_one_size() {
        use halopdf_engine::ocr::PlacedWord;
        // A word box as OCR draws it around capitals: the cap height of a `size` pt word.
        let word = |text: &str, x0: f64, x1: f64, size: f64| PlacedWord {
            text: text.into(),
            origin: [x0, 70.0],
            across: [x1 - x0, 0.0],
            up: [0.0, 0.718 * size],
            confidence: None,
            source: "ocrs".into(),
        };
        let mut app = crate::HaloPdfApp::for_unit_tests();
        let png = halopdf_engine::export::encode_png(200, 100, &[235u8; 200 * 100 * 4]).unwrap();
        let bytes = app.session.create_from_images(&[("scan.png".into(), png)]).unwrap();
        app.open_bytes(&egui::Context::default(), "scan.pdf", None, bytes.as_ref().clone()).unwrap();
        let id = app.views[0].id;
        let words = vec![word("JOHN", 20.0, 45.0, 15.0), word("SMITH", 49.0, 78.0, 9.0), word("EXAMPLE", 82.0, 124.0, 11.0)];
        app.session.apply(id, Edit::AddOcrText { page: 0, words }).unwrap();
        let doc = app.session.get(id).unwrap();
        let block = doc.text_blocks(0).remove(0);
        assert!(block.invisible && block.lines.len() == 3, "one phrase of three recognised words: {block:?}");
        let (_, mut ed) = preview_app();
        ed.text = format!("{}S", block.editor_text);
        ed.original = block.editor_text.clone();
        ed.look = look_of(&block);
        ed.look0 = look_of(&block);
        ed.source = Some((block, Arc::new(doc.text_lines(0))));

        let ctx = egui::Context::default();
        let mut sizes = Vec::new();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let job = editor_job(ui.ctx(), &ed, &BTreeMap::new(), &ed.text, 1.0, f32::INFINITY);
            sizes = job.sections.iter().map(|section| section.format.font_id.size).collect();
        })
        .textures_delta
        .clear();
        assert!(sizes.len() >= 3, "a section for each word: {sizes:?}");
        assert!(sizes.iter().all(|size| (size - 11.0).abs() < 0.05), "every word at the phrase's 11 pt: {sizes:?}");
    }

    #[test]
    fn a_refused_paragraph_stays_open_with_its_text() {
        let (mut app, mut ed) = preview_app();
        ed.text = "Text preview".into();
        ed.page = 9;
        app.views[0].session.line_editor = Some(ed.clone());

        assert!(!app.commit_typing_in(&egui::Context::default(), app.views[0].id));
        assert_eq!(app.views[0].session.line_editor, Some(ed), "the paragraph keeps its unsaved text");
    }

    #[test]
    fn text_background_is_cached_without_editing_and_released_on_cancel() {
        let (app, ed) = preview_app();
        let doc = app.session.get(app.views[0].id).unwrap();
        let source = doc.bytes.clone();
        let generation = doc.edit_generation();
        let ctx = egui::Context::default();
        ctx.begin_pass(egui::RawInput::default());
        let store = background::background_store(&ctx);
        let key = (generation, 0, TextTarget::Block(0));
        let mut background = TextBackground::default();
        for _ in 0..100 {
            background.prepare(&ctx, doc, Some(&ed), None, 1.0);
            if background.ready(0, 0) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(background.ready(0, 0));
        assert!(!background.pending());
        let revision = Revision::new(background.tag.unwrap());
        let TextureState::Ready(texture) = store.state(&ctx, &key, revision) else { panic!("the raster is in the store") };
        background.prepare(&ctx, doc, Some(&ed), None, 1.0);
        let TextureState::Ready(again) = store.state(&ctx, &key, revision) else { panic!("the raster stays in the store") };
        assert_eq!(again.id, texture.id, "a second prepare reuses the texture");
        assert_eq!(doc.bytes, source);
        assert_eq!(doc.edit_generation(), generation);
        assert!(!doc.dirty && doc.can_undo().is_none());
        background.prepare(&ctx, doc, None, None, 1.0);
        assert!(!background.ready(0, 0), "released when the paragraph closes");
        assert_eq!(store.state(&ctx, &key, revision), TextureState::Missing, "the store let go of the raster");
        ctx.end_pass().textures_delta.clear();
    }

    #[test]
    fn the_editing_background_stays_sharp_on_a_zoomed_page() {
        // While a paragraph is open, the page around it is drawn from this one raster: it is
        // asked for at the tiling threshold, not the 2048-pixel backdrop side, which went soft
        // beyond about 1.2x on a Retina display.
        let (app, ed) = preview_app();
        let doc = app.session.get(app.views[0].id).unwrap();
        let page = &doc.info.pages[0];
        let ctx = egui::Context::default();
        ctx.begin_pass(egui::RawInput { max_texture_side: Some(16384), ..Default::default() });
        let mut background = TextBackground::default();
        background.prepare(&ctx, doc, Some(&ed), None, 8.0);
        let expected = 8.0f32.min(crate::canvas::TILE_THRESHOLD / page.width.max(page.height));
        assert!(expected > crate::canvas::BASE_SIDE / page.width.max(page.height), "the test page needs the larger side");
        assert_eq!(background.tag, Some((expected * 1000.0) as u64));
        // A GPU that can't hold such a texture caps it.
        ctx.end_pass().textures_delta.clear();
        ctx.begin_pass(egui::RawInput { max_texture_side: Some(2048), ..Default::default() });
        let mut small = TextBackground::default();
        small.prepare(&ctx, doc, Some(&ed), None, 8.0);
        assert_eq!(small.tag, Some(((2048.0 / page.width.max(page.height)) * 1000.0) as u64));
        ctx.end_pass().textures_delta.clear();
    }

    #[test]
    fn pale_text_is_edited_on_a_dark_box() {
        // #913: white text from a coloured banner was typed onto a white box and vanished.
        for pale in [Color32::WHITE, Color32::from_rgb(0xFF, 0xFF, 0x00), Color32::from_gray(0xE0), Color32::from_rgb(0xFF, 0xA5, 0x00)] {
            assert_eq!(editor_fill(pale), DARK_EDITOR_FILL, "{pale:?}");
            assert!(contrast(pale, editor_fill(pale)) >= 4.5, "{pale:?} is readable");
        }
        // Ordinary dark or saturated text keeps the white box.
        for dark in [Color32::BLACK, Color32::from_rgb(0x1F, 0x2A, 0x6B), Color32::from_rgb(0xC0, 0x00, 0x00), Color32::from_gray(0x60)] {
            assert_eq!(editor_fill(dark), Color32::WHITE, "{dark:?}");
        }
    }

    #[test]
    fn superscript_and_subscript_conversion() {
        use halopdf_engine::text_script::Script;
        let (mut text, mut selection) = ("E = mc2".to_string(), Some(TextSelection::new(6, 7)));
        assert!(toggle_script(&mut text, &mut selection, Script::Super));
        assert_eq!((text.as_str(), selection), ("E = mc²", Some(TextSelection::new(6, 7))), "the selection follows the converted character");
        assert!(toggle_script(&mut text, &mut selection, Script::Super));
        assert_eq!((text.as_str(), selection), ("E = mc2", Some(TextSelection::new(6, 7))));
        // A backwards selection keeps its caret at the start.
        let (mut text, mut backwards) = ("a2b".to_string(), Some(TextSelection::new(2, 1)));
        assert!(toggle_script(&mut text, &mut backwards, Script::Super));
        assert_eq!(backwards, Some(TextSelection::new(2, 1)));

        // No selection: the whole text. H and O have no subscript form, and it still toggles back.
        let (mut text, mut none) = ("H2O".to_string(), None);
        assert!(toggle_script(&mut text, &mut none, Script::Sub));
        assert_eq!((text.as_str(), none), ("H₂O", None));
        assert!(toggle_script(&mut text, &mut none, Script::Sub));
        assert_eq!(text, "H2O");
    }

    /// An editor open on `text`, with nothing changed.
    fn editor_of(text: &str) -> LineEditor {
        LineEditor {
            page: 0,
            block: 0,
            text: text.to_owned(),
            original: text.to_owned(),
            rect: egui::Rect::ZERO,
            slant: Slant::default(),
            turn: TextTurn::default(),
            source_rect: [0.0; 4],
            max_width: 100.0,
            overflow: false,
            selection: None,
            font_resource: None,
            font_file: None,
            font_name: None,
            form: Default::default(),
            typing: None,
            typed: Vec::new(),
            source: None,
            multiline: false,
            size: 12.0,
            family_chosen: false,
            ran_over: Vec::new(),
            crowded: Crowded::default(),
            size_chosen: false,
            color_chosen: false,
            size_step: None,
            focus: true,
            look: halopdf_engine::AddedText::default(),
            look0: halopdf_engine::AddedText::default(),
            extras: Extras::default(),
            extras0: Extras::default(),
            history: TypingHistory::new(Typed::of(text.into(), None, Vec::new())),
            by_word: None,
            make_room: false,
            offer: None,
            alone: true,
        }
    }

    /// Words typed into the first of two paragraphs wrap it once more. All rows below go down by one, and the space between
    /// the paragraphs stays between them.
    #[test]
    fn a_draft_keeps_the_space_between_its_paragraphs() {
        let rows = [
            (180, "The committee met on Monday to read the"),
            (166, "report of the year."),
            (147, "Then it was decided to read it again"),
            (133, "on Tuesday."),
        ];
        let streams = rows.map(|(y, row)| format!("BT /F1 14 Tf 20 {y} Td ({row}) Tj ET"));
        let mut session = halopdf_engine::Session::new();
        let bytes = std::sync::Arc::new(page_of(&streams.each_ref().map(String::as_str)));
        let id = session.open("rows.pdf", None, bytes, None).unwrap();
        let (block, lines) = (session.get(id).unwrap().text_blocks(0).remove(0), session.get(id).unwrap().text_lines(0));
        assert_eq!(block.rows.len(), 4, "{block:?}");
        let mut h = egui_kittest::Harness::new_ui(|_| {});
        crate::fonts::ui_fonts(crate::i18n::Lang::EN).install(&h.ctx);
        h.run_steps(2);
        let mut ed = editor_of(&block.editor_text);
        ed.look = look_of(&block);
        ed.look0 = ed.look.clone();
        let width = (block.rect[2] - block.rect[0]) as f32 + 2.0;
        ed.source = Some((block, Arc::new(lines)));
        let steps = |ed: &LineEditor| -> Vec<f32> {
            let galley = editor_galley(&h.ctx, ed, &Default::default(), &ed.text, 1.0, width);
            galley.rows.windows(2).map(|pair| (pair[1].pos.y - pair[0].pos.y).round()).collect()
        };
        assert_eq!(steps(&ed), [14.0, 19.0, 14.0]);
        ed.text = ed.text.replace("Monday", "Monday and on Friday");
        assert_eq!(steps(&ed), [14.0, 14.0, 19.0, 14.0]);
    }

    #[test]
    fn value_based_line_spacing_in_style() {
        let mut ed = editor_of("Paragraph text");
        ed.extras = Extras { line_spacing: 1.33, underline: true, ..Default::default() };
        let style = ed.style();
        assert_eq!(style.line_spacing, Some(1.33));
        assert_eq!(style.underline, Some(true));
    }
}
