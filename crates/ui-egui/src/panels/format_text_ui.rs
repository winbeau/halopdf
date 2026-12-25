//! Format text: the font; size, colour and alignment; bold, italic, underline, superscript and subscript; line and paragraph
//! spacing; horizontal scale and character spacing, of a paragraph being edited or of added text. The ribbon's Home tab has
//! the controls ([`ribbon`]), the Edit a PDF pane the numbers it has no room for ([`pane`]), and the keys are Word's
//! ([`keys`]). Format painter gives the format of one text to another ([`painter`]), and the font list shows on the page what
//! it is on ([`preview`]).
//!
//! This module maps the controls' values from the thing being formatted ([`values`]) and their changes back onto it
//! ([`apply`]), and says what a text can't take ([`unsupported`]).

use std::ops::RangeInclusive;

use halopdf_behavior::EditEvent;
use halopdf_engine::text_script::Script;
use halopdf_engine::{AddedText, FontFamily, TextAlign};
#[cfg(not(target_arch = "wasm32"))]
use halopdf_font_manager::picker::HostFontRow;
use halopdf_text::ui::character::{
    BaselinePosition, CharacterChange, CharacterValues, FormatControl, FormatTextChange, LineSpacing, ParagraphChange, ParagraphValues,
    TextAlign as PanelAlign,
};
use halopdf_theme::Rgba;

use crate::HaloPdfApp;
use crate::content_ui::TextDraft;
use crate::edit_text_ui::{Extras, LineEditor};
use format::Format;

#[path = "format_text_ui/change.rs"]
pub(crate) mod change;
#[path = "format_text_ui/chosen.rs"]
pub(crate) mod chosen;
#[path = "format_text_ui/format.rs"]
pub(crate) mod format;
#[path = "format_text_ui/keys.rs"]
pub(crate) mod keys;
#[path = "format_text_ui/names.rs"]
mod names;
#[path = "format_text_ui/painter.rs"]
pub(crate) mod painter;
#[path = "format_text_ui/pane.rs"]
pub(crate) mod pane;
#[cfg(not(target_arch = "wasm32"))]
#[path = "format_text_ui/preview.rs"]
pub(crate) mod preview;
#[path = "format_text_ui/ribbon.rs"]
pub(crate) mod ribbon;
#[path = "format_text_ui/room.rs"]
pub(crate) mod room;
#[path = "format_text_ui/sample.rs"]
pub(crate) mod sample;

/// A font picked in the font row. The caller applies it, since keeping the paragraph's own font
/// also means restoring the family it started with.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum FontPick {
    /// The fonts the paragraph already uses.
    KeepSource,
    /// One of the page's fonts, by resource name.
    Resource(String),
    /// A standard family.
    Family(FontFamily),
    /// Load font…: pick a font file.
    Load,
    /// Reload: look for installed fonts again.
    Reload,
}

/// The standard families, in the order the font row lists them.
const STANDARD: [FontFamily; 3] = [FontFamily::Helvetica, FontFamily::Times, FontFamily::Courier];

impl FontPick {
    /// The key the font picker reports when the host row of this pick is run.
    fn key(&self) -> String {
        match self {
            FontPick::KeepSource => "keep".to_string(),
            FontPick::Resource(resource) => format!("res:{resource}"),
            FontPick::Family(family) => format!("std:{}", family.label()),
            FontPick::Load => "load".to_string(),
            FontPick::Reload => "reload".to_string(),
        }
    }

    /// The pick a host row's key names; `None` for a key this module did not make.
    pub(crate) fn from_key(key: &str) -> Option<FontPick> {
        match key {
            "keep" => Some(FontPick::KeepSource),
            "load" => Some(FontPick::Load),
            "reload" => Some(FontPick::Reload),
            _ => {
                if let Some(resource) = key.strip_prefix("res:") {
                    return Some(FontPick::Resource(resource.to_string()));
                }
                let label = key.strip_prefix("std:")?;
                STANDARD.into_iter().find(|f| f.label() == label).map(FontPick::Family)
            }
        }
    }
}

/// Which target a colour answer applies to, named when the swatch was clicked: the picker answers on a later
/// pass, when the panel's own target value is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Recolour {
    /// The open paragraph.
    Paragraph,
    /// The box being typed.
    Draft,
    /// The selected added text, by page and place among that page's added content.
    Added(usize, usize),
    /// The style the next text gets.
    Armed,
}

/// Applies the colour a picker answered to what it was asked for, as one change.
fn recolour(ctx: &egui::Context, app: &mut HaloPdfApp, view: usize, which: Recolour, color: halopdf_theme::Srgba) {
    let rgb = [color.r, color.g, color.b].map(f64::from);
    match which {
        Recolour::Paragraph => match current(app).filter(|now| now.view == view).map(|now| now.target) {
            Some(Target::Paragraph(mut ed)) => {
                ed.choose_color(rgb);
                app.format_open_text(ctx, view, *ed);
            }
            Some(Target::Several(mut all)) => {
                all.iter_mut().for_each(|ed| ed.choose_color(rgb));
                app.format_several(ctx, view, all.into_iter().map(LineEditor::with_its_edit).collect());
            }
            _ => {}
        },
        Recolour::Draft => {
            if let Some(mut style) = app.views.get(view).and_then(|v| v.session.content.draft.as_ref()).map(|d| d.style.clone()) {
                style.set_color(rgb);
                app.restyle_draft(ctx, view, style);
            }
        }
        Recolour::Added(page, index) => {
            let current = app.views.get(view).and_then(|v| app.session.get(v.id)).and_then(|doc| {
                match &doc.added().iter().filter(|a| a.page == page).nth(index)?.content {
                    halopdf_engine::AddedContent::Text(text) => Some(text.clone()),
                    _ => None,
                }
            });
            if let Some(mut style) = current {
                style.set_color(rgb);
                // A gray or CMYK ink the new colour no longer shows goes with it (#6440).
                style.drop_stale_ink();
                if app
                    .apply_edit(ctx, halopdf_engine::Edit::UpdateContent { page, index, content: halopdf_engine::AddedContent::Text(style.clone()) })
                {
                    app.text_font_page = style.font_resource.as_ref().map(|_| (app.views[view].id, page));
                    app.text_style = AddedText { text: String::new(), rect: [0.0; 4], aligns: Vec::new(), ..style };
                }
            }
        }
        Recolour::Armed => {
            app.text_style.set_color(rgb);
            app.text_style.drop_stale_ink();
        }
    }
}

/// What Format text formats.
pub(crate) enum Target {
    /// The paragraph open in the editor of the active view, with its look and spacing, or the one with the text selected on
    /// the page ([`chosen`]).
    Paragraph(Box<LineEditor>),
    /// Several paragraphs with text selected on the page, and what each has of it.
    Several(Vec<LineEditor>),
    /// The box of added text being typed.
    Draft(Box<TextDraft>),
    /// The selected added text: its page, its place among that page's added content, and its style.
    Added {
        /// The page.
        page: usize,
        /// The item's place among the page's added content.
        index: usize,
        /// The text's style as the page has it.
        text: AddedText,
    },
    /// Add text is armed: the style the next text gets.
    Armed(AddedText),
}

