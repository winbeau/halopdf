//! Home: the start page, as Word for Mac's. A rail of icons at the start; New with its thumbnails above; the recent
//! files, the favourites and the pinned folders below. One click starts or opens what it is on. Cancel, at the foot, goes
//! back to the document that was in front.

use egui::{Color32, CornerRadius, FontId, Id, Key, Modifiers, Rect, Response, Sense, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo, pos2, vec2};
use halopdf_behavior::IconId;
use halopdf_ui::buttons::Button;
use halopdf_ui::contract::{Props as _, Show as _};
use halopdf_ui::display::Text;
use halopdf_ui::primitives::IconSpec;
use halopdf_ui::runtime::env::Env;
use halopdf_ui::runtime::focus::{self, FocusTarget};
use halopdf_ui::runtime::toast::ToastId;
use halopdf_ui::style::{DataColor, UiTokens};
use halopdf_ui::text::TextField;

use crate::{HaloPdfApp, RecentFile};

pub mod folders_ui;
mod list_ui;
mod new_ui;
pub mod recent;

pub use new_ui::NewCard;
use recent::RecentSort;

/// The widest the page's content grows.
const CONTENT_WIDE: f32 = 1180.0;
/// The room kept for the scroll bar.
const SCROLL_BAR: f32 = 14.0;
/// The rail's width.
const RAIL_WIDE: f32 = 80.0;
/// A rail item's height.
const RAIL_ITEM: f32 = 56.0;
/// The height of the row of buttons at the foot.
const FOOT_HIGH: f32 = 52.0;

/// The part of the page that the rail shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    /// New and the lists.
    #[default]
    Home,
    New,
    /// The lists.
    Recent,
}

/// The list under New.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HomeTab {
    #[default]
    Recent,
    Favourites,
    Folders,
}

/// What is selected on the page: a New thumbnail or a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    New(NewCard),
    File(String),
}

/// What a notice of Home's does when its button is pressed.
#[derive(Debug)]
pub(crate) enum NoticeAction {
    /// Bring back the recent files as they were before they were cleared.
    UndoClear(Vec<RecentFile>),
    /// Take a file that wasn't found off the list.
    Remove(String),
    /// Show a file the app wrote in its folder.
    Reveal(std::path::PathBuf),
}

/// What Home keeps between frames. Only the sort order and whether New is collapsed are saved.
#[derive(Debug, Default)]
pub struct HomeState {
    pub place: Place,
    pub tab: HomeTab,
    /// What has been typed to narrow the lists.
    pub filter: String,
    pub selected: Option<Pick>,
    pub sort: RecentSort,
    pub new_collapsed: bool,
    /// The tab (view key) that was in front last, which Cancel goes back to.
    pub(crate) back: Option<u64>,
    /// The notices with a button that are showing.
    pub(crate) notices: Vec<(ToastId, NoticeAction)>,
    /// The file whose menu the keyboard opened.
    menu_for: Option<String>,
    /// The selected thing is to take the focus.
    pub(crate) focus_selected: bool,
    /// The widgets of the page that keys act on, as the last pass drew them.
    ids: Vec<Id>,
    /// The filter field as the last pass showed it.
    filter_field: Option<Id>,
    /// Give the filter field the keyboard once it has been shown.
    focus_filter: bool,
}

