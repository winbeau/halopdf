//! Paragraph: how the paragraph being edited is set, and how far apart and how wide its letters are. It is for all of the
//! paragraph, whatever of it is selected. A value that differs in it is left empty, and what isn't touched stays as it is.

use halopdf_behavior::Mixed;
use halopdf_engine::TextAlign;
use halopdf_text::ui::character::FormatControl;
use halopdf_ui::contract::{Bind, Entry, Gap, Props as _, Show as _, ShowContainer as _, Sizing};
use halopdf_ui::dialog::{DialogId, DialogResult, DialogStack, StackDialog, dialog_card, dialog_id};
use halopdf_ui::form::{Field, FieldGroup};
use halopdf_ui::patterns::form_dialogs::FormDialog;
use halopdf_ui::pickers::Select;
use halopdf_ui::runtime::env::UnitKind;
use halopdf_ui::text::NumberField;

use super::font::reasons;
use crate::HaloPdfApp;
use crate::format_text_ui::change::{Paragraph, give_paragraph};
use crate::format_text_ui::ribbon::off_for;
use crate::format_text_ui::sample::{Pane, Picked, Sample};
use crate::format_text_ui::{CHAR_SPACING_RANGE, Current, LINE_SPACING_RANGE, PARAGRAPH_SPACING_RANGE, SCALE_RANGE, Target, current, unsupported};

const KEY: &str = "text.paragraph";
const PANE: Pane = Pane { width: 400, height: 128 };