impl Target {
    /// What a colour picked for this target applies to.
    fn recolour(&self) -> Recolour {
        match self {
            Target::Paragraph(_) | Target::Several(_) => Recolour::Paragraph,
            Target::Draft(_) => Recolour::Draft,
            Target::Added { page, index, .. } => Recolour::Added(*page, *index),
            Target::Armed(_) => Recolour::Armed,
        }
    }

    /// The look the panel shows and changes.
    pub(crate) fn look(&self) -> &AddedText {
        match self {
            Target::Paragraph(ed) => &ed.look,
            Target::Several(all) => all.first().map_or(&PLAIN, |ed| &ed.look),
            Target::Draft(draft) => &draft.style,
            Target::Added { text, .. } | Target::Armed(text) => text,
        }
    }

    /// The spacing a paragraph has beyond the look; added text has none.
    fn extras(&self) -> Option<&Extras> {
        match self {
            Target::Paragraph(ed) => Some(&ed.extras),
            Target::Several(all) => all.first().map(|ed| &ed.extras),
            _ => None,
        }
    }

    /// The paragraphs of the page it is.
    pub(crate) fn paragraphs_of_page(&self) -> &[LineEditor] {
        match self {
            Target::Paragraph(ed) => std::slice::from_ref(&**ed),
            Target::Several(all) => all,
            Target::Draft(_) | Target::Added { .. } | Target::Armed(_) => &[],
        }
    }

    /// Why the letters picked, or those typed next, can't have a format of their own.
    fn letters_stay(&self) -> Option<&'static str> {
        self.paragraphs_of_page().iter().find_map(letters_stay)
    }

    /// The text being typed in, for the alignment and script buttons; none for text that is not open.
    fn paragraphs(&self) -> Option<Paragraphs<'_>> {
        match self {
            Target::Paragraph(ed) => Some(Paragraphs { text: &ed.text, selection: part_of(ed), tidy: false, one: ed.is_one_paragraph() }),
            Target::Draft(draft) => {
                let selection = draft.selection.as_ref().map(|s| crate::edit_text_ui::selected_bytes(&draft.text, s));
                Some(Paragraphs { text: &draft.text, selection, tidy: true, one: false })
            }
            // Each is aligned as a whole, or what is selected of its paragraphs.
            Target::Several(all) => all.first().map(|ed| Paragraphs { text: &ed.text, selection: part_of(ed), tidy: false, one: true }),
            Target::Added { .. } | Target::Armed(_) => None,
        }
    }
}

/// Why the letters picked in `ed`, or those typed next, can't have a format of their own.
fn letters_stay(ed: &LineEditor) -> Option<&'static str> {
    if ed.at_caret() && ed.over_scan() {
        return Some(tl!("What you type on a scan looks like the scan. Select text to change its format."));
    }
    let some = ed.at_caret() || part_of(ed).is_some();
    (some && ed.only_as_a_whole()).then(|| tl!("Text that is turned or runs from right to left has one format. Select all of it to change that."))
}

/// The look of text that isn't there.
static PLAIN: std::sync::LazyLock<AddedText> = std::sync::LazyLock::new(AddedText::default);

/// What Format text formats now, with what its controls need to show it.
pub(crate) struct Current {
    /// The view it is in.
    pub view: usize,
    pub target: Target,
    /// How the text is set.
    pub format: Format,
    /// The fonts of its page, by resource and face.
    pub sources: Vec<(String, String)>,
}

impl Current {
    fn of(view: usize, mut target: Target, sources: Vec<(String, String)>) -> Self {
        let format = Format::of(&target, &sources);
        // A pick is told by how it differs from what the letters have.
        match &mut target {
            Target::Paragraph(ed) => ed.sync(&format),
            Target::Several(all) => all.iter_mut().for_each(|ed| ed.sync(&Format::of_paragraph(ed, &sources))),
            Target::Draft(_) | Target::Added { .. } | Target::Armed(_) => {}
        }
        Current { view, target, format, sources }
    }
}

/// Whether there is text for Format text to format ([`current`]).
pub(crate) fn has_text(app: &HaloPdfApp) -> bool {
    if app.quick_tool == crate::QuickTool::AddText {
        return true;
    }
    let Some((view, id)) = app.active_ids() else { return false };
    let Some(session) = app.views.get(view).map(|view| &view.session) else { return false };
    let selected = || {
        let (page, index) = session.content.selected?;
        let item = app.session.get(id)?.added().iter().filter(|added| added.page == page).nth(index)?;
        matches!(item.content, halopdf_engine::AddedContent::Text(_)).then_some(())
    };
    session.line_editor.is_some()
        || session.content.draft.is_some()
        || selected().is_some()
        || matches!(chosen::of(app, view), Some(chosen::Chosen::Text(_)))
}

/// What Format text formats now: the paragraph open in the editor, the added text being typed, the added text selected,
/// the text selected on the page, or, while Add text is armed, the style the next text gets. `None` when there is no text to format.
pub(crate) fn current(app: &HaloPdfApp) -> Option<Current> {
    let armed = app.quick_tool == crate::QuickTool::AddText;
    let page_fonts = |view: usize, page: usize, choice_only: bool| -> Vec<(String, String)> {
        let fonts = app.views.get(view).and_then(|v| app.session.get(v.id)).map(|d| d.text_editor_fonts(page)).unwrap_or_default();
        fonts.into_iter().filter(|f| choice_only || !f.choice_only).map(|f| (f.resource, f.face)).collect()
    };
    let mut now = found(app, armed, page_fonts)?;
    // They are looked for by the names the file has, and shown by those people know.
    now.format.font = now.format.font.map(|name| names::family(app, name));
    now.sources.iter_mut().for_each(|(_, face)| *face = names::face(app, std::mem::take(face)));
    Some(now)
}

/// The paragraphs `all` with text selected on the page, as what Format text formats.
fn selected_target(all: &[LineEditor]) -> Target {
    match all {
        [ed] => Target::Paragraph(Box::new(ed.clone())),
        all => Target::Several(all.to_vec()),
    }
}