/// What the page asked for while it was drawn; it runs once everything has been shown.
enum Asked {
    Open(String),
    OpenDialog,
    Run(NewCard),
    More(&'static str),
    Command(&'static str),
    Cancel,
    Remove(String),
    Favourite(String, String),
    Reveal(String),
    Copy(String),
    ClearRecent,
    PinFolder,
    Unpin(String),
    Fold(String),
    Expand(String),
    SelectTool(&'static str),
    UnpinTool(&'static str),
}

/// What the parts of the page share while they are drawn.
struct Page<'a> {
    tokens: std::sync::Arc<UiTokens>,
    asked: Vec<Asked>,
    ids: Vec<Id>,
    state: &'a mut HomeState,
    /// Move the focus to the selected thing in this pass.
    focus: bool,
}

fn color(c: halopdf_theme::color::Rgba) -> Color32 {
    let [r, g, b, a] = c.0;
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn font(size: f32) -> FontId {
    FontId::proportional(size)
}

/// Paints `text` on one line from `at`, cut with an ellipsis at `width`; returns the width it took.
fn line(ui: &Ui, at: egui::Pos2, width: f32, text: &str, size: f32, ink: Color32) -> f32 {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font(size), ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(0.0));
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let taken = galley.size().x;
    ui.painter().galley(at, galley, ink);
    taken
}

/// Tells assistive technology which of a list's rows, or of the tabs, is selected.
fn say_selected(ui: &Ui, id: Id, selected: bool) {
    ui.ctx().accesskit_node_builder(id, |node| node.set_selected(selected));
}

/// Whether `response` was clicked, the second click of a double click aside: that one is still on what the first has started,
/// for whoever is used to two.
fn pressed(response: &Response) -> bool {
    response.clicked() && !response.double_clicked() && !response.triple_clicked()
}

/// The ring a widget shows while it has the keyboard.
fn focus_ring(ui: &Ui, response: &Response, rect: Rect, radius: CornerRadius, tokens: &UiTokens) {
    if response.has_focus() {
        ui.painter().rect_stroke(rect, radius, Stroke::new(tokens.stroke.focus, color(tokens.color.line.focus)), StrokeKind::Inside);
    }
}

fn radius(value: f32) -> CornerRadius {
    CornerRadius::same(value.round().clamp(0.0, 255.0) as u8)
}

fn icon(ui: &mut Ui, name: &'static str, rect: Rect, ink: Option<Color32>) {
    let mut spec = IconSpec::svg(IconId::new(name));
    if let Some(ink) = ink {
        spec = spec.data_color(DataColor::new(ink));
    }
    let _ = halopdf_ui::display::Icon::new(spec).show_at(ui, rect);
}

/// Draws Home.
pub fn show(app: &mut HaloPdfApp, ui: &mut Ui) {
    app.refresh_pinned(ui.input(|i| i.time));
    // The page is also drawn disabled, to be measured, and a disabled widget gives up the focus: it is given back.
    let held = ui.is_sizing_pass().then(|| ui.memory(|m| m.focused())).flatten();
    let tokens = Env::of(ui).tokens.clone();
    // A widget gives up its focus on a press elsewhere, so a move asked for by the rail waits until the press is over.
    let waiting = std::mem::take(&mut app.home.focus_selected);
    let focus = waiting && !ui.input(|i| i.pointer.any_down() || i.pointer.any_click());
    let mut state = std::mem::take(&mut app.home);
    state.focus_selected = waiting && !focus;
    if waiting {
        ui.ctx().request_repaint();
    }
    // With nothing kept there is no Recent list.
    if app.recent_limit == 0 && state.place == Place::Recent {
        state.place = Place::Home;
    }
    if app.recent_limit == 0 && state.tab == HomeTab::Recent {
        state.tab = if app.pinned.folders.is_empty() { HomeTab::Favourites } else { HomeTab::Folders };
    }
    let ids = std::mem::take(&mut state.ids);
    let mut page = Page { tokens: tokens.clone(), asked: Vec::new(), ids: Vec::new(), state: &mut state, focus };
    let files = list_ui::files(app, &page);
    if !app.modal_open() {
        page.keys(ui, &ids, &files);
    }

    let room = ui.available_rect_before_wrap();
    ui.painter().rect_filled(room, CornerRadius::ZERO, color(tokens.color.surface.panel));
    let rail = Rect::from_min_max(room.min, pos2(room.left() + RAIL_WIDE, room.bottom()));
    page.rail(app, ui, rail);
    let pad = tokens.space.pad.regular;
    let rest = Rect::from_min_max(pos2(rail.right(), room.top()), room.max);
    let outer = (rest.width() - 2.0 * pad).clamp(0.0, CONTENT_WIDE);
    let left = rest.left() + (rest.width() - outer) / 2.0;
    // The room at the end is the scroll bar's, which lies over what is under it.
    let wide = (outer - SCROLL_BAR).max(0.0);
    // Only with a document to go back to.
    let high = if app.views.is_empty() { 0.0 } else { FOOT_HIGH };
    let foot = Rect::from_min_max(pos2(left, rest.bottom() - high), pos2(left + wide, rest.bottom()));
    let body = Rect::from_min_max(pos2(left, rest.top()), pos2(left + outer, foot.top()));
    ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
        ui.set_clip_rect(body.expand2(vec2(pad, 0.0)).intersect(ui.clip_rect()));
        egui::ScrollArea::vertical().id_salt("home-body").auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(wide);
            ui.spacing_mut().item_spacing = vec2(tokens.space.gap.item, tokens.space.gap.item);
            ui.add_space(tokens.space.gap.section);
            Text::new("HaloPDF").role(halopdf_theme::TypeRole::Heading).show(ui);
            if page.state.place != Place::Recent {
                page.new_section(app, ui);
            }
            if page.state.place != Place::New {
                page.lists(app, ui, &files);
            }
            // A double click on the room the page leaves empty asks for a file, as Open does.
            let rest = ui.available_rect_before_wrap();
            if rest.is_positive() && ui.interact(rest, ui.scope_id().with("home-room"), Sense::CLICK).double_clicked() {
                page.asked.push(Asked::OpenDialog);
            }
        });
    });
    if !app.views.is_empty() {
        ui.painter().hline(foot.x_range(), foot.top(), Stroke::new(tokens.stroke.thin, color(tokens.color.line.divider)));
        page.foot(ui, foot);
    }

    let asked = std::mem::take(&mut page.asked);
    let ids = std::mem::take(&mut page.ids);
    state.ids = ids;
    app.home = state;
    ui.advance_cursor_after_rect(room);
    if let Some(id) = held {
        ui.memory_mut(|m| m.request_focus(id));
    }
    for ask in asked {
        run(app, ui.ctx(), ask);
    }
}

