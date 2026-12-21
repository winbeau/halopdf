//! Action cards: the white, softly rounded cards Home lays its tools out as. Each card is a tinted icon chip and a
//! name, in a grid that fills the row it is given, so a short list spreads across the width instead of leaving one
//! side empty.
//!
//! Every colour, radius and size comes from the theme tokens (app-agents.md rule 14). The grid is a list box in the
//! accessibility tree and each card a list item named by its visible label; a card takes keyboard focus, shows the
//! focus ring and activates on Enter or Space like a button (rule 21).
//!
//! [`empty_state`] is the one empty-state look every page shares: a white card centred in the room left, with a tinted
//! icon badge, a short title, one line of hint and the page's actions as buttons, so an empty page reads as one calm
//! invitation instead of a line of text in a corner.

use craft::behavior::IconId;
use craft::theme::TypeRole;
use craft::theme::variant::Variant;
use craft::ui::buttons::{Button, IconButton};
use craft::ui::contract::{Props as _, Show as _};
use craft::ui::display::{Shade, Text};
use craft::ui::primitives::IconSpec;
use craft::ui::runtime::env::Env;
use craft::ui::style::{DataColor, StyleCx};
use egui::{Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};

/// One card: its name, icon and the hue its icon chip is tinted with.
pub(crate) struct ActionCard<'a> {
    pub(crate) label: &'a str,
    pub(crate) icon: &'static str,
    pub(crate) hue: [u8; 3],
}

/// What the user did to a grid of cards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CardEvent {
    /// The card at this index was activated (click, Enter or Space).
    Open(usize),
    /// The hover action of the card at this index (its small close button) was clicked.
    Remove(usize),
}

/// The least width of a card; the grid fits as many columns as this allows and stretches them to fill the row.
const CARD_LEAST: f32 = 188.0;
/// The most columns a grid shows, so cards on a very wide window stay card-shaped instead of turning into bars.
const MOST_COLUMNS: usize = 6;
/// The card's height: the chip plus the card padding above and below.
const CARD_HEIGHT: f32 = 64.0;
/// The side of the tinted icon chip.
const CHIP: f32 = 36.0;