/// [`current`], its fonts by the names the file has for them.
fn found(app: &HaloPdfApp, armed: bool, page_fonts: impl Fn(usize, usize, bool) -> Vec<(String, String)>) -> Option<Current> {
    let Some((view, id)) = app.active_ids() else {
        let target = Target::Armed(AddedText { font_resource: None, ..app.text_style.clone() });
        return armed.then(|| Current::of(0, target, Vec::new()));
    };
    let shown = app.views.get(view)?;
    if let Some(ed) = shown.session.line_editor.clone() {
        let sources = page_fonts(view, ed.page, true);
        return Some(Current::of(view, Target::Paragraph(Box::new(ed)), sources));
    }
    if let Some(draft) = shown.session.content.draft.clone() {
        let sources = page_fonts(view, draft.page, false);
        return Some(Current::of(view, Target::Draft(Box::new(draft)), sources));
    }
    if let Some((page, index)) = shown.session.content.selected
        && let Some(added) = app.session.get(id).and_then(|doc| doc.added().iter().filter(|a| a.page == page).nth(index).cloned())
    {
        match added.content {
            halopdf_engine::AddedContent::Text(text) => {
                return Some(Current::of(view, Target::Added { page, index, text }, page_fonts(view, page, false)));
            }
            // A picture has a panel of its own.
            halopdf_engine::AddedContent::Image(_) => return None,
        }
    }
    if let Some(chosen::Chosen::Text(all)) = chosen::of(app, view) {
        let sources = all.first().map_or_else(Vec::new, |ed| page_fonts(view, ed.page, true));
        return Some(Current::of(view, selected_target(all), sources));
    }
    if !armed {
        return None;
    }
    let page = shown.current();
    let mut style = app.text_style.clone();
    // A document font is its page's.
    if Some((id, page)) != app.text_font_page {
        style.font_resource = None;
    }
    Some(Current::of(view, Target::Armed(style), page_fonts(view, page, false)))
}

/// Text being typed in, for the alignment buttons: with some of it selected, they show and set the
/// alignment of the paragraphs (lines between `\n`s) the selection touches; with none, the box's.
pub(crate) struct Paragraphs<'a> {
    pub text: &'a str,
    /// A byte range of `text`; empty or `None` is nothing selected.
    pub selection: Option<std::ops::Range<usize>>,
    /// The box's own alignment is known (added text), so a paragraph set to it keeps no entry of its
    /// own. An edited paragraph's alignment is only guessed from where its rows sit: its rows keep
    /// every alignment set.
    pub tidy: bool,
    /// All of the text is one paragraph, which is aligned as a whole whatever of it is selected.
    pub one: bool,
}

impl Paragraphs<'_> {
    /// The paragraphs a selection touches, or `None` with nothing selected.
    fn selected(&self) -> Option<std::ops::RangeInclusive<usize>> {
        self.selection.clone().filter(|r| !r.is_empty() && !self.one).map(|r| halopdf_engine::paragraph_align::selected(self.text, r))
    }

    /// The alignment the buttons show: the first selected paragraph's, or the box's.
    fn shown(&self, look: &AddedText) -> TextAlign {
        self.selected().map_or(look.align, |which| look.paragraph_align(*which.start()))
    }

    /// `align` picked: for the selected paragraphs, or the whole box (dropping theirs).
    fn choose(&self, look: &mut AddedText, align: TextAlign) {
        if !self.tidy && self.selected().is_some() {
            return;
        }
        match self.selected() {
            Some(which) => {
                let count = halopdf_engine::paragraph_align::count(self.text);
                look.aligns = halopdf_engine::paragraph_align::set(&look.aligns, count, which, align, self.tidy.then_some(look.align));
            }
            None => {
                look.align = align;
                look.aligns.clear();
            }
        }
    }
}

pub(crate) const SIZES: [f64; 16] = [4.0, 6.0, 8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 36.0, 48.0, 72.0];

/// The size one step up or down from `now`: the next one listed.
pub(crate) fn next_size(now: f64, up: bool) -> Option<f64> {
    if up { SIZES.into_iter().find(|size| *size > now + 0.01) } else { SIZES.into_iter().rev().find(|size| *size < now - 0.01) }
}

/// The line spacings that can be typed, as a multiple of the size.
pub(crate) const LINE_SPACING_RANGE: RangeInclusive<f64> = 0.5..=5.0;
const LINE_SPACINGS: [f64; 7] = [1.0, 1.15, 1.2, 1.5, 2.0, 2.5, 3.0];
const CHAR_SPACINGS: [f64; 8] = [-1.0, -0.5, 0.0, 0.5, 1.0, 2.0, 3.0, 5.0];
/// What can be typed: horizontal scale in percent, character spacing in points.
pub(crate) const SCALE_RANGE: std::ops::RangeInclusive<f64> = 10.0..=400.0;
pub(crate) const CHAR_SPACING_RANGE: std::ops::RangeInclusive<f64> = -5.0..=50.0;
/// The paragraph spacings the field's menu offers, in points.
const PARAGRAPH_SPACINGS: [f64; 5] = [0.0, 6.0, 12.0, 18.0, 24.0];
/// The space between paragraphs the engine takes, in points: the bound the field shows and `apply` enforces.
pub(crate) const PARAGRAPH_SPACING_RANGE: std::ops::RangeInclusive<f64> = 0.0..=72.0;
/// The sizes the engine takes, in points: the bound the size field shows and `apply` enforces.
pub(crate) const SIZE_RANGE: RangeInclusive<f64> = 1.0..=500.0;

/// What the panel shows for a [`Target`].
pub(crate) struct Values {
    /// The character controls.
    pub character: CharacterValues,
    /// The paragraph controls.
    pub paragraph: ParagraphValues,
    /// The line spacing; `None` for none (added text).
    pub line_spacing: Option<LineSpacing>,
    /// The host font row the font field shows as current; `None` while an installed family or a mix is.
    pub font: Option<FontPick>,
}

/// A colour as the panel's swatch holds it.
fn rgba(color: [f64; 3]) -> Rgba {
    let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Rgba([byte(color[0]), byte(color[1]), byte(color[2]), 255])
}

pub(crate) fn panel_align(align: TextAlign) -> PanelAlign {
    match align {
        TextAlign::Left => PanelAlign::Left,
        TextAlign::Center => PanelAlign::Center,
        TextAlign::Right => PanelAlign::Right,
        TextAlign::Justify => PanelAlign::JustifyLeft,
    }
}

fn engine_align(align: PanelAlign) -> TextAlign {
    match align {
        PanelAlign::Left => TextAlign::Left,
        PanelAlign::Center => TextAlign::Center,
        PanelAlign::Right => TextAlign::Right,
        _ => TextAlign::Justify,
    }
}

/// The values the panel shows for `target`, set as `format` says: what differs in the selection is empty. The spacing and
/// the scale are what was picked. `sources` are the page's fonts.
pub(crate) fn values(target: &Target, format: &Format, sources: &[(String, String)]) -> Values {
    let look = target.look();
    let mut character = CharacterValues::default();
    let shown_font = format.font.clone();
    character.family = shown_font.clone();
    character.size = format.text.size.map(|s| s as f32);
    character.color = format.text.color.map(rgba);
    character.faux_bold = format.text.bold;
    character.faux_italic = format.text.italic;
    character.underline = format.text.underline;
    character.strikethrough = format.text.strike;
    character.position = Some(format.script);
    character.horizontal_scale = format.text.scale.map(|scale| scale as f32);
    character.char_spacing = format.text.char_spacing.map(|points| points as f32);

    let mut paragraph = ParagraphValues::default();
    paragraph.align = Some(panel_align(format.align));
    paragraph.space_after = Some(format.paragraph_spacing as f32);

    // A spacing of 0 is the paragraph's own.
    let line_spacing = format.line_spacing.map(|times| if times == 0.0 { LineSpacing::Auto } else { LineSpacing::Multiple(times as f32) });
    let font = match (target, shown_font) {
        (Target::Paragraph(_) | Target::Several(_), Some(shown)) => {
            if shown == tl!("Keep source fonts") {
                Some(FontPick::KeepSource)
            } else if let Some((resource, _)) = sources.iter().find(|(own, face)| {
                // The row of a bold font says so, and the box leaves it to the button.
                *face == shown || face.starts_with(&shown) && format.text.font.as_ref().is_some_and(|(resource, _)| resource == own)
            }) {
                Some(FontPick::Resource(resource.clone()))
            } else {
                STANDARD.into_iter().find(|f| f.label() == shown).map(FontPick::Family)
            }
        }
        (Target::Paragraph(_) | Target::Several(_), None) => None,
        _ => match &look.font_resource {
            Some(resource) if sources.iter().any(|(res, _)| res == resource) => Some(FontPick::Resource(resource.clone())),
            _ => Some(FontPick::Family(look.family)),
        },
    };
    Values { character, paragraph, line_spacing, font }
}