fn run(app: &mut HaloPdfApp, ctx: &egui::Context, ask: Asked) {
    match ask {
        Asked::Open(path) => app.open_recent(&path),
        Asked::OpenDialog => app.open_dialog(),
        Asked::Run(card) => card.run(app, ctx),
        Asked::More(command) => new_ui::run_more(app, ctx, command),
        Asked::Command(command) => {
            app.execute(ctx, command);
        }
        Asked::Cancel => app.leave_home(),
        Asked::Remove(path) => app.remove_recent(&path),
        Asked::Favourite(path, name) => app.toggle_favourite(&path, &name),
        Asked::Reveal(path) => crate::menus::tab_context::reveal_on_jobs(app, path.into()),
        Asked::Copy(path) => ctx.copy_text(path),
        Asked::ClearRecent => app.clear_recent(ctx),
        Asked::PinFolder => app.pin_folder_dialog(),
        Asked::Unpin(folder) => app.unpin_folder(&folder),
        Asked::Fold(folder) => app.pinned.toggle_collapsed(&folder),
        Asked::Expand(folder) => app.pinned.toggle_expanded(&folder),
        Asked::SelectTool(id) => app.select_tool(ctx, id),
        Asked::UnpinTool(id) => app.unpin_tool(id),
    }
}

impl Page<'_> {
    /// Notes the widget `id` as the page's own, and lets Tab reach it.
    fn stop(&mut self, ui: &Ui, id: Id) {
        self.ids.push(id);
        // The page is also drawn to be measured, where nothing takes the keyboard.
        if ui.is_enabled() && !ui.is_sizing_pass() {
            focus::host_stop(ui.ctx(), id);
        }
    }

    /// The keys that act on the page as a whole: typing narrows the lists, Escape clears that, the arrows move the
    /// selection through the files and Enter opens it. They are left alone while the keyboard is elsewhere (a menu, a
    /// panel's field), which `ids`, the page's widgets of the last pass, tell.
    fn keys(&mut self, ui: &mut Ui, ids: &[Id], files: &[list_ui::Row]) {
        let focused = ui.memory(|m| m.focused());
        // The filter's focus is on its text part, which counts as the field.
        let filtering = self.state.filter_field.is_some_and(|id| focus::is_focused(ui.ctx(), id));
        if focused.is_some_and(|id| !filtering && !ids.contains(&id)) || egui::Popup::is_any_open(ui.ctx()) {
            return;
        }
        let on_card = focused.is_some_and(|id| NewCard::ALL.iter().any(|card| card.id() == id));
        let row_focused = focused.and_then(|id| files.iter().find(|row| list_ui::row_id(&row.path) == id));
        let in_list = focused.is_none() || filtering || row_focused.is_some();

        // Typing starts the filter: what was typed goes into the field, which takes the keyboard for what follows.
        if !filtering && !ui.input(|i| i.modifiers.command) {
            let typed = ui.input_mut(|i| {
                let mut typed = String::new();
                i.events.retain(|event| match event {
                    egui::Event::Text(text) if !text.trim().is_empty() => {
                        typed.push_str(text);
                        false
                    }
                    _ => true,
                });
                typed
            });
            if !typed.is_empty() {
                if self.state.place == Place::New {
                    self.state.place = Place::Home;
                }
                self.state.filter.push_str(&typed);
                self.state.focus_filter = true;
            }
        }
        if !self.state.filter.is_empty() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.state.filter.clear();
        }

        if in_list {
            let down = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown));
            let up = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp));
            if (down || up) && !files.is_empty() {
                let at = match &self.state.selected {
                    Some(Pick::File(path)) => files.iter().position(|row| row.path == *path),
                    _ => None,
                };
                let next = match at {
                    Some(at) if down => (at + 1).min(files.len() - 1),
                    Some(at) => at.saturating_sub(1),
                    None => 0,
                };
                self.state.selected = files.get(next).map(|row| Pick::File(row.path.clone()));
                // While typing, the keyboard stays in the field.
                self.focus = !filtering;
            }
            let listed = |path: &str| files.iter().any(|row| row.path == path);
            if (!filtering || !files.is_empty()) && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
                match &self.state.selected {
                    _ if row_focused.is_some() => self.asked.extend(row_focused.map(|row| Asked::Open(row.path.clone()))),
                    Some(Pick::File(path)) if listed(path) => self.asked.push(Asked::Open(path.clone())),
                    Some(Pick::New(card)) => self.asked.push(Asked::Run(*card)),
                    // Enter right after typing opens the first file found.
                    _ if filtering => self.asked.extend(files.first().map(|row| Asked::Open(row.path.clone()))),
                    _ => {}
                }
            }
        }
        if let Some(row) = row_focused
            && row.recent
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete) || i.consume_key(Modifiers::NONE, Key::Backspace))
        {
            self.asked.push(Asked::Remove(row.path.clone()));
        }
        // Along the thumbnails, of which Tab reaches one.
        if let Some(at) = NewCard::ALL.iter().position(|card| Some(card.id()) == focused) {
            let step = |forward| ui.input_mut(|i| i.consume_key(Modifiers::NONE, if forward { Key::ArrowRight } else { Key::ArrowLeft }));
            let next = if step(true) {
                at + 1
            } else if step(false) {
                at.saturating_sub(1)
            } else {
                at
            };
            if let Some(card) = NewCard::ALL.get(next).filter(|_| next != at) {
                self.state.selected = Some(Pick::New(*card));
                // At once: the one that still has the keyboard would take the selection back.
                ui.memory_mut(|m| m.request_focus(card.id()));
            }
        }
        // Enter on More opens its menu, as a press does.
        if let Some(card) = NewCard::ALL.iter().find(|card| on_card && **card != NewCard::More && Some(card.id()) == focused)
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter))
        {
            self.asked.push(Asked::Run(*card));
        }
    }

    /// The icons at the start: Home, New, Recent and Open above, Preferences and Shortcuts below.
    fn rail(&mut self, app: &HaloPdfApp, ui: &mut Ui, rail: Rect) {
        let c = &self.tokens.color;
        ui.painter().rect_filled(rail, CornerRadius::ZERO, color(c.surface.background));
        let top = |at: usize| {
            Rect::from_min_size(pos2(rail.left() + 4.0, rail.top() + 8.0 + at as f32 * (RAIL_ITEM + 4.0)), vec2(rail.width() - 8.0, RAIL_ITEM))
        };
        let place = self.state.place;
        if self.rail_item(ui, top(0), "home", tl!("Home"), "fluent-home-24", place == Place::Home) {
            self.state.place = Place::Home;
            self.state.filter.clear();
        }
        if self.rail_item(ui, top(1), "new", tl!("New"), "fluent-document-add-24", place == Place::New) {
            self.state.place = Place::New;
            let card = match self.state.selected {
                Some(Pick::New(card)) => card,
                _ => NewCard::Blank,
            };
            self.state.selected = Some(Pick::New(card));
            self.state.focus_selected = true;
        }
        let mut at = 2;
        if app.recent_limit > 0 {
            if self.rail_item(ui, top(at), "recent", tl!("Recent"), "fluent-clock-24", place == Place::Recent) {
                self.state.place = Place::Recent;
                self.state.tab = HomeTab::Recent;
                self.state.filter.clear();
                if !matches!(self.state.selected, Some(Pick::File(_))) {
                    self.state.selected = app.recent.first().map(|file| Pick::File(file.path.clone()));
                }
                self.state.focus_selected = true;
            }
            at += 1;
        }
        if self.rail_item(ui, top(at), "open", tl!("Open"), "fluent-folder-open-24", false) {
            self.asked.push(Asked::OpenDialog);
        }
        let below = |from_end: usize| {
            let bottom = rail.bottom() - 8.0 - from_end as f32 * (RAIL_ITEM + 4.0);
            Rect::from_min_max(pos2(rail.left() + 4.0, bottom - RAIL_ITEM), pos2(rail.right() - 4.0, bottom))
        };
        if self.rail_item(ui, below(1), "preferences", tl!("Preferences"), "fluent-settings-24", false) {
            self.asked.push(Asked::Command("app.preferences"));
        }
        if self.rail_item(ui, below(0), "shortcuts", tl!("Shortcuts"), "fluent-keyboard-24", false) {
            self.asked.push(Asked::Command("help.shortcuts"));
        }
    }

    fn rail_item(&mut self, ui: &mut Ui, rect: Rect, salt: &str, label: &'static str, name: &'static str, selected: bool) -> bool {
        let id = Id::unique(("home-rail", salt));
        self.stop(ui, id);
        let response = ui.interact(rect, id, Sense::click());
        // The places of the page are links; Open asks for a file, as a button that says it asks.
        let (role, said) = if salt == "open" { (egui::Role::Button, tl!("Open…")) } else { (egui::Role::Link, label) };
        response.widget_info(|| WidgetInfo::labeled(role, true, said));
        say_selected(ui, id, selected);
        let c = &self.tokens.color;
        let corners = radius(self.tokens.shape.radius.surface);
        if selected {
            ui.painter().rect_filled(rect, corners, color(c.state.pressed));
        } else if response.hovered() {
            ui.painter().rect_filled(rect, corners, color(c.state.hover));
        }
        focus_ring(ui, &response, rect, corners, &self.tokens);
        let picture = Rect::from_center_size(pos2(rect.center().x, rect.top() + 20.0), vec2(24.0, 24.0));
        icon(ui, name, picture, selected.then(|| color(c.accent.solid)));
        let size = self.tokens.typography.caption.size;
        let ink = color(if selected { c.text.normal } else { c.text.muted });
        let galley = ui.fonts_mut(|fonts| fonts.layout_no_wrap(label.to_owned(), font(size), ink));
        let wide = galley.size().x.min(rect.width());
        ui.painter().galley(pos2(rect.center().x - wide / 2.0, rect.top() + 36.0), galley, ink);
        response.clicked()
    }

    /// Cancel, back to the file that was in front.
    fn foot(&mut self, ui: &mut Ui, foot: Rect) {
        let builder = UiBuilder::new().max_rect(foot).layout(egui::Layout::right_to_left(egui::Align::Center));
        ui.scope_builder(builder, |ui| {
            if Button::new(tl!("Cancel").to_owned()).id_salt("home-cancel").show(ui).clicked() {
                self.asked.push(Asked::Cancel);
            }
        });
    }

    /// The tabs of the lists with what goes with each, then the list itself.
    fn lists(&mut self, app: &mut HaloPdfApp, ui: &mut Ui, files: &[list_ui::Row]) {
        ui.add_space(self.tokens.space.gap.item);
        let height = self.tokens.size.control.md + 6.0;
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let mut x = row.left();
        let tabs = [(HomeTab::Recent, tl!("Recent")), (HomeTab::Favourites, tl!("Favourites")), (HomeTab::Folders, tl!("Folders"))];
        for (tab, label) in tabs {
            if tab == HomeTab::Recent && app.recent_limit == 0 {
                continue;
            }
            x += self.tab(ui, pos2(x, row.top()), height, tab, label) + self.tokens.space.gap.section;
        }
        ui.painter().hline(row.x_range(), row.bottom(), Stroke::new(self.tokens.stroke.thin, color(self.tokens.color.line.divider)));

        let filter_wide = 200.0_f32.min(row.width() / 3.0);
        let at = Rect::from_min_size(pos2(row.right() - filter_wide, row.top()), vec2(filter_wide, self.tokens.size.control.md));
        let field = TextField::search(tl!("Filter files").to_owned(), halopdf_ui::contract::Bind::bound(&mut self.state.filter))
            .placeholder(tl!("Type to filter"))
            .show_at(ui, at);
        let id = field.response.id;
        self.state.filter_field = Some(id);
        if std::mem::take(&mut self.state.focus_filter) {
            focus::request(ui.ctx(), FocusTarget::Id(id));
        }
        let action = match self.state.tab {
            HomeTab::Recent if app.recent.iter().any(|file| !file.favorite) => Some((tl!("Clear recent files"), Asked::ClearRecent)),
            HomeTab::Folders => Some((tl!("Pin Folder…"), Asked::PinFolder)),
            _ => None,
        };
        if let Some((label, ask)) = action {
            let room = Rect::from_min_max(pos2(x, row.top()), pos2(at.left() - self.tokens.space.gap.item, row.top() + self.tokens.size.control.md));
            let builder = UiBuilder::new().max_rect(room).layout(egui::Layout::right_to_left(egui::Align::Center));
            ui.scope_builder(builder, |ui| {
                if Button::new(label.to_owned()).id_salt("home-list-action").show(ui).clicked() {
                    self.asked.push(ask);
                }
            });
        }
        match self.state.tab {
            HomeTab::Folders => self.folders(app, ui, files),
            _ => self.file_list(app, ui, files),
        }
    }

    fn tab(&mut self, ui: &mut Ui, at: egui::Pos2, height: f32, tab: HomeTab, label: &'static str) -> f32 {
        let selected = self.state.tab == tab;
        let c = self.tokens.color;
        let ink = color(if selected { c.text.normal } else { c.text.muted });
        let size = self.tokens.typography.title.size;
        let galley = ui.fonts_mut(|fonts| fonts.layout_no_wrap(label.to_owned(), font(size), ink));
        let rect = Rect::from_min_size(at, vec2(galley.size().x + 4.0, height));
        let id = Id::unique(("home-tab", tab as u8));
        self.stop(ui, id);
        let response = ui.interact(rect, id, Sense::click());
        response.widget_info(|| WidgetInfo::labeled(egui::Role::Tab, true, label));
        say_selected(ui, id, selected);
        ui.painter().galley(pos2(rect.left() + 2.0, rect.center().y - galley.size().y / 2.0), galley, ink);
        if selected {
            let under = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 2.0), rect.max);
            ui.painter().rect_filled(under, CornerRadius::same(1), color(c.accent.solid));
        }
        focus_ring(ui, &response, rect, radius(self.tokens.shape.radius.control), &self.tokens);
        if response.clicked() && !selected {
            self.state.tab = tab;
        }
        rect.width()
    }
}

