//! Text and number fields: `TextField<C>` and `NumberField` on the text part (18.3).

mod adorn;
pub(crate) mod alt_text;
pub(crate) mod chips;
mod completions;
pub(crate) mod hex;
pub(crate) mod linked;
pub(crate) mod number;
pub(crate) mod selectable_text;
pub(crate) mod text_field;
pub(crate) mod word_run;
mod words;
pub(crate) mod zoom_field;

pub use adorn::Adornment; /*G86*/
pub(in crate) use adorn::Placed; /*G86*/
pub use adorn::place; /*G86*/
pub use adorn::reserve; /*G86*/
pub use alt_text::AltText; /*G87*/
pub use alt_text::AltTextField; /*G87*/
pub(in crate) use alt_text::AltTextFieldStyle; /*G87*/
pub(in crate) use alt_text::AltTextWords; /*G87*/
pub use chips::ChipCodec; /*G88*/
pub use chips::ChipField; /*G88*/
pub(in crate) use chips::ChipFieldOutput; /*G88*/
pub(in crate) use chips::ChipFieldStyle; /*G88*/
pub(in crate) use chips::ChipWords; /*G88*/
pub(in crate) use chips::PartialChips; /*G88*/
pub(in crate) use hex::HexCodec; /*G89*/
pub use hex::HexField; /*G89*/
pub use linked::LinkMode; /*G90*/
pub use linked::LinkedFields; /*G90*/
pub(in crate) use linked::LinkedFieldsStyle; /*G90*/
pub(in crate) use linked::LinkedLayout; /*G90*/
pub(in crate) use linked::LinkedOutput; /*G90*/
pub use linked::LinkedWords; /*G90*/
pub(in crate) use linked::follow_equal; /*G90*/
pub(in crate) use linked::follow_ratio; /*G90*/
pub use linked::link_toggle; /*G90*/
pub(in crate) use number::NamedOr; /*G91*/
pub use number::NumberField; /*G91*/
pub use number::NumberName; /*G91*/
pub(in crate) use number::NumberOutput; /*G91*/
pub use number::NumberPick; /*G91*/
pub(in crate) use number::NumberStepper; /*G91*/
pub(in crate) use number::NumberStyle; /*G91*/
pub(in crate) use number::NumberValue; /*G91*/
pub use number::RangeAlert; /*G91*/
pub use number::UnitPlacement; /*G91*/
pub(in crate) use selectable_text::SelectableStyle; /*G92*/
pub use selectable_text::SelectableText; /*G92*/
pub use text_field::TextField;
pub use word_run::RunWord; /*G93*/
pub use word_run::WordRun; /*G93*/
pub(in crate) use word_run::WordRunOutput; /*G93*/
pub(in crate) use word_run::WordRunStyle; /*G93*/
pub use word_run::WordState; /*G93*/
pub use words::TextWords;
pub use zoom_field::InvalidZoom; /*G94*/
pub use zoom_field::ZoomField; /*G94*/
pub(in crate) use zoom_field::ZoomFieldOutput; /*G94*/
pub use zoom_field::ZoomScale; /*G94*/

use crate::contract::{Bind, EditResponse};
use crate::primitives::TextKey;
use crate::style::{ComponentStyle, IconLook, Ink, StyleCx, SurfaceLook};
use craft_behavior::{Insets, Metrics, PartKey};
use craft_theme::{ControlSize, Stateful, States};
use egui::Vec2;

/// The style of a text field: padding and minimum size from the control metrics, and the sizes of the adornments
/// a field draws beside its text (`adorn::place`).
#[derive(Clone, Debug, PartialEq, ComponentStyle)]
#[non_exhaustive]
pub struct FieldStyle {
    #[style(surface)]
    surface: SurfaceLook,
    /// Padding, the gap between adornments and the text, a control high, and `size.length.field` at the control's size
    /// wide where the room allows; a row that lacks room narrows it to `size.length.short`.
    #[style(metrics)]
    metrics: Metrics,
    /// A glyph adornment: its side and colour.
    #[style(icon)]
    glyph: IconLook,
    /// The side of a button adornment: the small control height, whatever the field's size.
    button: f32,
}

impl FieldStyle {
    /// The style a text-like field reads from the theme.
    pub fn at(cx: &StyleCx<'_>) -> FieldStyle {
        let control = cx.control();
        let metrics = Metrics::new()
            .padding(Insets::horizontal(control.pad_x))
            .gap(control.gap)
            .min_size(Vec2::new(cx.tokens.size.length.short, control.height))
            .ideal_width(control.field)
            // Where a row shrinks it, a field narrows to its padding and one glyph; what it shows there (an
            // ellipsis, its adornments) its content measure adds.
            .least_width(2.0 * control.pad_x + control.icon);
        let ink = cx.ink(Ink::OnPanel);
        let off = cx.color(cx.tokens.color.text.disabled);
        let glyph = IconLook::new(control.icon, Stateful::new(ink).off(States::new(ink, ink, ink, off)));
        FieldStyle { surface: cx.field(), metrics, glyph, button: cx.control_of(ControlSize::Sm).height }
    }

    /// The style of a field whose `measure` gives its whole width (its widest value or time): the look, padding and
    /// height of a field, with no field length to widen it and no shortest width.
    #[must_use]
    pub fn sized_by_content(mut self) -> FieldStyle {
        self.metrics = self.metrics.min_size(Vec2::new(0.0, self.metrics.min_size.y)).ideal_width(0.0);
        self
    }

    /// The style of a field with no field length to widen it past its shortest width (`size.length.short`): a field
    /// that keeps that width whatever it shows.
    #[must_use]
    pub(in crate) fn shortest(mut self) -> FieldStyle {
        self.metrics = self.metrics.ideal_width(self.metrics.min_size.x);
        self
    }

    /// The style of a field held at the length `width` (a `size.length` token), whatever value it shows: a ribbon's
    /// font box at the small field length, as wide as a word processor's whichever family it shows. A row that lacks
    /// room still narrows it to `size.length.short`.
    #[must_use]
    pub fn held_at(mut self, width: f32) -> FieldStyle {
        let width = if width.is_finite() { width.max(self.metrics.min_size.x) } else { self.metrics.min_size.x };
        self.metrics = self.metrics.ideal_width(width);
        self
    }

    /// The width of a field that holds `chars` characters: `chars` times the width of a `0` in the body face (CSS's
    /// `ch`), plus the field's padding on both sides. [`held_at`](Self::held_at) takes it as the field's length.
    pub(in crate) fn chars_width(cx: &StyleCx<'_>, chars: u16) -> f32 {
        let digit = cx.text_width(crate::style::TypeRole::Body, "0");
        let digit = if digit.is_finite() && digit > 0.0 { digit } else { 0.0 };
        f32::from(chars) * digit + 2.0 * cx.control().pad_x
    }

    /// The field's padding, gap and minimum size.
    pub fn metrics(&self) -> Metrics {
        self.metrics
    }

    /// The look of a glyph adornment.
    pub fn glyph(&self) -> &IconLook {
        &self.glyph
    }
}

/// The part key of the one text part.
const TEXT: PartKey = PartKey::new("text");

fn text_part<V>() -> TextKey<V> {
    TextKey::new(TEXT)
}

/// The text field every collection's `rename_editor` shows over an item's label: it selects the name on focus, so
/// typing replaces it.
pub(crate) fn rename_field(ui: &mut egui::Ui, draft: Bind<'_, String>, label: egui::Rect, name: &str) -> EditResponse<String> {
    use crate::contract::Show as _;
    TextField::new(name.to_owned(), draft).select_on_focus().show_at(ui, label)
}