/// The controls `target` can't apply, each with why: underline, line and paragraph spacing and scale for added text; bold and
/// italic when added text uses an explicit document font; superscript and subscript for text that is not open for typing;
/// alignment of a part of the paragraphs of a scan.
pub(crate) fn unsupported(target: &Target) -> Vec<(FormatControl, &'static str)> {
    let not_yet = tl!("This isn't available for the selected text yet");
    let mut out = Vec::new();
    let paragraphs = target.paragraphs();
    if let Some(why) = target.letters_stay() {
        out.extend(LETTERS.map(|control| (control, why)));
    }
    // Strikethrough goes with it ([`ribbon`]): the two are drawn and told alike.
    out.extend(no_lines(target).map(|why| (FormatControl::Underline, why)));
    if target.extras().is_none() {
        out.extend([FormatControl::LineSpacing, FormatControl::ParagraphSpacing, FormatControl::HorizontalScale].map(|control| (control, not_yet)));
    }
    if target.paragraphs_of_page().is_empty() && target.look().font_resource.is_some() {
        out.extend([
            (FormatControl::Bold, tl!("Bold is determined by the selected document font")),
            (FormatControl::Italic, tl!("Italic is determined by the selected document font")),
        ]);
    }
    if paragraphs.is_none() {
        out.extend([(FormatControl::Superscript, not_yet), (FormatControl::Subscript, not_yet)]);
    }
    let part_of_several = |ed: &LineEditor| part_of(ed).is_some_and(|part| !part.is_empty()) && !ed.is_one_paragraph() && !ed.aligns_alone();
    let alone = |ed: &LineEditor| ed.aligns_alone();
    if paragraphs.is_some_and(|p| !p.tidy && p.selected().is_some() && !target.paragraphs_of_page().iter().any(alone))
        || target.paragraphs_of_page().iter().any(part_of_several)
    {
        out.push((FormatControl::Align, not_yet));
    }
    out
}

/// The controls that are for letters.
const LETTERS: [FormatControl; 10] = [
    FormatControl::Font,
    FormatControl::Size,
    FormatControl::Color,
    FormatControl::Bold,
    FormatControl::Italic,
    FormatControl::Underline,
    FormatControl::Superscript,
    FormatControl::Subscript,
    FormatControl::HorizontalScale,
    FormatControl::CharSpacing,
];

/// Why `target` can't be underlined or struck through.
fn no_lines(target: &Target) -> Option<&'static str> {
    match target {
        Target::Paragraph(ed) => ed.over_scan().then(|| tl!("Text on a scan can't be underlined or struck through yet")),
        Target::Several(_) => None,
        _ => Some(tl!("Added text can't be underlined or struck through yet")),
    }
}

/// The part of the open paragraph that is selected, as bytes of its text; all of it is the paragraph itself.
fn part_of(ed: &LineEditor) -> Option<std::ops::Range<usize>> {
    ed.selection.as_ref().map(|s| crate::edit_text_ui::selected_bytes(&ed.text, s)).filter(|range| *range != (0..ed.text.len()))
}

/// Rows of the font picker under one heading.
#[cfg(not(target_arch = "wasm32"))]
type FontRows = (Option<&'static str>, Vec<HostFontRow>);

/// How the name starts of a font that the app brings and every page is offered beside its own.
#[cfg(not(target_arch = "wasm32"))]
const BUNDLED: &str = "builtin:";

/// The rows the font picker lists between the recent families and all of them, as groups of rows: the page's fonts and `Keep
/// source fonts` (when `keep_source`, i.e. editing an existing paragraph), then the standard three, then `Load font…`,
/// `Reload` and what the installed-font scan found. The caller borrows each group's rows into a `HostFontGroup`. `current` is
/// the key of the row that is current, `found` whether the scan found any; `None` while it runs.
#[cfg(not(target_arch = "wasm32"))]
fn font_rows(sources: &[(String, String)], (keep_source, current): (bool, Option<&str>), found: Option<bool>) -> Vec<FontRows> {
    let mut page: Vec<HostFontRow> = Vec::new();
    let mut standard: Vec<HostFontRow> = STANDARD.into_iter().map(|f| HostFontRow::face(FontPick::Family(f).key(), f.label(), None)).collect();
    for (resource, face) in sources.iter().filter(|(r, _)| !r.starts_with("PCApproved")) {
        let key = FontPick::Resource(resource.clone()).key();
        if resource.starts_with(BUNDLED) {
            // It comes with the app, whatever the page has.
            standard.push(HostFontRow::face(key, face.clone(), None));
            continue;
        }
        // A page can have a font in several parts, each with letters the others lack. A paragraph takes its letters from
        // any of them, so one is enough for it: the one it is in, if it is.
        match page.iter_mut().find(|row| keep_source && row.name.as_str() == face) {
            Some(row) if current == Some(&key) => row.key = key,
            Some(_) => {}
            None => page.push(HostFontRow::face(key, face.clone(), None)),
        }
    }
    if keep_source {
        page.push(HostFontRow::action(FontPick::KeepSource.key(), tl!("Keep source fonts").to_string()));
    }
    let mut more = vec![
        HostFontRow::action(FontPick::Load.key(), tl!("Load font…").to_string()),
        HostFontRow::action(FontPick::Reload.key(), tl!("Reload").to_string()),
    ];
    match found {
        None => more.push(HostFontRow::notice(tl!("Finding document fonts…").to_string())),
        Some(false) => more.push(HostFontRow::notice(tl!("No openly licensed document fonts found. Load a font file.").to_string())),
        Some(true) => {}
    }
    let groups: [FontRows; 3] = [(Some(tl!("Fonts on this page")), page), (Some(tl!("Standard fonts")), standard), (None, more)];
    groups.into_iter().filter(|(_, rows)| !rows.is_empty()).collect()
}

/// The face's style as the picker's style rows name it: the face's OpenType subfamily style,
/// else the face without its family's name.
#[cfg(not(target_arch = "wasm32"))]
fn face_style(font: &halopdf_engine::text_fonts::FontFile) -> &str {
    if !font.style.is_empty() {
        &font.style
    } else {
        font.face.strip_prefix(font.family.as_str()).map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&font.face)
    }
}