impl HaloPdfApp {
    /// Back from Home to the tab that was in front.
    pub(crate) fn leave_home(&mut self) {
        let back = self.home.back.and_then(|key| self.tab_with_key(key));
        self.active = back.or_else(|| self.views.len().checked_sub(1));
    }

    /// Notes the tab that shows, which Home's Cancel goes back to, and forgets what was typed on Home.
    pub(crate) fn left_home(&mut self, index: usize) {
        self.home.place = Place::Home;
        self.home.back = self.views.get(index).map(|view| view.view_key());
        self.home.filter.clear();
        self.home.selected = None;
    }

    /// Takes the file at `path` off the recent files.
    pub(crate) fn remove_recent(&mut self, path: &str) {
        self.recent.retain(|file| file.path != path);
        if self.home.selected == Some(Pick::File(path.to_owned())) {
            self.home.selected = None;
        }
    }

    /// Marks the file at `path` as a favourite, or takes the mark off. A file that isn't listed yet (one in a pinned
    /// folder) is listed for it, and leaves again with the mark.
    pub(crate) fn toggle_favourite(&mut self, path: &str, name: &str) {
        if let Some(at) = self.recent.iter().position(|file| file.path == path) {
            if let Some(file) = self.recent.get_mut(at) {
                file.favorite = !file.favorite;
                if !file.favorite && recent::never_opened(file) {
                    self.recent.remove(at);
                }
            }
            recent::trim(&mut self.recent, self.recent_limit);
        } else {
            self.recent.push(RecentFile { name: name.to_owned(), path: path.to_owned(), favorite: true, ..RecentFile::default() });
        }
    }

