//! Font: all there is to set of letters, as Word's dialog has it. A value that differs among the letters is left empty, and what
//! isn't touched stays as it is. OK makes one change of it; at a caret it is for the letters typed next.

use halopdf_behavior::Mixed;
use halopdf_engine::TextPaint;
use halopdf_text::ui::character::{BaselinePosition, FormatControl};
use halopdf_theme::Srgba;
use halopdf_ui::choice::{Checkbox, Swatch};
use halopdf_ui::contract::{Bind, Entry, FieldLayout, Gap, Props as _, Show as _, ShowContainer as _, SideLabel, Sizing};
use halopdf_ui::dialog::{DialogId, DialogResult, DialogStack, StackDialog, dialog_card, dialog_id};
use halopdf_ui::display::{Shade, Text};
use halopdf_ui::form::{Field, FieldGroup};
use halopdf_ui::layout_components::Row;
use halopdf_ui::patterns::form_dialogs::FormDialog;
use halopdf_ui::pickers::{ComboBox, Select};
use halopdf_ui::runtime::env::{Label, UnitKind};
use halopdf_ui::runtime::requests::ColorRequest;
use halopdf_ui::text::NumberField;

use crate::HaloPdfApp;
use crate::format_text_ui::change::{FontChoice, Letters, give_letters};
#[cfg(not(target_arch = "wasm32"))]
use crate::format_text_ui::ribbon::{Fonts, Pick, font_list};
use crate::format_text_ui::ribbon::{off_for, size_text};
use crate::format_text_ui::sample::{Pane, Picked, Sample};
use crate::format_text_ui::{CHAR_SPACING_RANGE, Current, FontPick, SIZE_RANGE, SIZES, current, unsupported, values};

const KEY: &str = "text.font";
const COLOUR: &str = "text.font.colour";
const PANE: Pane = Pane { width: 400, height: 84 };

/// The values of the dialog; `None` for one that differs among the letters.
#[derive(Clone, Debug, Default, PartialEq)]
struct Draft {
    /// The font's name; empty when there are several.
    family: String,
    /// What was picked of the list.
    font: Option<FontChoice>,
    bold: Option<bool>,
    italic: Option<bool>,
    size: Option<f64>,
    color: Option<Srgba>,
    underline: Option<bool>,
    strike: Option<bool>,
    superscript: bool,
    subscript: bool,
    /// In points.
    spacing: Option<f64>,
}

impl Draft {
    /// What was changed since it was `opened`.
    fn picked(&self, opened: &Draft) -> Letters {
        fn new<T: Clone + PartialEq>(now: &Option<T>, was: &Option<T>) -> Option<T> {
            now.clone().filter(|_| now != was)
        }
        let position = match (self.superscript, self.subscript) {
            (true, _) => BaselinePosition::Superscript,
            (_, true) => BaselinePosition::Subscript,
            _ => BaselinePosition::Normal,
        };
        Letters {
            font: self.font.clone(),
            position: ((self.superscript, self.subscript) != (opened.superscript, opened.subscript)).then_some(position),
            paint: TextPaint {
                size: new(&self.size, &opened.size),
                color: new(&self.color, &opened.color).map(|color| [color.r, color.g, color.b].map(f64::from)),
                bold: new(&self.bold, &opened.bold),
                italic: new(&self.italic, &opened.italic),
                underline: new(&self.underline, &opened.underline),
                strike: new(&self.strike, &opened.strike),
                char_spacing: new(&self.spacing, &opened.spacing),
                ..TextPaint::default()
            },
        }
    }

    /// The style as the list names it: bold, and italic.
    fn style(&self) -> Option<(bool, bool)> {
        self.bold.zip(self.italic)
    }
}