/// The installed font file of `family`, in `style` when one is given: the face of that style, else the one as bold and as
/// italic as `weight`, else the family's plain face, else its first.
#[cfg(not(target_arch = "wasm32"))]
fn pick_installed<'a>(
    files: &'a [halopdf_engine::text_fonts::FontFile],
    family: &str,
    style: Option<&str>,
    (bold, italic): (bool, bool),
) -> Option<&'a halopdf_engine::text_fonts::FontFile> {
    let of_family = || files.iter().filter(|f| f.family == family || f.family.eq_ignore_ascii_case(family));
    let wanted = style.and_then(|style| of_family().find(|f| face_style(f).eq_ignore_ascii_case(style) || f.face.eq_ignore_ascii_case(style)));
    let weighted = || {
        let named = match (bold, italic) {
            (true, true) => ["Bold Italic", "Bold Oblique"],
            (true, false) => ["Bold", "Bold"],
            (false, true) => ["Italic", "Oblique"],
            (false, false) => ["Regular", "Regular"],
        };
        of_family().find(|f| named.iter().any(|name| face_style(f).eq_ignore_ascii_case(name)))
    };
    let plain = || of_family().find(|f| f.face == f.family || face_style(f).eq_ignore_ascii_case("Regular"));
    wanted.or_else(weighted).or_else(plain).or_else(|| of_family().next())
}

#[cfg(not(target_arch = "wasm32"))]
impl HaloPdfApp {
    /// The file and the face in it of the installed `family`, as [`pick_installed`] picks it. `None` while the installed fonts
    /// are being looked for, and for a family that isn't among them.
    pub(crate) fn installed_face(&mut self, family: &str, style: Option<&str>, weight: (bool, bool)) -> Option<(std::path::PathBuf, u32)> {
        let installed = self.installed_document_fonts(false)?;
        if let Some(file) = pick_installed(&installed.files, family, style, weight) {
            return Some((file.path.clone(), file.face_index));
        }
        // The list names a family as its typographic name says, which its file may not.
        let faces = installed.catalog.styles(family);
        let of = |face: &halopdf_font_catalog::FaceInfo| {
            let path = face.path.as_ref()?;
            installed.files.iter().find(|file| file.path == *path && file.face_index == face.index)
        };
        let wanted = faces.iter().filter(|face| style.is_none_or(|style| face.style.eq_ignore_ascii_case(style)));
        let near =
            |face: &&halopdf_font_catalog::FaceInfo| ((face.weight > 550.0) != weight.0, face.italic != weight.1, (face.weight - 400.0).abs() as u32);
        wanted.filter(|face| of(face).is_some()).min_by_key(near).and_then(of).map(|file| (file.path.clone(), file.face_index))
    }
}

/// What a step of one change leaves for the caller, beyond the look and spacing it changed in place.
enum Special {
    /// Superscript or Subscript, for the selected paragraphs' text.
    Script(Script),
    /// A size to commit, within [`SIZE_RANGE`].
    Size(f64),
    /// A font picked in the font row.
    Font(FontPick),
    /// An installed family picked (a family not among the standard three).
    Family(String),
    /// A style row picked for the family.
    Style(String),
}

/// One change applied to `look` (and `extras`, for a paragraph): what it sets in place, or what it
/// asks of the caller. A value outside what the engine takes changes nothing.
fn step(look: &mut AddedText, extras: Option<&mut Extras>, paragraphs: Option<&Paragraphs<'_>>, change: &FormatTextChange) -> Option<Special> {
    let finite = |v: f32, range: &RangeInclusive<f64>| {
        let v = f64::from(v);
        v.is_finite().then(|| v.clamp(*range.start(), *range.end()))
    };
    match change {
        FormatTextChange::Character(change) => match change {
            CharacterChange::Size(v) => {
                let v = f64::from(*v);
                (v.is_finite() && SIZE_RANGE.contains(&v)).then_some(Special::Size(v))
            }
            CharacterChange::FauxBold(on) => {
                if look.font_resource.is_none() {
                    look.bold = *on;
                }
                None
            }
            CharacterChange::FauxItalic(on) => {
                if look.font_resource.is_none() {
                    look.italic = *on;
                }
                None
            }
            CharacterChange::Underline(on) => {
                if let Some(extras) = extras {
                    extras.underline = *on;
                }
                None
            }
            CharacterChange::Strikethrough(on) => {
                if let Some(extras) = extras {
                    extras.strike = *on;
                }
                None
            }
            CharacterChange::Position(position) => {
                let paragraphs = paragraphs?;
                let on = |script| halopdf_engine::text_script::is_in(paragraphs.text, paragraphs.selection.as_ref(), script);
                match position {
                    BaselinePosition::Superscript => Some(Special::Script(Script::Super)),
                    BaselinePosition::Subscript => Some(Special::Script(Script::Sub)),
                    // Pressing the pressed one: back to plain characters.
                    _ if on(Script::Super) => Some(Special::Script(Script::Super)),
                    _ if on(Script::Sub) => Some(Special::Script(Script::Sub)),
                    _ => None,
                }
            }
            CharacterChange::HorizontalScale(v) => {
                if let (Some(extras), Some(v)) = (extras, finite(*v, &SCALE_RANGE)) {
                    extras.scale = v;
                }
                None
            }
            CharacterChange::CharSpacing(v) => {
                if let Some(v) = finite(*v, &CHAR_SPACING_RANGE) {
                    match extras {
                        Some(extras) => extras.char_spacing = v,
                        None => look.char_spacing = v,
                    }
                }
                None
            }
            CharacterChange::Family(name) => match STANDARD.into_iter().find(|f| f.label() == name) {
                Some(family) => Some(Special::Font(FontPick::Family(family))),
                None => Some(Special::Family(name.clone())),
            },
            CharacterChange::Style(style) => Some(Special::Style(style.clone())),
            _ => None,
        },
        FormatTextChange::HostFont(key) => FontPick::from_key(key).map(Special::Font),
        FormatTextChange::Paragraph(ParagraphChange::Align(align)) => {
            let align = engine_align(*align);
            match paragraphs {
                Some(p) => p.choose(look, align),
                None => {
                    look.align = align;
                    look.aligns.clear();
                }
            }
            None
        }
        FormatTextChange::Paragraph(ParagraphChange::SpaceAfter(space)) => {
            if let (Some(extras), Some(space)) = (extras, finite(*space, &PARAGRAPH_SPACING_RANGE)) {
                extras.paragraph_spacing = space;
            }
            None
        }
        FormatTextChange::LineSpacing(spacing) => {
            if let Some(extras) = extras {
                match spacing {
                    LineSpacing::Auto => extras.line_spacing = 0.0,
                    LineSpacing::Multiple(times) if times.is_finite() && *times > 0.0 => extras.line_spacing = f64::from(*times),
                    _ => {}
                }
            }
            None
        }
        _ => None,
    }
}

