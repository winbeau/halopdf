//! `Checkbox`, `Switch`, `RadioGroup`, `Segmented` and `Rating`.

pub(in crate) mod check;
pub(in crate) mod radio;
pub(crate) mod rating;
pub(crate) mod segmented;
pub(crate) mod switch;
mod words;

pub(crate) mod swatch;
pub(crate) mod swatch_table;

pub use check::Checkbox; /*G17*/
pub(in crate) use check::CheckboxStyle; /*G17*/
pub(in crate) use radio::GroupStyle; /*G18*/
pub use radio::Radio; /*G18*/
pub use radio::RadioGroup; /*G18*/
pub(in crate) use radio::RadioKind; /*G18*/
pub(in crate) use radio::RadioStyle; /*G18*/
pub use rating::Rating; /*G19*/
pub(in crate) use rating::RatingStyle; /*G19*/
pub use segmented::Segmented; /*G20*/
pub(in crate) use segmented::SegmentedStyle; /*G20*/
pub(in crate) use switch::Switch; /*G21*/
pub(in crate) use switch::SwitchStyle; /*G21*/
pub(in crate) use words::ChoiceWords;

pub use swatch::Swatch; /*G22*/
pub use swatch::SwatchFace; /*G22*/
pub(in crate) use swatch::SwatchFill; /*G22*/
pub(in crate) use swatch::SwatchImage; /*G22*/
pub(in crate) use swatch::SwatchMetrics; /*G22*/
pub(in crate) use swatch::SwatchOutput; /*G22*/
pub use swatch::SwatchShape; /*G22*/
pub(in crate) use swatch::SwatchStyle; /*G22*/
pub use swatch_table::SwatchArrangement; /*G23*/
pub(in crate) use swatch_table::SwatchRows; /*G23*/
pub use swatch_table::SwatchTable; /*G23*/
pub(in crate) use swatch_table::SwatchTableOutput; /*G23*/
pub(in crate) use swatch_table::SwatchTableStyle; /*G23*/

/// The well of a check box, radio button or switch track with `radius` corners: the sunken surface, so a bevelled theme
/// draws its bevel, filled with the off fill or the on accent. A flat theme draws the outline as its edge, in the failure
/// colour while the value is invalid.
fn indicator(cx: &crate::style::StyleCx<'_>, radius: egui::CornerRadius) -> crate::style::SurfaceLook {
    use crate::style::{Flags, SurfaceKind, SurfaceLook};
    let mut look = SurfaceLook::new(well(cx).on(on_fill(cx).off)).kind(SurfaceKind::Sunken).radius(radius).border_replaces_edge();
    if matches!(cx.surface(SurfaceKind::Sunken).edge, crate::style::SurfaceEdge::Border(_)) {
        let edge = outline(cx).on(on_fill(cx).off).when(Flags::INVALID, cx.tone(craft_theme::variant::Tone::Bad));
        look = look.border(edge, cx.tokens.stroke.medium);
    }
    look
}

/// The well of a quiet check box: dark in either state with a thin faint edge, so the box reads over a picture and
/// its checked state is told by the mark alone.
fn quiet_indicator(cx: &crate::style::StyleCx<'_>, radius: egui::CornerRadius) -> crate::style::SurfaceLook {
    use crate::style::{SurfaceKind, SurfaceLook};
    use craft_theme::{Stateful, States};
    let dark = cx.color(cx.tokens.color.surface.scrim);
    let edge = cx.color(cx.tokens.color.text.faint);
    let fill = Stateful::new(dark).off(States::new(dark, dark, dark, dark));
    SurfaceLook::new(fill).kind(SurfaceKind::Sunken).radius(radius).border(Stateful::new(edge), cx.tokens.stroke.thin)
}

/// The mark of a quiet check box: `text.on_strong`, white in every theme, in both states: the well under it is the
/// scrim, dark in every theme.
fn quiet_mark(cx: &crate::style::StyleCx<'_>) -> craft_theme::Stateful<crate::style::StyleColor> {
    craft_theme::Stateful::new(cx.color(cx.tokens.color.text.on_strong))
}

/// The fill of a check box, radio button or switch track while off: a field's well, the state layer's press fill while
/// pressed, and the panel while disabled, so a disabled off control is an empty frame.
fn well(cx: &crate::style::StyleCx<'_>) -> craft_theme::Stateful<crate::style::StyleColor> {
    use craft_theme::{Stateful, States};
    let colors = &cx.tokens.color;
    let (well, pressed, disabled) = (cx.color(colors.control.well), cx.color(colors.state.pressed), cx.color(colors.state.disabled_fill));
    Stateful::new(well).off(States::new(well, well, pressed, disabled))
}

/// The fill of a check box, radio button or switch track while on: the accent, its pressed shade while pressed, and
/// `text.disabled` while disabled.
fn on_fill(cx: &crate::style::StyleCx<'_>) -> craft_theme::Stateful<crate::style::StyleColor> {
    use craft_theme::{Stateful, States};
    let accent = &cx.tokens.color.accent;
    let (solid, pressed, disabled) = (cx.color(accent.solid), cx.color(accent.pressed), cx.color(cx.tokens.color.text.disabled));
    Stateful::new(solid).off(States::new(solid, solid, pressed, disabled))
}

/// The mark on an on-accent fill (check, dash, dot): `text.on_accent`, and the panel while disabled, cut into the
/// disabled box.
fn mark(cx: &crate::style::StyleCx<'_>) -> craft_theme::Stateful<crate::style::StyleColor> {
    use craft_theme::{Stateful, States};
    let colors = &cx.tokens.color;
    let (mark, disabled) = (cx.color(colors.text.on_accent), cx.color(colors.state.disabled_fill));
    Stateful::new(mark).off(States::new(mark, mark, mark, disabled))
}

/// The outline of a check box, radio button or switch track: `text.faint`, moved only as far as it needs to be
/// identifiable on the well and on the panel and raised surfaces; `text.muted` under the pointer.
fn outline(cx: &crate::style::StyleCx<'_>) -> craft_theme::Stateful<crate::style::StyleColor> {
    use craft_theme::{Contrast, Stateful, States};
    let colors = &cx.tokens.color;
    let high = cx.contrast() == Contrast::High;
    let rest =
        cx.color(craft_theme::identifiable_outline(colors.text.faint, colors.control.well, &[colors.surface.panel, colors.surface.raised], high));
    let (muted, disabled) = (cx.color(colors.text.muted), cx.color(colors.text.disabled));
    Stateful::new(rest).off(States::new(rest, muted, muted, disabled))
}