    /// Clear Recent Files: takes every file but the favourites off the list, and offers to undo that.
    pub(crate) fn clear_recent(&mut self, ctx: &egui::Context) {
        if !self.recent.iter().any(|file| !file.favorite) {
            self.notify_tr("No recent files");
            return;
        }
        let before = self.recent.clone();
        self.recent.retain(|file| file.favorite);
        self.home.selected = None;
        let notice = halopdf_ui::notices::PostedNotice::new(tl!("Recent files cleared").to_owned()).action(tl!("Undo").to_owned());
        self.post_home_notice(ctx, &notice, NoticeAction::UndoClear(before));
    }

    /// A recent file that was asked for isn't there: says so and offers to take it off the list.
    pub(crate) fn notify_missing_recent(&mut self, ctx: &egui::Context, name: &str, path: String) {
        let message = crate::i18n::fmt(tl!("{name} may have been moved or deleted."), &[("name", name)]);
        let notice = halopdf_ui::notices::PostedNotice::new(tl!("Can't find this file").to_owned())
            .message(message)
            .action(tl!("Remove from list").to_owned())
            .sticky();
        self.post_home_notice(ctx, &notice, NoticeAction::Remove(path));
    }

    fn post_home_notice(&mut self, ctx: &egui::Context, notice: &halopdf_ui::notices::PostedNotice, action: NoticeAction) {
        if let Some(id) = self.notices.post(ctx, notice, &[]) {
            self.home.notices.push((id, action));
        }
    }

    /// A notice ended; `pressed` when by its button. Runs what a notice of Home's offered.
    pub(crate) fn home_notice_ended(&mut self, id: ToastId, pressed: bool) {
        let Some(at) = self.home.notices.iter().position(|(posted, _)| *posted == id) else { return };
        let (_, action) = self.home.notices.remove(at);
        if !pressed {
            return;
        }
        match action {
            NoticeAction::UndoClear(before) => recent::restore(&mut self.recent, before, self.recent_limit),
            NoticeAction::Remove(path) => self.remove_recent(&path),
            NoticeAction::Reveal(path) => crate::menus::tab_context::reveal_on_jobs(self, path),
        }
    }

    /// Says `message`, with a button that shows `file` in its folder.
    pub(crate) fn notify_with_reveal(&mut self, ctx: &egui::Context, message: String, file: std::path::PathBuf) {
        let notice = halopdf_ui::notices::PostedNotice::new(message).action(list_ui::reveal_words().to_owned());
        self.post_home_notice(ctx, &notice, NoticeAction::Reveal(file));
    }
}