/// The changes of one pass that take effect: a gesture's last value (`Commit`) and a one-step pick
/// (`Set`). `Begin`, `Update` and `Cancel` preview nothing; production applies on commit.
fn committed(edits: &[EditEvent<FormatTextChange>]) -> Vec<&FormatTextChange> {
    edits
        .iter()
        .filter_map(|edit| match edit {
            EditEvent::Commit { after, .. } | EditEvent::Set { after, .. } => Some(after),
            _ => None,
        })
        .collect()
}

/// Deferred host actions collected while applying a pass's changes to added text.
#[derive(Default)]
struct AddedFontAction {
    load: bool,
    reload: bool,
    installed_family: Option<String>,
    installed_style: Option<String>,
}

impl AddedFontAction {
    /// Applies a font or size [`Special`] to `style`, recording any host action (picker, reload,
    /// installed font) to run after the style update.
    fn take(&mut self, style: &mut AddedText, special: Special) {
        match special {
            Special::Size(size) => style.size = size,
            Special::Font(pick) => match pick {
                FontPick::KeepSource => style.font_resource = None,
                FontPick::Resource(resource) => {
                    style.font_resource = Some(resource);
                    style.bold = false;
                    style.italic = false;
                }
                FontPick::Family(family) => {
                    style.family = family;
                    style.font_resource = None;
                }
                FontPick::Load => self.load = true,
                FontPick::Reload => self.reload = true,
            },
            Special::Family(name) => self.installed_family = Some(name),
            Special::Style(name) => self.installed_style = Some(name),
            Special::Script(_) => {}
        }
    }

    /// Runs any deferred font picker, installed-font load or rescan for `page`.
    fn finish(self, ctx: &egui::Context, app: &mut HaloPdfApp, page: Option<usize>) {
        if self.load
            && let Some(page) = page
        {
            app.pick_files(crate::files::FilePurpose::TextFont { page }, false);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if self.reload {
                let _ = app.installed_document_fonts(true);
            }
            if let (Some(family), Some(page)) = (self.installed_family, page)
                && let Some((path, face_index)) = app.installed_face(&family, self.installed_style.as_deref(), (false, false))
            {
                app.load_installed_text_font(ctx, page, &path, face_index);
            }
        }
        #[cfg(target_arch = "wasm32")]
        let _ = (ctx, self.reload, self.installed_family, self.installed_style);
    }
}

/// Applies the edits of one pass to `target`: the engine edit that follows is one undoable change
/// (`apply_line_format`, `restyle_draft` or an `UpdateContent`), made only when something changed.
/// Only this pass's own edits are applied, so a second pass in a frame applies nothing again.
pub(crate) fn apply(ctx: &egui::Context, app: &mut HaloPdfApp, view: usize, target: Target, edits: &[EditEvent<FormatTextChange>]) {
    let changes = committed(edits);
    if changes.is_empty() {
        return;
    }
    // An alignment is for the paragraphs that the selection is in, of those that are edited together.
    let align = match changes.as_slice() {
        [FormatTextChange::Paragraph(ParagraphChange::Align(align))] => Some(engine_align(*align)),
        _ => None,
    };
    match target {
        Target::Paragraph(ed) if align.is_some() && ed.aligns_alone() => {
            let ed = app.with_letters_down(ctx, view, *ed);
            let edit = change::align_alone(&ed, align.unwrap_or_default());
            app.change_open_text(ctx, view, ed, edit);
        }
        Target::Paragraph(mut ed) => {
            if apply_paragraph(app, &mut ed, &changes) {
                app.format_open_text(ctx, view, *ed);
            }
        }
        Target::Several(all) => {
            // A font file is asked for once, for all of them.
            let load = |change: &&FormatTextChange| matches!(change, FormatTextChange::HostFont(key) if *key == FontPick::Load.key());
            if let (Some(ed), true) = (all.first(), changes.iter().any(load)) {
                app.pick_files(crate::files::FilePurpose::TextFont { page: ed.page }, false);
                return;
            }
            let changed = all.into_iter().filter_map(|mut ed| match align.filter(|_| ed.aligns_alone()) {
                Some(align) => {
                    let edit = change::align_alone(&ed, align);
                    Some((ed, edit))
                }
                None => apply_paragraph(app, &mut ed, &changes).then(|| ed.with_its_edit()),
            });
            let changed = changed.collect();
            app.format_several(ctx, view, changed);
        }
        Target::Draft(draft) => {
            let page = Some(draft.page);
            let mut style = draft.style.clone();
            let mut toggled = None;
            let mut actions = AddedFontAction::default();
            for change in &changes {
                let paragraphs = Paragraphs {
                    text: &draft.text,
                    selection: draft.selection.as_ref().map(|s| crate::edit_text_ui::selected_bytes(&draft.text, s)),
                    tidy: true,
                    one: false,
                };
                match step(&mut style, None, Some(&paragraphs), change) {
                    Some(Special::Script(script)) => {
                        let mut next = toggled.take().unwrap_or_else(|| (*draft).clone());
                        if crate::edit_text_ui::toggle_script(&mut next.text, &mut next.selection, script) {
                            toggled = Some(next);
                        }
                    }
                    Some(special) => actions.take(&mut style, special),
                    None => {}
                }
            }
            if let Some(next) = toggled
                && let Some(slot) = app.views.get_mut(view)
            {
                slot.session.content.draft = Some(next);
            }
            if style != draft.style {
                app.restyle_draft(ctx, view, style);
            }
            actions.finish(ctx, app, page);
        }
        Target::Added { page, index, text } => {
            let mut style = text.clone();
            let mut actions = AddedFontAction::default();
            for change in &changes {
                if let Some(special) = step(&mut style, None, None, change) {
                    actions.take(&mut style, special);
                }
            }
            if style != text {
                // The reusable style follows the selection only when the edit took, so a refused one adds nothing odd later.
                if app
                    .apply_edit(ctx, halopdf_engine::Edit::UpdateContent { page, index, content: halopdf_engine::AddedContent::Text(style.clone()) })
                {
                    app.text_style = AddedText { text: String::new(), rect: [0.0; 4], aligns: Vec::new(), ..style };
                }
            }
            actions.finish(ctx, app, Some(page));
        }
        Target::Armed(text) => {
            let page = app.views.get(view).map(|v| v.current());
            let mut style = text.clone();
            let mut actions = AddedFontAction::default();
            for change in &changes {
                if let Some(special) = step(&mut style, None, None, change) {
                    actions.take(&mut style, special);
                }
            }
            if style != text {
                app.text_font_page = page.and_then(|p| style.font_resource.as_ref().map(|_| (app.views[view].id, p)));
                app.text_style = style;
            }
            actions.finish(ctx, app, page);
        }
    }
}

/// What the font `resource` of `page` of the document shown is called.
fn page_face(app: &HaloPdfApp, page: usize, resource: &str) -> Option<String> {
    let (_, id) = app.active_ids()?;
    app.session.get(id)?.text_editor_fonts(page).into_iter().find(|font| font.resource == resource).map(|font| font.face)
}

