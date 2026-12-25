//! [`empty_state`] is the one empty-state look pages share: a white card centred in the room left, with a tinted icon
//! badge, a short title, one line of hint and the page's actions as buttons, so an empty page reads as one calm
//! invitation instead of a line of text in a corner. Every colour, radius and size comes from the theme tokens.

use egui::{Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use halopdf_behavior::IconId;
use halopdf_theme::TypeRole;
use halopdf_theme::variant::Variant;
use halopdf_ui::buttons::Button;
use halopdf_ui::contract::{Props as _, Show as _};
use halopdf_ui::display::{Shade, Text};
use halopdf_ui::primitives::IconSpec;
use halopdf_ui::runtime::env::Env;
use halopdf_ui::style::{DataColor, StyleCx};

fn color(c: halopdf_theme::color::Rgba) -> Color32 {
    let [r, g, b, a] = c.0;
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// An empty page's invitation: what to do first and the buttons that do it.
pub(crate) struct EmptyState<'a> {
    /// The badge's icon.
    pub(crate) icon: &'static str,
    /// What the page is waiting for, a few words.
    pub(crate) title: &'a str,
    /// One line on how to start (drop or choose).
    pub(crate) hint: &'a str,
    /// The buttons, the first the main one.
    pub(crate) actions: &'a [&'a str],
}

/// The widest an empty-state card grows, so on a wide window it stays a card and the hint stays one line.
const EMPTY_MOST_WIDTH: f32 = 600.0;
/// The card's height: room for the badge, the two lines and the buttons with the roomy padding around them.
const EMPTY_HEIGHT: f32 = 280.0;
/// The badge's side.
const BADGE: f32 = 64.0;

/// Shows `state` as a card centred in the room left in `ui` (a little above the middle, where the eye rests) and
/// returns the index of the action the user ran.
pub(crate) fn empty_state(ui: &mut Ui, salt: &str, state: &EmptyState<'_>) -> Option<usize> {
    let env = Env::of(ui);
    let tokens = env.tokens.clone();
    let c = &tokens.color;
    let room = ui.available_rect_before_wrap();
    let width = room.width().min(EMPTY_MOST_WIDTH);
    // The room past the gap and the card, when the room is bounded; a measuring pass (unbounded) takes just the card.
    let lead = tokens.space.gap.section;
    let spare = if room.height().is_finite() { (room.height() - lead - EMPTY_HEIGHT).max(0.0) } else { 0.0 };
    let top = room.top() + lead + (spare * 0.4).min(tokens.space.inset.screen * 6.0);
    let card = Rect::from_min_size(pos2(room.center().x - width / 2.0, top), vec2(width, EMPTY_HEIGHT));
    ui.allocate_rect(Rect::from_min_max(room.min, pos2(room.right(), card.bottom())), Sense::hover());

    // The card only lights up under the pointer; the buttons are its actions, so a press on one is never taken by
    // the card, and the title and hint are read as the text they are.
    let hovered = ui.rect_contains_pointer(card);
    let radius = CornerRadius::same(tokens.shape.radius.surface.round().clamp(0.0, 255.0) as u8);
    let painter = ui.painter_at(card.expand(16.0));
    if hovered {
        let shadow = egui::epaint::Shadow { offset: [0, 4], blur: 18, spread: 0, color: color(c.surface.shadow).gamma_multiply(0.5) };
        painter.add(shadow.as_shape(card, radius));
    }
    painter.rect_filled(card, radius, color(c.surface.panel));
    // The empty state is the page's one frame, so it keeps a visible edge where the surface border is a whisper.
    let edge = if hovered { color(c.accent.border) } else { color(c.line.control_edge) };
    painter.rect_stroke(card, radius, Stroke::new(tokens.stroke.thin, edge), StrokeKind::Inside);

    // The column: badge, title, hint, buttons, centred as one block.
    let typo = &tokens.typography;
    let button_h = tokens.size.control.md;
    let gap = tokens.space.gap.item;
    let block = BADGE + tokens.space.pad.regular + typo.heading.line_height + gap * 0.5 + typo.body.line_height + tokens.space.pad.roomy + button_h;
    let mut y = card.center().y - block / 2.0;
    let badge = Rect::from_center_size(pos2(card.center().x, y + BADGE / 2.0), vec2(BADGE, BADGE));
    painter.rect_filled(badge, CornerRadius::same((BADGE / 2.0) as u8), color(c.accent.soft));
    let icon = Rect::from_center_size(badge.center(), vec2(tokens.size.icon.lg * 1.25, tokens.size.icon.lg * 1.25));
    let _ =
        halopdf_ui::display::Icon::new(IconSpec::svg(IconId::new(state.icon)).data_color(DataColor::new(color(c.accent.solid)))).show_at(ui, icon);
    y = badge.bottom() + tokens.space.pad.regular;

    // Every width is measured before anything is shown, so the measuring borrow ends first.
    let (title_w, hint_w, widths) = {
        let style = StyleCx::of_env(ui.ctx(), &env);
        let widths: Vec<f32> = state
            .actions
            .iter()
            .map(|a| (style.text_width(TypeRole::Body, a) + tokens.space.pad.roomy * 2.0).max(tokens.size.dialog.button))
            .collect();
        (style.text_width(TypeRole::Heading, state.title), style.text_width(TypeRole::Body, state.hint), widths)
    };
    let inner = width - tokens.space.pad.roomy * 2.0;
    let centred = |w: f32, top: f32, h: f32| {
        let w = (w + 2.0).min(inner);
        Rect::from_min_size(pos2(card.center().x - w / 2.0, top), vec2(w, h))
    };
    let at = centred(title_w, y, typo.heading.line_height);
    let _ = Text::new(state.title.to_string()).role(TypeRole::Heading).show_at(ui, at);
    y += typo.heading.line_height + gap * 0.5;
    let at = centred(hint_w, y, typo.body.line_height);
    let _ = Text::new(state.hint.to_string()).shade(Shade::Muted).show_at(ui, at);
    y += typo.body.line_height + tokens.space.pad.roomy;

    // The buttons, side by side and centred, each as wide as its words plus the roomy padding.
    let total = widths.iter().sum::<f32>() + gap * (widths.len().saturating_sub(1)) as f32;
    let mut x = card.center().x - total / 2.0;
    let rects: Vec<Rect> = widths
        .iter()
        .map(|w| {
            let rect = Rect::from_min_size(pos2(x, y), vec2(*w, button_h));
            x += w + gap;
            rect
        })
        .collect();
    let mut ran = None;
    for (k, (label, rect)) in state.actions.iter().zip(&rects).enumerate() {
        let variant = if k == 0 { Variant::PRIMARY } else { Variant::SECONDARY };
        if Button::new(label.to_string()).id_salt(("empty-action", salt, k)).variant(variant).show_at(ui, *rect).clicked() {
            ran = Some(k);
        }
    }
    ran
}