fn color(c: craft::theme::color::Rgba) -> Color32 {
    let [r, g, b, a] = c.0;
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// Shows `cards` as a grid named `name` (its accessible name). `removable` gives each card a small close button
/// while it is hovered or focused, named `remove_label`.
pub(crate) fn card_grid(ui: &mut Ui, name: &str, cards: &[ActionCard<'_>], removable: Option<&str>) -> Vec<CardEvent> {
    let mut events = Vec::new();
    if cards.is_empty() {
        return events;
    }
    let tokens = Env::of(ui).tokens.clone();
    let gap = tokens.space.gap.card_column;
    let width = ui.available_width().max(CARD_LEAST);
    let columns = (((width + gap) / (CARD_LEAST + gap)).floor() as usize).clamp(1, MOST_COLUMNS);
    let card_w = ((width - gap * (columns as f32 - 1.0)) / columns as f32).floor();
    let rows = cards.len().div_ceil(columns);
    let height = rows as f32 * CARD_HEIGHT + (rows as f32 - 1.0) * tokens.space.gap.card_row;
    let (grid_rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let builder = UiBuilder::new().max_rect(grid_rect).accessibility_label(name.to_string());
    ui.scope_builder(builder, |ui| {
        let list_id = ui.unique_id();
        ui.ctx().accesskit_node_builder(list_id, |node| node.set_role(egui::accesskit::Role::ListBox));
        for (at, card) in cards.iter().enumerate() {
            let (row, column) = (at / columns, at % columns);
            let min =
                pos2(grid_rect.left() + column as f32 * (card_w + gap), grid_rect.top() + row as f32 * (CARD_HEIGHT + tokens.space.gap.card_row));
            let rect = Rect::from_min_size(min, vec2(card_w, CARD_HEIGHT));
            if let Some(event) = one_card(ui, &tokens, at, rect, card, removable) {
                events.push(event);
            }
        }
    });
    events
}

fn one_card(
    ui: &mut Ui,
    tokens: &craft::ui::style::UiTokens,
    at: usize,
    rect: Rect,
    card: &ActionCard<'_>,
    removable: Option<&str>,
) -> Option<CardEvent> {
    let id = ui.scope_id().with(("action-card", at));
    let response = ui.interact(rect, id, Sense::click());
    let label = card.label.to_string();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ListItem, true, label.clone()));
    let c = &tokens.color;
    let radius = CornerRadius::same(tokens.shape.radius.surface.round().clamp(0.0, 255.0) as u8);
    let hovered = response.hovered() || response.has_focus();
    let pressed = response.is_pointer_button_down_on();
    let painter = ui.painter_at(rect.expand(8.0));
    // A soft lift on hover: the shadow token, offset down.
    if hovered && !pressed {
        let shadow = egui::epaint::Shadow { offset: [0, 3], blur: 12, spread: 0, color: color(c.surface.shadow).gamma_multiply(0.55) };
        painter.add(shadow.as_shape(rect, radius));
    }
    let fill = if pressed { color(c.state.pressed) } else { color(c.surface.panel) };
    painter.rect_filled(rect, radius, fill);
    let edge = if hovered { color(c.accent.border) } else { color(c.line.border) };
    painter.rect_stroke(rect, radius, Stroke::new(tokens.stroke.thin, edge), StrokeKind::Inside);
    if response.has_focus() {
        painter.rect_stroke(rect, radius, Stroke::new(tokens.stroke.focus, color(c.line.focus)), StrokeKind::Outside);
    }
    let pad = tokens.space.pad.regular;
    let chip = Rect::from_min_size(pos2(rect.left() + pad, rect.center().y - CHIP / 2.0), vec2(CHIP, CHIP));
    let hue = Color32::from_rgb(card.hue[0], card.hue[1], card.hue[2]);
    let chip_radius = CornerRadius::same((tokens.shape.radius.control + 2.0).round().clamp(0.0, 255.0) as u8);
    painter.rect_filled(chip, chip_radius, hue.gamma_multiply(0.14));
    let icon = Rect::from_center_size(chip.center(), vec2(tokens.size.icon.lg, tokens.size.icon.lg));
    let _ = craft::ui::display::Icon::new(IconSpec::svg(IconId::new(card.icon)).data_color(DataColor::new(hue))).show_at(ui, icon);
    let close_side = tokens.size.control.sm;
    let text_end = if removable.is_some() { rect.right() - pad - close_side } else { rect.right() - pad };
    let line = tokens.typography.body_strong.line_height;
    let text = Rect::from_min_max(pos2(chip.right() + pad * 0.85, rect.center().y - line / 2.0), pos2(text_end, rect.center().y + line / 2.0));
    let _ = Text::new(card.label.to_string()).role(TypeRole::BodyStrong).show_at(ui, text);
    let mut event = response.clicked().then_some(CardEvent::Open(at));
    let card_press = response.clicked().then(|| ui.input(|i| i.pointer.interact_pos())).flatten();
    if let Some(remove_label) = removable
        && (hovered || ui.rect_contains_pointer(rect))
    {
        let close = Rect::from_center_size(
            pos2(rect.right() - pad * 0.6 - close_side / 2.0, rect.top() + pad * 0.6 + close_side / 2.0),
            vec2(close_side, close_side),
        );
        let out = IconButton::new(IconId::new("close")).id_salt(("remove-card", at)).label(remove_label.to_string()).show_at(ui, close);
        // The card's own press covers the button (it is hit first), so a click that lands on the button reaches the
        // card: it is the button's click, not a click that opens the card.
        if out.clicked() || card_press.is_some_and(|pos| close.contains(pos)) {
            event = Some(CardEvent::Remove(at));
        }
    }
    event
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
    let _ = craft::ui::display::Icon::new(IconSpec::svg(IconId::new(state.icon)).data_color(DataColor::new(color(c.accent.solid)))).show_at(ui, icon);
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
