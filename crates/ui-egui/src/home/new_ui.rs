//! Home's New section: a thumbnail for each way to start a document, and the tools the user pinned.

use egui::{Color32, CornerRadius, Id, Rect, Sense, Shape, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2};
use halopdf_engine::catalog::{self, ToolGroup};
use halopdf_ui::contract::overlay::Trigger;
use halopdf_ui::contract::{Show as _, ShowContainer as _};
use halopdf_ui::menu::{Menu, MenuItem};

use super::{Asked, Page, Pick, Place, color, focus_ring, font, icon, line, radius};
use crate::HaloPdfApp;
use crate::chrome::ribbon::{OfficePickKind, pick_office_to_pdf};

/// A card's width.
const CARD_WIDE: f32 = 100.0;
/// A thumbnail's page.
const PAGE: egui::Vec2 = egui::vec2(90.0, 115.0);
/// The room under a thumbnail for its name, two lines.
const NAME_HIGH: f32 = 36.0;

/// A thumbnail of New.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewCard {
    Blank,
    Images,
    Word,
    PowerPoint,
    Clipboard,
    Combine,
    Scan,
    More,
}

impl NewCard {
    pub(super) const ALL: [NewCard; 8] =
        [Self::Blank, Self::Images, Self::Word, Self::PowerPoint, Self::Clipboard, Self::Combine, Self::Scan, Self::More];

    pub(super) fn id(self) -> Id {
        Id::unique(("home-new", self as u8))
    }

    fn label(self) -> &'static str {
        match self {
            Self::Blank => tl!("Blank document"),
            Self::Images => tl!("From images"),
            Self::Word => tl!("From Word"),
            Self::PowerPoint => tl!("From PowerPoint"),
            Self::Clipboard => tl!("From clipboard"),
            Self::Combine => tl!("Combine files"),
            Self::Scan => tl!("Recognize scans"),
            Self::More => tl!("More"),
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Blank => "conv-blank-pdf",
            Self::Images => "conv-img-pdf",
            Self::Word => "conv-word-pdf",
            Self::PowerPoint => "conv-ppt-pdf",
            Self::Clipboard => "conv-clip-pdf",
            Self::Combine => "fluent-merge-24",
            Self::Scan => "fluent-scan-text-24",
            Self::More => "fluent-more",
        }
    }

    /// What the card starts.
    pub(super) fn run(self, app: &mut HaloPdfApp, ctx: &egui::Context) {
        let command = match self {
            Self::Blank => "create.blank",
            Self::Images => "create.images",
            Self::Clipboard => "create.clipboard",
            Self::Combine => "page.combine",
            // Picks files and recognizes their text; the current document's command needs one open.
            Self::Scan => "ocr.recognize_batch",
            Self::Word => return pick_office_to_pdf(app, OfficePickKind::Word),
            Self::PowerPoint => return pick_office_to_pdf(app, OfficePickKind::PowerPoint),
            Self::More => return,
        };
        app.execute(ctx, command);
    }
}

/// The rows of More's menu.
const MORE: [(&str, &str); 2] = [("create.excel", "From Excel…"), ("create.multiple", "From several files…")];

pub(super) fn run_more(app: &mut HaloPdfApp, ctx: &egui::Context, which: &str) {
    match which {
        "create.excel" => pick_office_to_pdf(app, OfficePickKind::Excel),
        command => {
            app.execute(ctx, command);
        }
    }
}

