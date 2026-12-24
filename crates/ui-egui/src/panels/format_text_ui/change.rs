//! What is picked in the Font and Paragraph dialogs, value by value: made of the text as one step of the history, or, at a
//! caret, what the letters typed next get. What wasn't picked stays as it is.

use halopdf_engine::text_script::Script;
use halopdf_engine::{AddedContent, AddedText, Edit, FontSource, LetterFonts, ParagraphPaint, TextAlign, TextPaint, TextPlace};

use super::{
    BaselinePosition, CharacterChange, Current, EditEvent, FontPick, FormatTextChange, LineSpacing, ParagraphChange, Target, apply, current,
    page_face, painter, panel_align,
};
use crate::HaloPdfApp;
use crate::edit_text_ui::{LineEditor, Look, selected_bytes};

/// A font picked from the list.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum FontChoice {
    /// An installed family, or a standard one by its name, in the style picked with it.
    Family(String, Option<String>),
    /// A row above the installed families.
    Listed(FontPick),
}

/// What was picked for letters.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Letters {
    pub(crate) font: Option<FontChoice>,
    /// Everything but the font.
    pub(crate) paint: TextPaint,
    pub(crate) position: Option<BaselinePosition>,
}

/// What was picked for a paragraph: how it is set, and all of its letters.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Paragraph {
    pub(crate) align: Option<TextAlign>,
    pub(crate) line_spacing: Option<f64>,
    /// The space between two paragraphs, in points.
    pub(crate) spacing: Option<f64>,
    pub(crate) char_spacing: Option<f64>,
    /// In percent.
    pub(crate) scale: Option<f64>,
}

/// A font to set letters in.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Font {
    Ready(FontSource),
    /// A face of a font file, not read yet.
    #[cfg(not(target_arch = "wasm32"))]
    File(std::path::PathBuf, u32),
}

/// The font `choice` names on `page`, for letters as bold and as italic as `weight`, and what it is called. `None` when it
/// isn't there, or isn't a font.
pub(super) fn font_of(app: &mut HaloPdfApp, page: usize, choice: &FontChoice, weight: (bool, bool)) -> Option<(Font, String)> {
    let standard = |family: halopdf_engine::FontFamily| (Font::Ready(FontSource::Standard(family)), family.label().to_owned());
    match choice {
        FontChoice::Family(name, style) => {
            if let Some(family) = super::STANDARD.into_iter().find(|family| family.label() == name) {
                return Some(standard(family));
            }
            #[cfg(not(target_arch = "wasm32"))]
            return app.installed_face(name, style.as_deref(), weight).map(|(path, face)| (Font::File(path, face), name.clone()));
            #[cfg(target_arch = "wasm32")]
            {
                let _ = (style, weight);
                None
            }
        }
        FontChoice::Listed(FontPick::Family(family)) => Some(standard(*family)),
        FontChoice::Listed(FontPick::Resource(resource)) => {
            let name = page_face(app, page, resource).unwrap_or_default();
            Some((Font::Ready(FontSource::Page(resource.clone())), name))
        }
        FontChoice::Listed(FontPick::KeepSource | FontPick::Load | FontPick::Reload) => None,
    }
}

/// `text` with the characters of `range` raised or lowered, or neither, as `position` says. They stay as many.
pub(super) fn with_position(text: &str, range: std::ops::Range<usize>, position: BaselinePosition) -> (String, std::ops::Range<usize>) {
    let plain = |c: char| Script::Super.plain(c).or_else(|| Script::Sub.plain(c)).unwrap_or(c);
    let set = |c: char| match position {
        BaselinePosition::Superscript => Script::Super.form(plain(c)).unwrap_or(c),
        BaselinePosition::Subscript => Script::Sub.form(plain(c)).unwrap_or(c),
        _ => plain(c),
    };
    let part = |range: std::ops::Range<usize>| text.get(range).unwrap_or_default();
    let own: String = part(range.clone()).chars().map(set).collect();
    let end = range.start + own.len();
    (format!("{}{own}{}", part(0..range.start), part(range.end..text.len())), range.start..end)
}

/// The place in the open paragraph that a change of its selected letters is for, `position` made of them already.
pub(super) fn place_of(ed: &LineEditor, position: Option<BaselinePosition>) -> TextPlace {
    let range = ed.selection.map_or(0..ed.text.len(), |selection| selected_bytes(&ed.text, &selection));
    let (text, range) = match position {
        Some(position) => with_position(&ed.text, range, position),
        None => (ed.text.clone(), range),
    };
    TextPlace { page: ed.page, block: ed.block, text, range }
}