/// The open dialog.
pub(crate) struct FontDialog {
    id: DialogId,
    draft: Draft,
    opened: Draft,
    /// The controls the text can't have used on it, each with why.
    off: Vec<(FormatControl, &'static str)>,
    #[cfg(not(target_arch = "wasm32"))]
    fonts: Fonts,
    open: bool,
    colour: Option<ColorRequest>,
    /// The picture; taken out while it is brought up to date.
    sample: Option<Sample>,
}

/// Opens the dialog on what is being formatted. Without any text it says what to do.
pub(crate) fn open(app: &mut HaloPdfApp) {
    let Some(Current { target, format, sources, .. }) = current(app) else {
        app.notify_tr("Choose Edit text and click the text to format, or select added text");
        return;
    };
    let shown = values(&target, &format, &sources);
    let character = shown.character;
    let draft = Draft {
        family: character.family.clone().unwrap_or_default(),
        font: None,
        bold: character.faux_bold,
        italic: character.faux_italic,
        size: format.text.size,
        color: character.color.map(Srgba::from),
        underline: character.underline,
        strike: character.strikethrough,
        superscript: format.script == BaselinePosition::Superscript,
        subscript: format.script == BaselinePosition::Subscript,
        spacing: format.text.char_spacing,
    };
    let dialog = FontDialog {
        id: dialog_id(KEY),
        opened: draft.clone(),
        draft,
        off: unsupported(&target),
        #[cfg(not(target_arch = "wasm32"))]
        fonts: Fonts::of(app, &target, shown.font.as_ref(), sources),
        open: true,
        colour: None,
        sample: Some(Sample::new(app, PANE)),
    };
    super::host::open(app, dialog);
}

/// Why `control` is off.
fn why(off: &[(FormatControl, &'static str)], control: FormatControl) -> Option<&'static str> {
    off.iter().rev().find(|(own, _)| *own == control).map(|(_, why)| *why)
}

/// The reasons for the controls that are off, each said once, under them.
pub(super) fn reasons(ui: &mut egui::Ui, off: &[(FormatControl, &'static str)], shown: &[FormatControl]) {
    let mut said: Vec<&str> = Vec::new();
    for control in shown {
        if let Some(why) = why(off, *control).filter(|why| !said.contains(why)) {
            Text::new(why).shade(Shade::Muted).show(ui);
            said.push(why);
        }
    }
}

/// `value`, or none for several.
fn mixed<T>(value: Option<T>) -> Mixed<T> {
    value.map_or(Mixed::Mixed, Mixed::Same)
}

impl FontDialog {
    #[cfg(not(target_arch = "wasm32"))]
    fn font_field(ui: &mut egui::Ui, draft: &mut Draft, fonts: &mut Fonts, reason: Option<&str>) {
        match font_list(ui, fonts, (&draft.family, reason), false) {
            Some(Pick::Family(family, style)) => {
                fonts.pick(None);
                draft.family.clone_from(&family);
                draft.font = Some(FontChoice::Family(family, style));
            }
            Some(Pick::HostFont(key)) => {
                if let Some(pick) = FontPick::from_key(&key) {
                    draft.family = fonts.name_of(&pick).unwrap_or_default();
                    draft.font = Some(FontChoice::Listed(pick));
                }
                fonts.pick(Some(key));
            }
            _ => {}
        }
    }

    /// A browser has no installed fonts: the standard families.
    #[cfg(target_arch = "wasm32")]
    fn font_field(ui: &mut egui::Ui, draft: &mut Draft, reason: Option<&str>) {
        let entries: Vec<Entry<String>> = crate::format_text_ui::STANDARD.iter().map(|f| Entry::new(f.label().to_owned(), f.label())).collect();
        let name = tl!("Font");
        let shown = if draft.family.is_empty() { Mixed::Mixed } else { Mixed::Same(draft.family.clone()) };
        if let Some(family) = off_for(Select::new(name, Bind::given(shown), &entries), name, reason).show(ui).value().cloned() {
            draft.family.clone_from(&family);
            draft.font = Some(FontChoice::Family(family, None));
        }
    }
}

/// The font's style: plain, italic, bold or both. Letters of several leave it empty.
fn style_field(ui: &mut egui::Ui, draft: &mut Draft, reason: Option<&str>) {
    let entries = [
        Entry::new(Some((false, false)), tl_ctx!("font style", "Regular")),
        Entry::new(Some((false, true)), tl!("Italic")),
        Entry::new(Some((true, false)), tl!("Bold")),
        Entry::new(Some((true, true)), tl!("Bold italic")),
    ];
    let name = tl!("Font style");
    let style = Select::new(name, Bind::given(draft.style()), &entries).placeholder("\u{a0}").sizing(Sizing::FillWidth);
    if let Some(Some((bold, italic))) = off_for(style, name, reason).show(ui).value().copied() {
        (draft.bold, draft.italic) = (Some(bold), Some(italic));
    }
}

fn size_field(ui: &mut egui::Ui, draft: &mut Draft, reason: Option<&str>) {
    let sizes: Vec<Entry<String>> = SIZES.iter().map(|size| size_text(*size)).map(|text| Entry::new(text.clone(), text)).collect();
    let name = tl!("Font size");
    let text = draft.size.map(size_text).unwrap_or_default();
    let field = off_for(ComboBox::new(name, Bind::given(text), &sizes).sizing(Sizing::Content), name, reason).show(ui);
    let typed = field.edit.events.committed().and_then(|text| text.trim().replace(',', ".").parse::<f64>().ok());
    if let Some(size) = typed.filter(|size| SIZE_RANGE.contains(size)) {
        draft.size = Some(size);
    }
}

/// The check boxes of the effects, each with its name after it.
fn effects(ui: &mut egui::Ui, draft: &mut Draft, off: &[(FormatControl, &'static str)]) {
    use FormatControl as Control;
    let lines = why(off, Control::Underline);
    let (raised, lowered) = (Some(draft.superscript), Some(draft.subscript));
    let all = [
        ("underline", tl!("Underline"), draft.underline, lines),
        ("strike", tl!("Strikethrough"), draft.strike, lines),
        ("superscript", tl!("Superscript"), raised, why(off, Control::Superscript)),
        ("subscript", tl!("Subscript"), lowered, why(off, Control::Subscript)),
    ];
    Row::new().gap(Gap::Section).show(ui, |ui, cx| {
        for (key, name, value, reason) in all {
            let check = off_for(Checkbox::new(Bind::given(mixed(value))), name, reason);
            let after = SideLabel::new().layout(FieldLayout::After);
            let Some(on) = cx.labelled(ui, key, Label::from(name), after, check).events.committed().copied() else { continue };
            match key {
                "underline" => draft.underline = Some(on),
                "strike" => draft.strike = Some(on),
                // One rules out the other.
                "superscript" => (draft.superscript, draft.subscript) = (on, draft.subscript && !on),
                _ => (draft.superscript, draft.subscript) = (draft.superscript && !on, on),
            }
        }
    });
}

impl StackDialog for FontDialog {
    type Result = Letters;

    fn id(&self) -> DialogId {
        self.id
    }

    fn show(&mut self, ui: &mut egui::Ui, _: &DialogStack) -> Option<DialogResult<Letters>> {
        let FontDialog { draft, opened, off, open, colour, sample, .. } = self;
        #[cfg(not(target_arch = "wasm32"))]
        let fonts = &mut self.fonts;
        let off = off.as_slice();
        let form = FormDialog::new(tl!("Font"), Bind::bound(&mut *draft)).opened(Bind::bound(open));
        let shown = form.show(ui, |ui, _, draft| {
            FieldGroup::new(tl!("Font")).gap(Gap::Stack).show(ui, |ui, _| {
                dialog_card(ui, |ui, _| {
                    FieldGroup::new(tl!("Font")).joined().show(ui, |ui, _| {
                        Field::new(tl!("Font")).show(ui, |ui, _| {
                            #[cfg(not(target_arch = "wasm32"))]
                            Self::font_field(ui, draft, fonts, why(off, FormatControl::Font));
                            #[cfg(target_arch = "wasm32")]
                            Self::font_field(ui, draft, why(off, FormatControl::Font));
                        });
                        let styled = why(off, FormatControl::Bold).or(why(off, FormatControl::Italic));
                        Field::new(tl!("Font style")).show(ui, |ui, _| style_field(ui, draft, styled));
                        Field::new(tl!("Font size")).show(ui, |ui, _| size_field(ui, draft, why(off, FormatControl::Size)));
                        Field::new(tl!("Text color")).show(ui, |ui, _| {
                            let name = tl!("Text color");
                            let swatch = Swatch::new(name, mixed(draft.color)).picker(COLOUR);
                            let picked = off_for(swatch, name, why(off, FormatControl::Color)).show(ui).pick_color;
                            *colour = picked.or(colour.take());
                        });
                        Field::new(tl!("Character spacing")).show(ui, |ui, _| {
                            let name = tl!("Character spacing");
                            let field = NumberField::new(name, Bind::given(draft.spacing)).range(CHAR_SPACING_RANGE).step(0.5).steppers(true);
                            let field = off_for(field.max_decimals(2).unit_kind(UnitKind::Points), name, why(off, FormatControl::CharSpacing));
                            if let Some(Some(points)) = field.show(ui).edit.events.committed().copied() {
                                draft.spacing = Some(points);
                            }
                        });
                        reasons(ui, off, &LETTERS);
                    });
                });
                dialog_card(ui, |ui, _| {
                    FieldGroup::new(tl!("Effects")).joined().show(ui, |ui, _| {
                        Field::new(tl!("Effects")).show(ui, |ui, _| effects(ui, draft, off));
                        reasons(ui, off, &EFFECTS);
                    });
                });
                sample.iter().for_each(|sample| sample.show(ui));
            });
            true
        });
        match (shown.accepted, shown.closed) {
            (Some(draft), _) => Some(DialogResult::Ok(draft.picked(opened))),
            (None, Some(_)) => Some(DialogResult::Cancel),
            (None, None) => None,
        }
    }

    fn key(&self) -> Option<&str> {
        Some(KEY)
    }
}

/// The controls on each of the two cards.
const LETTERS: [FormatControl; 6] =
    [FormatControl::Font, FormatControl::Bold, FormatControl::Italic, FormatControl::Size, FormatControl::Color, FormatControl::CharSpacing];
const EFFECTS: [FormatControl; 3] = [FormatControl::Underline, FormatControl::Superscript, FormatControl::Subscript];

/// Whether the open dialog shows its picture; `None` while it isn't open.
pub(crate) fn sample_shown(app: &HaloPdfApp) -> Option<bool> {
    app.dialogs.get::<FontDialog>().map(|dialog| dialog.sample.as_ref().is_some_and(Sample::is_shown))
}

/// One pass of the dialog for the app: its colour picker, its picture and its answer.
pub(crate) fn pass(app: &mut HaloPdfApp, ctx: &egui::Context) {
    if let Some(request) = app.dialogs.get_mut::<FontDialog>().and_then(|dialog| dialog.colour.take()) {
        app.open_colour_picker(crate::colour_picker::PickerHost::App, request, |app, _, color| {
            if let Some(dialog) = app.dialogs.get_mut::<FontDialog>() {
                dialog.draft.color = Some(color);
            }
        });
    }
    if let Some(DialogResult::Ok(letters)) = app.dialogs.take::<FontDialog>() {
        give_letters(ctx, app, &letters);
        return;
    }
    let Some(dialog) = app.dialogs.get_mut::<FontDialog>() else { return };
    let picked = Picked::Letters(Box::new(dialog.draft.picked(&dialog.opened)));
    let Some(mut sample) = dialog.sample.take() else { return };
    sample.update(app, ctx, picked);
    #[cfg(not(target_arch = "wasm32"))]
    let listed = app.installed_document_fonts(false).map(Fonts::listed);
    if let Some(dialog) = app.dialogs.get_mut::<FontDialog>() {
        dialog.sample = Some(sample);
        #[cfg(not(target_arch = "wasm32"))]
        dialog.fonts.list(listed);
    }
}