impl Page<'_> {
    /// The New heading, which folds the thumbnails away, the thumbnails, and the pinned tools.
    pub(super) fn new_section(&mut self, app: &HaloPdfApp, ui: &mut Ui) {
        self.new_head(ui);
        if !self.state.new_collapsed || self.state.place == Place::New {
            self.cards(ui);
        }
        self.pinned_tools(app, ui);
    }

    fn new_head(&mut self, ui: &mut Ui) {
        let height = self.tokens.size.control.md;
        let size = self.tokens.typography.title.size;
        let c = self.tokens.color;
        let words = ui.fonts_mut(|fonts| fonts.layout_no_wrap(tl!("New").to_owned(), font(size), color(c.text.normal)));
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        if self.state.place == Place::New {
            // All there is on the page: nothing to fold away.
            ui.painter().galley(pos2(row.left(), row.center().y - words.size().y / 2.0), words, color(c.text.normal));
            return;
        }
        let rect = Rect::from_min_size(row.min, vec2(words.size().x + 32.0, height));
        let id = Id::unique("home-new-head");
        self.stop(ui, id);
        let response = ui.interact(rect, id, Sense::click());
        let open = !self.state.new_collapsed;
        let fold = if open { tl!("Collapse {name}") } else { tl!("Expand {name}") };
        let said = crate::i18n::fmt(fold, &[("name", tl!("New"))]);
        response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, said.clone()));
        let chevron = if open { "fluent-chevron-down" } else { "fluent-chevron-right" };
        icon(ui, chevron, Rect::from_center_size(pos2(rect.left() + 8.0, rect.center().y), vec2(16.0, 16.0)), None);
        ui.painter().galley(pos2(rect.left() + 22.0, rect.center().y - words.size().y / 2.0), words, color(c.text.normal));
        focus_ring(ui, &response, rect, radius(self.tokens.shape.radius.control), &self.tokens);
        if response.clicked() {
            self.state.new_collapsed = open;
        }
    }

    fn cards(&mut self, ui: &mut Ui) {
        let gap = self.tokens.space.gap.item;
        let columns = (((ui.available_width() + gap) / (CARD_WIDE + gap)).floor() as usize).clamp(1, NewCard::ALL.len());
        let builder = egui::UiBuilder::new().accessibility_label(tl!("New").to_owned());
        ui.scope_builder(builder, |ui| {
            let list = ui.unique_id();
            ui.ctx().accesskit_node_builder(list, |node| node.set_role(egui::accesskit::Role::ListBox));
            for row in NewCard::ALL.chunks(columns) {
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), PAGE.y + 8.0 + NAME_HIGH), Sense::hover());
                for (at, card) in row.iter().enumerate() {
                    let min = pos2(rect.left() + at as f32 * (CARD_WIDE + gap), rect.top());
                    self.card(ui, Rect::from_min_size(min, vec2(CARD_WIDE, rect.height())), *card);
                }
            }
        });
    }

    fn card(&mut self, ui: &mut Ui, rect: Rect, card: NewCard) {
        let id = card.id();
        // One of them is a Tab stop, the selected one or else the first; the arrows go along them.
        let stop = match self.state.selected {
            Some(Pick::New(selected)) => selected == card,
            _ => card == NewCard::Blank,
        };
        if stop {
            self.stop(ui, id);
        } else {
            self.ids.push(id);
        }
        let response = ui.interact(rect, id, Sense::click());
        let selected = self.state.selected == Some(Pick::New(card));
        response.widget_info(|| WidgetInfo::labeled(egui::Role::ListItem, true, card.label()));
        super::say_selected(ui, id, selected);
        if selected && self.focus {
            response.request_focus();
            response.scroll_to_me(None);
        }
        if response.has_focus() {
            // The arrows move along the thumbnails, not egui's focus.
            ui.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
            if !selected {
                self.state.selected = Some(Pick::New(card));
            }
        }
        if response.clicked() {
            self.state.selected = Some(Pick::New(card));
            response.request_focus();
        }
        if super::pressed(&response) && card != NewCard::More {
            self.asked.push(Asked::Run(card));
        }

        let c = self.tokens.color;
        let page = Rect::from_min_size(pos2(rect.center().x - PAGE.x / 2.0, rect.top() + 2.0), PAGE);
        if response.hovered() {
            ui.painter().rect_filled(rect.expand2(vec2(2.0, 4.0)), radius(self.tokens.shape.radius.surface), color(c.state.hover));
        }
        self.paint_page(ui, page);
        let side = if card == NewCard::More { 28.0 } else { 40.0 };
        let ink = (card == NewCard::More).then(|| color(c.text.muted));
        icon(ui, card.icon(), Rect::from_center_size(page.center(), vec2(side, side)), ink);
        let corners = radius(self.tokens.shape.radius.control);
        if selected {
            ui.painter().rect_stroke(page, corners, Stroke::new(3.0, color(c.accent.solid)), StrokeKind::Outside);
        } else if response.hovered() {
            ui.painter().rect_stroke(page, corners, Stroke::new(self.tokens.stroke.thin, color(c.accent.border)), StrokeKind::Outside);
        }
        if response.has_focus() {
            ui.painter().rect_stroke(page.expand(4.0), corners, Stroke::new(self.tokens.stroke.focus, color(c.line.focus)), StrokeKind::Outside);
        }

        // The name, up to two lines, centred; on the accent when selected.
        let size = self.tokens.typography.caption.size + 1.0;
        let text_ink = color(if selected { c.text.on_accent } else { c.text.normal });
        let mut job = egui::text::LayoutJob::simple(card.label().to_owned(), font(size), text_ink, rect.width() - 6.0);
        job.wrap.max_rows = 2;
        job.halign = egui::Align::Center;
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
        let top = page.bottom() + 8.0;
        if selected {
            let back = Rect::from_center_size(pos2(rect.center().x, top + galley.size().y / 2.0), galley.size() + vec2(10.0, 2.0));
            ui.painter().rect_filled(back, corners, color(c.accent.solid));
        }
        ui.painter().galley(pos2(rect.center().x, top), galley, text_ink);

        if card == NewCard::More {
            let asked = &mut self.asked;
            Menu::new(tl!("More").to_owned()).opened_by(&response, Trigger::Click).show(ui, |ui, _| {
                for (command, label) in MORE {
                    if MenuItem::new(tl!(label).to_owned()).show(ui).ran {
                        asked.push(Asked::More(command));
                    }
                }
            });
        }
    }

    /// A sheet of paper with a folded corner.
    fn paint_page(&self, ui: &Ui, page: Rect) {
        let c = &self.tokens.color;
        let fold = 16.0;
        let edge = Stroke::new(self.tokens.stroke.thin, color(c.line.control_edge));
        let corner = pos2(page.right() - fold, page.top());
        let turned = pos2(page.right(), page.top() + fold);
        let outline = vec![page.left_top(), corner, turned, page.right_bottom(), page.left_bottom()];
        ui.painter().add(Shape::convex_polygon(outline, color(c.surface.background), edge));
        let flap = vec![corner, pos2(corner.x, turned.y), turned];
        ui.painter().add(Shape::convex_polygon(flap, color(c.surface.panel), edge));
    }

    /// The tools the user pinned, as a row of small buttons under New.
    fn pinned_tools(&mut self, app: &HaloPdfApp, ui: &mut Ui) {
        let tools: Vec<&'static ToolGroup> = app.pinned_tools.iter().filter_map(|id| catalog::group(id)).collect();
        if tools.is_empty() {
            return;
        }
        let height = self.tokens.size.control.md + 4.0;
        let size = self.tokens.typography.body.size;
        let c = self.tokens.color;
        let builder = egui::UiBuilder::new().accessibility_label(tl!("Pinned Tools").to_owned());
        ui.scope_builder(builder, |ui| {
            let list = ui.unique_id();
            ui.ctx().accesskit_node_builder(list, |node| node.set_role(egui::accesskit::Role::ListBox));
            ui.horizontal_wrapped(|ui| {
                for group in tools {
                    let label = tl!(group.label);
                    let words = ui.fonts_mut(|fonts| fonts.layout_no_wrap(label.to_owned(), font(size), Color32::PLACEHOLDER)).size().x;
                    let (rect, _) = ui.allocate_exact_size(vec2(words + 58.0, height), Sense::hover());
                    let id = Id::unique(("home-pinned", group.id));
                    self.stop(ui, id);
                    let response = ui.interact(rect, id, Sense::click());
                    response.widget_info(|| WidgetInfo::labeled(egui::Role::ListItem, true, label));
                    let corners = CornerRadius::same(6);
                    let over = ui.rect_contains_pointer(rect);
                    ui.painter().rect_filled(rect, corners, color(if over { c.state.hover } else { c.surface.background }));
                    focus_ring(ui, &response, rect, corners, &self.tokens);
                    let [r, g, b] = group.hue;
                    let picture = Rect::from_center_size(pos2(rect.left() + 17.0, rect.center().y), vec2(16.0, 16.0));
                    icon(ui, group.icon, picture, Some(Color32::from_rgb(r, g, b)));
                    line(ui, pos2(rect.left() + 30.0, rect.center().y - size * 0.7), words + 1.0, label, size, color(c.text.normal));
                    let close = Rect::from_center_size(pos2(rect.right() - 13.0, rect.center().y), vec2(20.0, 20.0));
                    let pressed = response.clicked().then(|| ui.input(|i| i.pointer.interact_pos())).flatten();
                    let close_id = Id::unique(("home-unpin-tool", group.id));
                    let mut unpin = false;
                    if over || response.has_focus() || ui.memory(|m| m.has_focus(close_id)) {
                        self.stop(ui, close_id);
                        let button = ui.interact(close, close_id, Sense::click());
                        button.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, tl!("Unpin")));
                        focus_ring(ui, &button, close, corners, &self.tokens);
                        icon(ui, "fluent-dismiss", close.shrink(4.0), None);
                        unpin = button.clicked() || pressed.is_some_and(|at| close.contains(at));
                    }
                    if unpin {
                        self.asked.push(Asked::UnpinTool(group.id));
                    } else if response.clicked() {
                        self.asked.push(Asked::SelectTool(group.id));
                    }
                }
            });
        });
    }
}