/// Added text `text` with `letters` picked for it. Its font is set by whoever knows what the page calls it.
pub(super) fn dressed(text: &AddedText, letters: &Letters, font: Option<&FontSource>) -> AddedText {
    let mut out = text.clone();
    match font {
        Some(FontSource::Standard(family)) => (out.family, out.font_resource) = (*family, None),
        Some(FontSource::Page(resource)) => {
            out.font_resource = Some(resource.clone());
            // It has a style of its own.
            (out.bold, out.italic) = (false, false);
        }
        _ => {}
    }
    let paint = &letters.paint;
    if out.font_resource.is_none() {
        (out.bold, out.italic) = (paint.bold.unwrap_or(out.bold), paint.italic.unwrap_or(out.italic));
    }
    out.size = paint.size.unwrap_or(out.size);
    out.char_spacing = paint.char_spacing.unwrap_or(out.char_spacing);
    if let Some(color) = paint.color {
        out.set_color(color);
        out.drop_stale_ink();
    }
    out
}

/// Gives the text being formatted what was picked for its letters: the selected ones, or at a caret those typed next.
pub(crate) fn give_letters(ctx: &egui::Context, app: &mut HaloPdfApp, letters: &Letters) {
    if *letters == Letters::default() {
        return;
    }
    let Some(Current { view, target, format, .. }) = current(app) else { return };
    let weight = (letters.paint.bold.unwrap_or(format.weight().0), letters.paint.italic.unwrap_or(format.weight().1));
    let page = match &target {
        Target::Paragraph(ed) => ed.page,
        Target::Several(all) => all.first().map_or(0, |ed| ed.page),
        Target::Draft(draft) => draft.page,
        Target::Added { page, .. } => *page,
        Target::Armed(_) => app.views.get(view).map_or(0, |view| view.current()),
    };
    let found = letters.font.as_ref().and_then(|choice| font_of(app, page, choice, weight));
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(FontChoice::Family(family, _)) = &letters.font {
        super::ribbon::note_font(app, family);
    }
    let font = found.and_then(|(font, name)| {
        let source = match font {
            Font::Ready(source) => source,
            #[cfg(not(target_arch = "wasm32"))]
            Font::File(path, face) => FontSource::File(app.read_installed_face(&path, face)?),
        };
        Some((source, name))
    });
    match target {
        Target::Paragraph(ed) => give_paragraph_letters(ctx, app, view, *ed, letters, font),
        Target::Several(all) => {
            let source = font.map(|(source, _)| source);
            let changed = all.into_iter().filter_map(|ed| {
                // Letters the file hasn't got keep their font.
                let own = source.clone().filter(|source| !matches!(source, FontSource::File(bytes) if !ed.takes_any_of(bytes)));
                painted(ed, letters, own)
            });
            let changed = changed.collect();
            app.format_several(ctx, view, changed);
        }
        target => {
            let source = font.map(|(source, _)| source);
            let style = dressed(target.look(), letters, source.as_ref());
            if let (Target::Added { page, index, .. }, Some(FontSource::File(bytes))) = (&target, &source) {
                app.give_added_font(ctx, (*page, *index), style, bytes);
                return;
            }
            restyle(ctx, app, view, &target, style);
            if let Some(position) = letters.position {
                let change = FormatTextChange::Character(CharacterChange::Position(position));
                apply_all(ctx, app, vec![change]);
            }
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(FontSource::File(bytes)) = source {
                app.use_files(ctx, crate::files::FilePurpose::TextFont { page }, vec![(String::new(), bytes.to_vec())]);
            }
        }
    }
}