/// The open dialog.
pub(crate) struct ParagraphDialog {
    id: DialogId,
    /// The values; `None` for one that differs in the paragraph or that it doesn't tell.
    draft: Paragraph,
    opened: Paragraph,
    /// The controls the text can't have used on it, each with why.
    off: Vec<(FormatControl, &'static str)>,
    open: bool,
    /// The picture; taken out while it is brought up to date.
    sample: Option<Sample>,
}

/// Opens the dialog on what is being formatted. Without any text it says what to do.
pub(crate) fn open(app: &mut HaloPdfApp) {
    let Some(Current { target, .. }) = current(app) else {
        app.notify_tr("Choose Edit text and click the text to format, or select added text");
        return;
    };
    let (draft, off) = match &target {
        Target::Paragraph(ed) => {
            let letters = ed.all_letters();
            let set = |value: f64| (value > 0.0).then_some(value);
            let hundredths = |value: f64| (value * 100.0).round() / 100.0;
            let draft = Paragraph {
                align: Some(ed.look.align),
                line_spacing: set(ed.extras.line_spacing).or(ed.form.line_spacing.map(hundredths)),
                spacing: set(ed.extras.paragraph_spacing).or(ed.form.spacing.map(|points| (points * 10.0).round() / 10.0)),
                char_spacing: letters.char_spacing,
                scale: letters.scale,
            };
            let mut off = Vec::new();
            if ed.form.rows < 2 {
                off.push((FormatControl::LineSpacing, tl!("One line of text has no line spacing.")));
            }
            if ed.form.paragraphs < 2 {
                off.push((FormatControl::ParagraphSpacing, tl!("Paragraph spacing is for text boxes with several paragraphs.")));
            }
            (draft, off)
        }
        target => {
            let look = target.look();
            let draft = Paragraph { align: Some(look.align), char_spacing: Some(look.char_spacing), ..Paragraph::default() };
            (draft, unsupported(target))
        }
    };
    let sample = Some(Sample::new(app, PANE));
    super::host::open(app, ParagraphDialog { id: dialog_id(KEY), draft, opened: draft, off, open: true, sample });
}

/// What was changed of `was`.
fn picked(now: &Paragraph, was: &Paragraph) -> Paragraph {
    fn new<T: PartialEq>(now: Option<T>, was: Option<T>) -> Option<T> {
        let changed = now != was;
        now.filter(|_| changed)
    }
    Paragraph {
        align: new(now.align, was.align),
        line_spacing: new(now.line_spacing, was.line_spacing),
        spacing: new(now.spacing, was.spacing),
        char_spacing: new(now.char_spacing, was.char_spacing),
        scale: new(now.scale, was.scale),
    }
}

/// A row with a number.
struct Number {
    name: &'static str,
    control: FormatControl,
    unit: Option<UnitKind>,
    range: std::ops::RangeInclusive<f64>,
    step: f64,
}

impl Number {
    fn show(self, ui: &mut egui::Ui, value: &mut Option<f64>, off: &[(FormatControl, &'static str)]) {
        let Number { name, control, unit, range, step } = self;
        let why = off.iter().rev().find(|(own, _)| *own == control).map(|(_, why)| *why);
        Field::new(name).show(ui, |ui, _| {
            let field = NumberField::new(name, Bind::given(*value)).range(range.clone()).step(step).steppers(true).max_decimals(2);
            let field = if let Some(unit) = unit { field.unit_kind(unit) } else { field };
            if let Some(Some(typed)) = off_for(field, name, why).show(ui).edit.events.committed().copied() {
                *value = Some(typed);
            }
        });
    }
}

fn align_field(ui: &mut egui::Ui, align: &mut Option<TextAlign>, off: &[(FormatControl, &'static str)]) {
    let entries = [
        Entry::new(TextAlign::Left, tl!("Align left")),
        Entry::new(TextAlign::Center, tl!("Center")),
        Entry::new(TextAlign::Right, tl!("Align right")),
        Entry::new(TextAlign::Justify, tl!("Justify")),
    ];
    let name = tl_ctx!("paragraph", "Alignment");
    let why = off.iter().find(|(own, _)| *own == FormatControl::Align).map(|(_, why)| *why);
    Field::new(name).show(ui, |ui, _| {
        let select = Select::new(name, Bind::given(align.map_or(Mixed::Mixed, Mixed::Same)), &entries).sizing(Sizing::FillWidth);
        if let Some(picked) = off_for(select, name, why).show(ui).value().copied() {
            *align = Some(picked);
        }
    });
}

impl StackDialog for ParagraphDialog {
    type Result = Paragraph;

    fn id(&self) -> DialogId {
        self.id
    }

    fn show(&mut self, ui: &mut egui::Ui, _: &DialogStack) -> Option<DialogResult<Paragraph>> {
        let ParagraphDialog { draft, opened, off, open, sample, .. } = self;
        let off = off.as_slice();
        let form = FormDialog::new(tl!("Paragraph"), Bind::bound(&mut *draft)).opened(Bind::bound(open));
        let shown = form.show(ui, |ui, _, draft| {
            FieldGroup::new(tl!("Paragraph")).gap(Gap::Stack).show(ui, |ui, _| {
                dialog_card(ui, |ui, _| {
                    FieldGroup::new(tl!("Paragraph")).joined().show(ui, |ui, _| {
                        align_field(ui, &mut draft.align, off);
                        let lines = Number {
                            name: tl!("Line spacing"),
                            control: FormatControl::LineSpacing,
                            unit: None,
                            range: LINE_SPACING_RANGE,
                            step: 0.1,
                        };
                        lines.show(ui, &mut draft.line_spacing, off);
                        let paragraphs = Number {
                            name: tl!("Paragraph spacing"),
                            control: FormatControl::ParagraphSpacing,
                            unit: Some(UnitKind::Points),
                            range: PARAGRAPH_SPACING_RANGE,
                            step: 1.0,
                        };
                        paragraphs.show(ui, &mut draft.spacing, off);
                        reasons(ui, off, &ROWS);
                    });
                });
                dialog_card(ui, |ui, _| {
                    FieldGroup::new(tl!("Character spacing")).joined().show(ui, |ui, _| {
                        let characters = Number {
                            name: tl!("Character spacing"),
                            control: FormatControl::CharSpacing,
                            unit: Some(UnitKind::Points),
                            range: CHAR_SPACING_RANGE,
                            step: 0.5,
                        };
                        characters.show(ui, &mut draft.char_spacing, off);
                        let scale = Number {
                            name: tl!("Horizontal scale"),
                            control: FormatControl::HorizontalScale,
                            unit: Some(UnitKind::Percent),
                            range: SCALE_RANGE,
                            step: 5.0,
                        };
                        scale.show(ui, &mut draft.scale, off);
                        reasons(ui, off, &LETTERS);
                    });
                });
                sample.iter().for_each(|sample| sample.show(ui));
            });
            true
        });
        match (shown.accepted, shown.closed) {
            (Some(draft), _) => Some(DialogResult::Ok(picked(&draft, opened))),
            (None, Some(_)) => Some(DialogResult::Cancel),
            (None, None) => None,
        }
    }

    fn key(&self) -> Option<&str> {
        Some(KEY)
    }
}

/// The controls on each of the two cards.
const ROWS: [FormatControl; 3] = [FormatControl::Align, FormatControl::LineSpacing, FormatControl::ParagraphSpacing];
const LETTERS: [FormatControl; 2] = [FormatControl::CharSpacing, FormatControl::HorizontalScale];

/// Whether the open dialog shows its picture; `None` while it isn't open.
pub(crate) fn sample_shown(app: &HaloPdfApp) -> Option<bool> {
    app.dialogs.get::<ParagraphDialog>().map(|dialog| dialog.sample.as_ref().is_some_and(Sample::is_shown))
}

/// One pass of the dialog for the app: its picture and its answer.
pub(crate) fn pass(app: &mut HaloPdfApp, ctx: &egui::Context) {
    if let Some(DialogResult::Ok(paragraph)) = app.dialogs.take::<ParagraphDialog>() {
        give_paragraph(ctx, app, &paragraph);
        return;
    }
    let Some(dialog) = app.dialogs.get_mut::<ParagraphDialog>() else { return };
    let picked = Picked::Paragraph(picked(&dialog.draft, &dialog.opened));
    let Some(mut sample) = dialog.sample.take() else { return };
    sample.update(app, ctx, picked);
    if let Some(dialog) = app.dialogs.get_mut::<ParagraphDialog>() {
        dialog.sample = Some(sample);
    }
}