/// The open paragraph's changes applied to its editor; whether anything changed, so the caller
/// applies the paragraph.
fn apply_paragraph(app: &mut HaloPdfApp, ed: &mut LineEditor, changes: &[&FormatTextChange]) -> bool {
    let before = (ed.look.clone(), ed.extras);
    let mut changed = false;
    // An installed family and its style row arrive as two changes of the same pass.
    let mut family = None;
    let mut style = None;
    for change in changes {
        if ed.at_caret()
            && let FormatTextChange::Character(CharacterChange::Position(position)) = change
        {
            ed.type_script(match position {
                BaselinePosition::Superscript => Some(Script::Super),
                BaselinePosition::Subscript => Some(Script::Sub),
                _ => None,
            });
            changed = true;
            continue;
        }
        let special = {
            let paragraphs = Paragraphs { text: &ed.text, selection: part_of(ed), tidy: false, one: ed.is_one_paragraph() };
            step(&mut ed.look, Some(&mut ed.extras), Some(&paragraphs), change)
        };
        match special {
            Some(Special::Size(size)) => {
                ed.choose_size(size);
                changed = true;
            }
            Some(Special::Script(script)) => changed |= crate::edit_text_ui::toggle_script(&mut ed.text, &mut ed.selection, script),
            Some(Special::Font(pick)) => match pick {
                FontPick::KeepSource => {
                    ed.keep_source_font();
                    changed = true;
                }
                FontPick::Resource(resource) => {
                    let name = page_face(app, ed.page, &resource);
                    ed.choose_page_font(resource, name);
                    changed = true;
                }
                FontPick::Family(f) => {
                    ed.choose_family(f);
                    changed = true;
                }
                FontPick::Load => app.pick_files(crate::files::FilePurpose::TextFont { page: ed.page }, false),
                FontPick::Reload => {
                    #[cfg(not(target_arch = "wasm32"))]
                    let _ = app.installed_document_fonts(true);
                }
            },
            Some(Special::Family(name)) => family = Some(name),
            Some(Special::Style(name)) => style = Some(name),
            None => {}
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(family) = family {
        let weight = current(app).map_or((false, false), |now| now.format.weight());
        if let Some((path, face_index)) = app.installed_face(&family, style.as_deref(), weight)
            && let Some(bytes) = app.read_installed_face(&path, face_index)
        {
            changed |= app.give_font(ed, bytes, &family);
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = (family, style);
    changed || (ed.look.clone(), ed.extras) != before
}

#[cfg(test)]
mod tests {
    use std::ops::Range;

    use super::*;

    /// A change as the panel reports a one-step pick.
    fn set(change: FormatTextChange) -> EditEvent<FormatTextChange> {
        EditEvent::set(halopdf_behavior::Mixed::Mixed, change, "Format text".into(), None)
    }

    /// A one-page document with a proper xref table.
    fn one_page_pdf() -> Vec<u8> {
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 300] >>",
            "<< /Type /Page /Parent 2 0 R >>",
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

    /// An app with one added text, "Proof", on page 0.
    fn app_with_text() -> HaloPdfApp {
        let mut app = HaloPdfApp::for_unit_tests();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "a.pdf", None, one_page_pdf()).unwrap();
        let text = AddedText { rect: [20.0, 200.0, 180.0, 220.0], text: "Proof".into(), size: 12.0, ..Default::default() };
        assert!(app.apply_edit(&egui::Context::default(), halopdf_engine::Edit::AddText { page: 0, text }));
        app
    }

    /// The added text as the page has it.
    fn item(app: &HaloPdfApp) -> AddedText {
        match &app.session.get(app.views[0].id).unwrap().added()[0].content {
            halopdf_engine::AddedContent::Text(t) => t.clone(),
            other => panic!("{other:?}"),
        }
    }

    /// How many changes the document has to undo.
    fn undo_depth(app: &HaloPdfApp) -> usize {
        app.session.get(app.views[0].id).unwrap().undo_depth()
    }

    fn open_draft(app: &mut HaloPdfApp) -> TextDraft {
        let stored = item(app);
        let draft = TextDraft::new(0, Some(0), stored.rect, stored.text.clone(), stored);
        app.views[0].session.content.draft = Some(draft.clone());
        draft
    }

    /// The Thai font the app brings was listed under "Fonts on this page" of pages without a Thai letter.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn only_a_pages_own_fonts_are_listed_as_its_fonts() {
        let sources = [("F1".to_owned(), "宋体-简".to_owned()), ("builtin:thai".to_owned(), "Noto Sans Thai".to_owned())];
        let groups = super::font_rows(&sources, (false, None), Some(true));
        let listed = |heading: &str| -> Vec<String> {
            let group = groups.iter().find(|(own, _)| *own == Some(heading));
            group.map(|(_, rows)| rows.iter().map(|row| row.name.as_str().to_owned()).collect()).unwrap_or_default()
        };
        assert_eq!(listed("Fonts on this page"), ["宋体-简"]);
        assert_eq!(listed("Standard fonts").last().map(String::as_str), Some("Noto Sans Thai"));
    }

    #[test]
    fn a_size_pick_makes_one_edit_per_target_and_a_size_outside_1_to_500_none() {
        let size = |v: f32| vec![set(FormatTextChange::Character(CharacterChange::Size(v)))];
        for (name, bad) in [("in range", false), ("zero", true), ("too big", true), ("not a number", true)] {
            let value = match name {
                "in range" => 24.0,
                "zero" => 0.0,
                "too big" => 501.0,
                _ => f32::NAN,
            };
            // Selected added text.
            let mut app = app_with_text();
            let depth = undo_depth(&app);
            let text = item(&app);
            apply(&egui::Context::default(), &mut app, 0, Target::Added { page: 0, index: 0, text }, &size(value));
            assert_eq!(item(&app).size, if bad { 12.0 } else { 24.0 }, "added text, {name}");
            assert_eq!(undo_depth(&app), depth + usize::from(!bad), "one edit for added text, {name}");

            // The box being typed.
            let mut app = app_with_text();
            let depth = undo_depth(&app);
            let draft = open_draft(&mut app);
            apply(&egui::Context::default(), &mut app, 0, Target::Draft(Box::new(draft)), &size(value));
            assert_eq!(item(&app).size, if bad { 12.0 } else { 24.0 }, "draft, {name}");
            assert_eq!(undo_depth(&app), depth + usize::from(!bad), "one edit for the draft, {name}");

            // The style the next text gets.
            let mut app = app_with_text();
            let armed = app.text_style.clone();
            apply(&egui::Context::default(), &mut app, 0, Target::Armed(armed.clone()), &size(value));
            assert_eq!(app.text_style.size, if bad { armed.size } else { 24.0 }, "armed, {name}");

            // A preview of a gesture changes nothing; only its commit does.
            let mut app = app_with_text();
            let text = item(&app);
            let update = EditEvent::update(halopdf_behavior::GestureId::new(1), FormatTextChange::Character(CharacterChange::Size(value)));
            apply(&egui::Context::default(), &mut app, 0, Target::Added { page: 0, index: 0, text }, &[update]);
            assert_eq!(item(&app).size, 12.0, "a preview, {name}");
        }
    }

    #[test]
    fn a_paragraph_family_alignment_pick_follows_the_selection() {
        let at = |text: &'static str, selection: Option<Range<usize>>, tidy| Paragraphs { text, selection, tidy, one: false };
        let fresh = || AddedText { align: TextAlign::Left, ..Default::default() };

        // A caret sets the box's alignment and clears the paragraphs' own.
        let mut look = fresh();
        look.aligns = vec![Some(TextAlign::Right)];
        at("one\ntwo", None, false).choose(&mut look, TextAlign::Center);
        assert_eq!((look.align, look.aligns.is_empty()), (TextAlign::Center, true), "a caret aligns the whole box");

        // A selection on an untidy paragraph is refused.
        let mut look = fresh();
        at("one\ntwo", Some(4..7), false).choose(&mut look, TextAlign::Right);
        assert_eq!(look, fresh(), "an edited paragraph's selection changes nothing");

        // A selection on a tidy draft sets only the paragraphs it touches.
        let mut look = fresh();
        let tidy = at("one\ntwo\nthree", Some(4..7), true);
        tidy.choose(&mut look, TextAlign::Right);
        assert_eq!(look.align, TextAlign::Left, "the box's own alignment stays");
        assert_eq!(
            (look.paragraph_align(0), look.paragraph_align(1), look.paragraph_align(2)),
            (TextAlign::Left, TextAlign::Right, TextAlign::Left),
            "only the touched paragraph takes it"
        );
        assert_eq!(tidy.shown(&look), TextAlign::Right, "the buttons show the first selected paragraph's");

        // The same pick through `apply` on a draft with a caret sets the whole box.
        let mut app = app_with_text();
        let draft = open_draft(&mut app);
        let pick = vec![set(FormatTextChange::Paragraph(ParagraphChange::Align(PanelAlign::Center)))];
        apply(&egui::Context::default(), &mut app, 0, Target::Draft(Box::new(draft)), &pick);
        assert_eq!(item(&app).align, TextAlign::Center);
    }

    #[test]
    fn custom_document_font_applies_to_added_text_draft_and_armed_style() {
        let ctx = egui::Context::default();
        let mut app = app_with_text();
        let id = app.views[0].id;
        assert!(
            app.session
                .apply(id, halopdf_engine::Edit::RegisterTextFont { page: 0, bytes: std::sync::Arc::new(halopdf_fonts::INTER_REGULAR.to_vec()) })
                .is_ok()
        );
        let font = app
            .session
            .get(id)
            .unwrap()
            .text_editor_fonts(0)
            .into_iter()
            .find(|f| !f.resource.starts_with("PCApproved") && !f.choice_only)
            .expect("registered font");
        let sources = vec![(font.resource.clone(), font.face.clone())];

        // Picking a document font on a selected added item sets font_resource, clears bold/italic,
        // and records one undoable edit.
        let depth = undo_depth(&app);
        let mut bold_text = item(&app);
        bold_text.bold = true;
        let pick = vec![set(FormatTextChange::HostFont(FontPick::Resource(font.resource.clone()).key()))];
        apply(&ctx, &mut app, 0, Target::Added { page: 0, index: 0, text: bold_text }, &pick);
        let updated = item(&app);
        assert_eq!(updated.font_resource.as_deref(), Some(font.resource.as_str()));
        assert!(!updated.bold && !updated.italic);
        assert_eq!(app.text_style.font_resource.as_deref(), Some(font.resource.as_str()));
        assert_eq!(undo_depth(&app), depth + 1);

        // Values and unsupported reflect the custom document font.
        let target = Target::Added { page: 0, index: 0, text: updated.clone() };
        let v = values(&target, &Format::of(&target, &sources), &sources);
        assert_eq!(v.character.family.as_deref(), Some(font.face.as_str()));
        assert_eq!(v.font, Some(FontPick::Resource(font.resource.clone())));
        let disabled = unsupported(&target);
        assert!(disabled.iter().any(|(c, _)| *c == FormatControl::Bold));
        assert!(disabled.iter().any(|(c, _)| *c == FormatControl::Italic));

        // Picking a standard family clears font_resource.
        let std_pick = vec![set(FormatTextChange::HostFont(FontPick::Family(FontFamily::Times).key()))];
        apply(&ctx, &mut app, 0, Target::Added { page: 0, index: 0, text: updated }, &std_pick);
        assert_eq!(item(&app).font_resource, None);
        assert_eq!(item(&app).family, FontFamily::Times);

        // Greek text on an open draft is drawn with bundled Inter by default (#9016), so it is not blocked; picking a document font
        // still applies it.
        let mut draft = open_draft(&mut app);
        draft.text = "γραφή φ".into();
        app.views[0].session.content.draft = Some(draft.clone());
        assert_eq!(app.views[0].session.content.blocked(), None, "the default font draws Greek phi with bundled Inter");
        apply(&ctx, &mut app, 0, Target::Draft(Box::new(draft)), &pick);
        assert_eq!(app.views[0].session.content.blocked(), None, "custom font keeps Greek phi unblocked");
        assert_eq!(item(&app).text, "γραφή φ");
        assert_eq!(item(&app).font_resource.as_deref(), Some(font.resource.as_str()));

        // Picking a document font while Add text is armed sets app.text_style.
        app.text_style.font_resource = None;
        let armed = app.text_style.clone();
        apply(&ctx, &mut app, 0, Target::Armed(armed), &pick);
        assert_eq!(app.text_style.font_resource.as_deref(), Some(font.resource.as_str()));
    }

    #[test]
    fn loaded_text_font_applies_to_armed_draft_and_selected_added_text() {
        let ctx = egui::Context::default();
        let font_file = || vec![("Inter-Regular.ttf".into(), halopdf_fonts::INTER_REGULAR.to_vec())];

        // Armed Add text (nothing selected, no draft).
        let mut app = app_with_text();
        app.use_files(&ctx, crate::files::FilePurpose::TextFont { page: 0 }, font_file());
        let armed_res = app.text_style.font_resource.clone().expect("armed style gets loaded font");

        // Selected added text.
        let mut app = app_with_text();
        app.views[0].session.content.selected = Some((0, 0));
        app.use_files(&ctx, crate::files::FilePurpose::TextFont { page: 0 }, font_file());
        assert_eq!(item(&app).font_resource.as_deref(), Some(armed_res.as_str()));
        assert_eq!(app.text_style.font_resource.as_deref(), Some(armed_res.as_str()));

        // Open draft.
        let mut app = app_with_text();
        let mut draft = open_draft(&mut app);
        draft.text = "φ".into();
        app.views[0].session.content.draft = Some(draft);
        app.use_files(&ctx, crate::files::FilePurpose::TextFont { page: 0 }, font_file());
        assert_eq!(app.views[0].session.content.draft.as_ref().and_then(|d| d.style.font_resource.as_deref()), Some(armed_res.as_str()));
        assert_eq!(item(&app).text, "φ");
        assert_eq!(item(&app).font_resource.as_deref(), Some(armed_res.as_str()));
    }
}