fn give_paragraph_letters(
    ctx: &egui::Context,
    app: &mut HaloPdfApp,
    view: usize,
    ed: LineEditor,
    letters: &Letters,
    font: Option<(FontSource, String)>,
) {
    let (source, name) = font.unzip();
    if ed.at_caret() {
        let fonts = source.map(LetterFonts::all).unwrap_or_default();
        let Some(ed) = app.views.get_mut(view).and_then(|v| v.session.line_editor.as_mut()) else { return };
        ed.type_in(&Look { paint: TextPaint { fonts, ..letters.paint.clone() }, font: name });
        if let Some(position) = letters.position {
            ed.type_script(match position {
                BaselinePosition::Superscript => Some(Script::Super),
                BaselinePosition::Subscript => Some(Script::Sub),
                _ => None,
            });
        }
        ed.focus = true;
        return;
    }
    let ed = app.with_letters_down(ctx, view, ed);
    let mut source = source;
    if let (Some(FontSource::File(bytes)), Some(name)) = (&source, &name)
        && !ed.takes_any_of(bytes)
    {
        app.notify_fmt("{font} has none of these letters, so their font wasn't changed.", &[("font", name)]);
        source = None;
    }
    let own = ed.clone();
    let Some((ed, edit)) = painted(ed, letters, source) else { return };
    if !app.change_open_text(ctx, view, ed, edit)
        && let Some(open) = app.views.get_mut(view).and_then(|shown| shown.session.line_editor.as_mut())
    {
        // The page has its characters still.
        *open = own;
    }
}

/// The paragraph `ed` with `letters` picked for what is selected in it, in the font `source`, and the edit that makes it so.
/// `None` when nothing was picked.
fn painted(mut ed: LineEditor, letters: &Letters, source: Option<FontSource>) -> Option<(LineEditor, Edit)> {
    let paint = TextPaint { fonts: source.map(LetterFonts::all).unwrap_or_default(), picked: true, ..letters.paint.clone() };
    let place = place_of(&ed, letters.position);
    if ed.text == place.text && paint == (TextPaint { picked: true, ..TextPaint::default() }) {
        return None;
    }
    ed.text.clone_from(&place.text);
    Some((ed, Edit::PaintText { place, paint: Box::new(paint) }))
}

/// Gives the paragraph being formatted on `page`, or those with text selected, the font file `bytes`, called `name`. Whether
/// there is one.
pub(crate) fn give_font_file(ctx: &egui::Context, app: &mut HaloPdfApp, page: usize, bytes: &std::sync::Arc<Vec<u8>>, name: &str) -> bool {
    let Some(Current { view, target, .. }) = current(app) else { return false };
    if target.paragraphs_of_page().first().is_none_or(|ed| ed.page != page) {
        return false;
    }
    match target {
        Target::Paragraph(mut ed) => {
            if app.give_font(&mut ed, bytes.clone(), name) {
                app.format_open_text(ctx, view, *ed);
            }
        }
        Target::Several(all) => {
            let mut changed: Vec<_> = all.into_iter().filter(|ed| ed.takes_any_of(bytes)).collect();
            changed.iter_mut().for_each(|ed| ed.choose_font_file(bytes.clone(), name));
            if changed.is_empty() {
                app.notify_fmt("{font} has none of these letters, so nothing was changed.", &[("font", name)]);
            } else {
                app.format_several(ctx, view, changed.into_iter().map(LineEditor::with_its_edit).collect());
            }
        }
        Target::Draft(_) | Target::Added { .. } | Target::Armed(_) => {}
    }
    true
}

/// The edit that sets the paragraphs of `ed` that its selection is in as `align` says, and leaves the others.
pub(super) fn align_alone(ed: &LineEditor, align: TextAlign) -> Edit {
    let paint = Paragraph { align: Some(align), ..Paragraph::default() }.paint();
    Edit::PaintText { place: place_of(ed, None), paint: Box::new(paint) }
}

/// Gives the paragraph being formatted what was picked for it, whatever of it is selected.
pub(crate) fn give_paragraph(ctx: &egui::Context, app: &mut HaloPdfApp, picked: &Paragraph) {
    if *picked == Paragraph::default() {
        return;
    }
    let Some(Current { view, target, .. }) = current(app) else { return };
    match target {
        // Of several paragraphs edited together only those with the selection are aligned.
        Target::Paragraph(ed) if picked.align.is_some() && ed.aligns_alone() => {
            let rest = Paragraph { align: None, ..*picked };
            if rest != Paragraph::default() {
                give_paragraph(ctx, app, &rest);
            }
            let Some(open) = app.views.get(view).and_then(|shown| shown.session.line_editor.clone()).or(Some(*ed)) else { return };
            let ed = app.with_letters_down(ctx, view, open);
            let edit = align_alone(&ed, picked.align.unwrap_or_default());
            app.change_open_text(ctx, view, ed, edit);
        }
        Target::Paragraph(ed) if !ed.over_scan() => {
            let mut ed = app.with_letters_down(ctx, view, *ed);
            let place = TextPlace { range: 0..ed.text.len(), ..painter::place(&ed, 0..0) };
            let paint = picked.paint();
            ed.extras.line_spacing = picked.line_spacing.unwrap_or(ed.extras.line_spacing);
            ed.extras.paragraph_spacing = picked.spacing.unwrap_or(ed.extras.paragraph_spacing);
            ed.look.align = picked.align.unwrap_or(ed.look.align);
            app.change_open_text(ctx, view, ed, Edit::PaintText { place, paint: Box::new(paint) });
        }
        // A phrase is typed over its scan as a whole.
        Target::Paragraph(ed) => app.apply_line_format(ctx, view, picked.of(&ed)),
        Target::Several(all) => {
            let edit = |ed: LineEditor| {
                if let Some(align) =
                    picked.align.filter(|_| ed.aligns_alone() && *picked == Paragraph { align: picked.align, ..Paragraph::default() })
                {
                    let edit = align_alone(&ed, align);
                    return (ed, edit);
                }
                let place = TextPlace { range: 0..ed.text.len(), ..painter::place(&ed, 0..0) };
                let picked = Edit::PaintText { place, paint: Box::new(picked.paint()) };
                (ed, picked)
            };
            app.format_several(ctx, view, all.into_iter().map(edit).collect());
        }
        _ => apply_all(ctx, app, picked.changes()),
    }
}

