//! The part of the Edit a PDF pane for the text being formatted: what the ribbon has no room for, typed as numbers. The font,
//! the size, the colour, bold and the like, and the alignment are the ribbon's alone ([`super::ribbon`]).

use craft::behavior::Proposal;
use craft::ui::contract::{Bind, FieldLayout, Show as _, ShowContainer as _};
use craft::ui::display::Text;
use craft::ui::form::{Field, FieldGroup};
use craft::ui::runtime::env::UnitKind;
use craft::ui::sections::Section;
use craft::ui::text::NumberField;
use egui::Ui;

use super::ribbon::{Pick, run};
use super::{CHAR_SPACING_RANGE, Format, PARAGRAPH_SPACING_RANGE, SCALE_RANGE, Target};
use crate::HaloPdfApp;

/// The line spacings that can be typed, as a multiple of the size.
const LINE_SPACING_RANGE: std::ops::RangeInclusive<f64> = 0.5..=5.0;

/// One number of the section.
struct Row {
    name: &'static str,
    value: Option<f64>,
    unit: Option<UnitKind>,
    range: std::ops::RangeInclusive<f64>,
    step: f64,
    /// An empty field leaves it to the paragraph.
    automatic: bool,
    pick: fn(f64) -> Pick,
}

/// The numbers `target`, set as `format` says, has: a paragraph all of them, added text only the space between its letters.
fn rows(target: &Target, format: &Format) -> Vec<Row> {
    let characters = Row {
        name: tl!("Character spacing"),
        value: target.extras().map_or(format.text.char_spacing, |extras| Some(extras.char_spacing)),
        unit: Some(UnitKind::Points),
        range: CHAR_SPACING_RANGE,
        step: 0.5,
        automatic: false,
        pick: Pick::CharSpacing,
    };
    let Some(extras) = target.extras() else { return vec![characters] };
    vec![
        Row {
            name: tl!("Line spacing"),
            value: format.line_spacing.filter(|times| *times > 0.0),
            unit: None,
            range: LINE_SPACING_RANGE,
            step: 0.1,
            automatic: true,
            pick: Pick::LineSpacing,
        },
        Row {
            name: tl!("Paragraph spacing"),
            value: Some(format.paragraph_spacing),
            unit: Some(UnitKind::Points),
            range: PARAGRAPH_SPACING_RANGE,
            step: 1.0,
            automatic: false,
            pick: Pick::ParagraphSpacing,
        },
        Row {
            name: tl!("Horizontal scale"),
            value: Some(extras.scale),
            unit: Some(UnitKind::Percent),
            range: SCALE_RANGE,
            step: 5.0,
            automatic: false,
            pick: Pick::Scale,
        },
        characters,
    ]
}

/// What the colon after a name and the gap before its number take, in points.
const BESIDE_ROOM: f32 = 16.0;

/// The field of `row`.
fn field_of(row: &Row) -> NumberField<'static> {
    let field = NumberField::new(row.name, Bind::given(row.value)).range(row.range.clone()).step(row.step).automatic(row.automatic);
    let field = field.steppers(true).max_decimals(2);
    if let Some(unit) = row.unit { field.unit_kind(unit) } else { field }
}

/// The section for `target`, and what is typed in it applied: one undoable change for each number.
pub(crate) fn section(app: &mut HaloPdfApp, ui: &mut Ui, target: &Target, format: &Format) {
    let mut picked = None;
    Section::fixed(tl!("Spacing and scale").to_string()).show(ui, |ui, _| {
        let rows = rows(target, format);
        // All names before the numbers, or all above them where the pane is too narrow for the longest name and its number.
        let ideal = |size: egui::Vec2| size.x;
        let name = rows.iter().map(|row| ideal(Text::new(row.name).measure_in(ui, Proposal::Ideal))).fold(0.0, f32::max);
        let number = rows.iter().map(|row| ideal(field_of(row).measure_in(ui, Proposal::Ideal))).fold(0.0, f32::max);
        let beside = name + number + BESIDE_ROOM <= ui.available_width();
        FieldGroup::new(tl!("Spacing and scale")).show(ui, |ui, _| {
            for row in &rows {
                let field = Field::new(row.name).layout(if beside { FieldLayout::Beside } else { FieldLayout::Above });
                let field = field.show(ui, |ui, _| field_of(row).show(ui).edit.events.committed().copied());
                if let Some(typed) = field.inner.flatten() {
                    let value = typed.or(row.automatic.then_some(0.0));
                    picked = value.filter(|value| row.value.unwrap_or(0.0) != *value).map(row.pick).or(picked.take());
                }
            }
        });
    });
    if let Some(pick) = picked {
        run(app, ui.ctx(), pick);
    }
}