impl Paragraph {
    /// The open paragraph `ed` with this picked for all of it.
    pub(super) fn of(&self, ed: &LineEditor) -> LineEditor {
        let mut ed = ed.clone();
        ed.selection = None;
        ed.look.align = self.align.unwrap_or(ed.look.align);
        let extras = ed.extras;
        ed.extras = crate::edit_text_ui::Extras {
            line_spacing: self.line_spacing.unwrap_or(extras.line_spacing),
            paragraph_spacing: self.spacing.unwrap_or(extras.paragraph_spacing),
            char_spacing: self.char_spacing.unwrap_or(extras.char_spacing),
            scale: self.scale.unwrap_or(extras.scale),
            ..extras
        };
        ed
    }

    /// The change of an existing paragraph.
    pub(super) fn paint(&self) -> TextPaint {
        let set = ParagraphPaint { align: self.align, line_spacing: self.line_spacing, spacing: self.spacing };
        let paragraph = Some(set).filter(|set| *set != ParagraphPaint::default());
        TextPaint { char_spacing: self.char_spacing, scale: self.scale, paragraph, picked: true, ..TextPaint::default() }
    }

    /// The changes one after another, for text that is written as a whole.
    fn changes(&self) -> Vec<FormatTextChange> {
        let character = |change: Option<CharacterChange>| change.map(FormatTextChange::Character);
        let paragraph = |change: Option<ParagraphChange>| change.map(FormatTextChange::Paragraph);
        let all = [
            paragraph(self.align.map(|align| ParagraphChange::Align(panel_align(align)))),
            self.line_spacing.map(|times| FormatTextChange::LineSpacing(LineSpacing::Multiple(times as f32))),
            paragraph(self.spacing.map(|points| ParagraphChange::SpaceAfter(points as f32))),
            character(self.char_spacing.map(|points| CharacterChange::CharSpacing(points as f32))),
            character(self.scale.map(|percent| CharacterChange::HorizontalScale(percent as f32))),
        ];
        all.into_iter().flatten().collect()
    }
}

/// Applies `changes` to what Format text formats now, as one change.
fn apply_all(ctx: &egui::Context, app: &mut HaloPdfApp, changes: Vec<FormatTextChange>) {
    let Some(Current { view, target, .. }) = current(app) else { return };
    let set = |change| EditEvent::set(craft::behavior::Mixed::Mixed, change, tl!("Format text").into(), None);
    let edits: Vec<_> = changes.into_iter().map(set).collect();
    apply(ctx, app, view, target, &edits);
}

/// Gives added text the look `style`, as one change.
fn restyle(ctx: &egui::Context, app: &mut HaloPdfApp, view: usize, target: &Target, style: AddedText) {
    if style == *target.look() {
        return;
    }
    match target {
        Target::Draft(_) => app.restyle_draft(ctx, view, style),
        Target::Added { page, index, .. } => {
            let content = AddedContent::Text(style.clone());
            if app.apply_edit(ctx, Edit::UpdateContent { page: *page, index: *index, content }) {
                app.text_style = AddedText { text: String::new(), rect: [0.0; 4], aligns: Vec::new(), ..style };
            }
        }
        Target::Armed(_) => app.text_style = style,
        Target::Paragraph(_) | Target::Several(_) => {}
    }
}
