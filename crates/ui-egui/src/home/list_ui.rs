//! Home's lists: the recent files and the favourites as rows under their column heads, and the pinned folders.

use egui::{CornerRadius, Id, Rect, Sense, Stroke, Ui, WidgetInfo, pos2, vec2};
use halopdf_i18n::TimeZone;
use halopdf_ui::buttons::Button;
use halopdf_ui::contract::overlay::{Anchor, Trigger};
use halopdf_ui::contract::{Bind, Props as _, Show as _, ShowContainer as _};
use halopdf_ui::menu::{Menu, MenuItem};

use super::folders_ui::{PINNED_FILES_SHOWN, folder_name, location};
use super::recent::{RecentSort, compare, folder_shown, matches, never_opened, unix_now, user_home, when_text};
use super::{Asked, HomeTab, Page, Pick, color, focus_ring, icon, line, radius};
use crate::cards::{EmptyState, empty_state};
use crate::{HaloPdfApp, RecentFile, panels::human_size};

/// A row's height.
const ROW: f32 = 40.0;
/// The width kept for when a file was opened.
const WHEN_WIDE: f32 = 150.0;
/// The side of a row's icon.
const FILE_ICON: f32 = 24.0;
/// The side of a row's buttons.
const ACTION: f32 = 28.0;

/// A file as a row shows it.
pub(super) struct Row {
    pub(super) path: String,
    pub(super) name: String,
    /// The line under the name: the folder.
    under: String,
    /// The end of the row: when it was opened, or for a folder's file when it was changed and how large it is.
    end: String,
    tooltip: String,
    favourite: bool,
    /// On the recent list, so it can be taken off it.
    pub(super) recent: bool,
    /// The pinned folder it is listed under.
    folder: Option<String>,
}

pub(super) fn row_id(path: &str) -> Id {
    Id::unique(("home-row", path))
}

/// The files of the tab in front that the filter lets through, in the order they show.
pub(super) fn files(app: &HaloPdfApp, page: &Page<'_>) -> Vec<Row> {
    let home = user_home();
    let filter = page.state.filter.as_str();
    let listed = |path: &str| app.recent.iter().find(|file| file.path == path);
    let now = unix_now();
    if page.state.tab == HomeTab::Folders {
        let mut rows = Vec::new();
        for folder in &app.pinned.folders {
            let Some(listing) = app.pinned.listing(folder).filter(|_| !app.pinned.collapsed.contains(folder)) else { continue };
            let under = folder_shown(&format!("{folder}/x"), home.as_deref());
            // While filtering, every file found shows, not only the first few.
            let all = !filter.is_empty() || app.pinned.expanded.contains(folder);
            let found = listing.files.iter().filter(|file| matches(filter, &file.name, &under));
            for file in found.take(if all { usize::MAX } else { PINNED_FILES_SHOWN }) {
                let size = human_size(usize::try_from(file.size).unwrap_or(usize::MAX));
                let changed = file.modified.and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).and_then(|d| i64::try_from(d.as_secs()).ok());
                let end = match changed {
                    Some(at) => format!("{} · {size}", when_text(at, now, TimeZone::Local)),
                    None => size,
                };
                rows.push(Row {
                    path: file.path.clone(),
                    name: file.name.clone(),
                    under: under.clone(),
                    tooltip: file.path.clone(),
                    end,
                    favourite: listed(&file.path).is_some_and(|f| f.favorite),
                    recent: false,
                    folder: Some(folder.clone()),
                });
            }
        }
        return rows;
    }
    let collator = halopdf_i18n::Collator::new(crate::i18n::current().code());
    let favourites = page.state.tab == HomeTab::Favourites;
    let mut shown: Vec<&RecentFile> = app.recent.iter().filter(|file| if favourites { file.favorite } else { !never_opened(file) }).collect();
    shown.sort_by(|a, b| compare(a, b, page.state.sort, &collator));
    shown
        .into_iter()
        .filter_map(|file| {
            let under = folder_shown(&file.path, home.as_deref());
            if !matches(filter, &file.name, &under) {
                return None;
            }
            let mut tooltip = file.path.clone();
            if file.pages > 0 {
                let pages = crate::i18n::trn(crate::i18n::current(), file.pages as u64, "{n} page", "{n} pages");
                tooltip = format!("{tooltip}\n{pages} · {}", human_size(file.size));
            }
            Some(Row {
                path: file.path.clone(),
                name: file.name.clone(),
                under,
                end: file.opened.map(|at| when_text(at, now, TimeZone::Local)).unwrap_or_default(),
                tooltip,
                favourite: file.favorite,
                recent: true,
                folder: None,
            })
        })
        .collect()
}

impl Page<'_> {
    /// The recent files or the favourites: the column heads, then a row each.
    pub(super) fn file_list(&mut self, app: &HaloPdfApp, ui: &mut Ui, files: &[Row]) {
        let none = match self.state.tab {
            HomeTab::Favourites => !app.recent.iter().any(|file| file.favorite),
            _ => !app.recent.iter().any(|file| !never_opened(file)),
        };
        if none {
            if self.state.tab == HomeTab::Favourites {
                self.note(ui, tl!("Files you add to Favourites stay here."));
                return;
            }
            let empty = EmptyState {
                icon: "file-input",
                title: tl!("Drop a PDF here to open it"),
                hint: tl!("The files you open are listed here."),
                actions: &[tl!("Browse files…")],
            };
            if empty_state(ui, "home-recent", &empty).is_some() {
                self.asked.push(Asked::OpenDialog);
            }
            return;
        }
        self.column_heads(ui);
        if files.is_empty() {
            self.note(ui, tl!("No matching files"));
            return;
        }
        let name = if self.state.tab == HomeTab::Favourites { tl!("Favourites") } else { tl!("Recent files") };
        self.rows(ui, name, files.iter());
    }

    fn column_heads(&mut self, ui: &mut Ui) {
        let height = self.tokens.size.control.md;
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let size = self.tokens.typography.caption.size;
        let c = self.tokens.color;
        let heads = [(RecentSort::Name, tl!("Name"), row.left() + 8.0), (RecentSort::Opened, tl!("Last opened"), row.right() - WHEN_WIDE)];
        for (sort, label, x) in heads {
            let selected = self.state.sort == sort;
            let ink = color(if selected { c.text.normal } else { c.text.muted });
            let shown = if selected { format!("{label} {}", if sort == RecentSort::Name { "▲" } else { "▼" }) } else { label.to_owned() };
            let galley = ui.fonts_mut(|fonts| fonts.layout_no_wrap(shown, super::font(size), ink));
            let rect = Rect::from_min_size(pos2(x - 4.0, row.top()), vec2(galley.size().x + 8.0, height));
            let id = Id::unique(("home-head", label));
            self.stop(ui, id);
            let response = ui.interact(rect, id, Sense::click());
            response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, label));
            super::say_selected(ui, id, selected);
            ui.painter().galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, ink);
            focus_ring(ui, &response, rect, radius(self.tokens.shape.radius.control), &self.tokens);
            if response.clicked() {
                self.state.sort = sort;
            }
        }
        ui.painter().hline(row.x_range(), row.bottom(), Stroke::new(self.tokens.stroke.thin, color(c.line.divider)));
    }

    /// A muted line where a list has nothing to show.
    fn note(&mut self, ui: &mut Ui, text: &str) {
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
        let ink = color(self.tokens.color.text.muted);
        let size = self.tokens.typography.body.size;
        line(ui, pos2(row.left() + 8.0, row.center().y - size * 0.7), row.width() - 16.0, text, size, ink);
        ui.ctx().accesskit_node_builder(ui.unique_id().with(("home-note", text)), |node| {
            node.set_role(egui::accesskit::Role::Label);
            node.set_value(text);
        });
    }

    /// `files` as a list box named `name`. Only the selected row, or else the first, is a Tab stop; the arrows move.
    fn rows<'r>(&mut self, ui: &mut Ui, name: &str, files: impl Iterator<Item = &'r Row>) {
        let files: Vec<&Row> = files.collect();
        let selected = match &self.state.selected {
            Some(Pick::File(path)) => files.iter().position(|row| row.path == *path),
            _ => None,
        };
        let builder = egui::UiBuilder::new().accessibility_label(name.to_owned());
        ui.scope_builder(builder, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let list = ui.unique_id();
            ui.ctx().accesskit_node_builder(list, |node| node.set_role(egui::accesskit::Role::ListBox));
            for (at, file) in files.iter().enumerate() {
                self.row(ui, at, file, selected == Some(at), selected.unwrap_or(0) == at);
            }
        });
    }

    fn row(&mut self, ui: &mut Ui, at: usize, file: &Row, selected: bool, stop: bool) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
        let id = row_id(&file.path);
        if stop {
            self.stop(ui, id);
        } else {
            self.ids.push(id);
        }
        let response = ui.interact(rect, id, if stop { Sense::click() } else { Sense::CLICK });
        let said = [file.name.as_str(), file.under.as_str(), file.end.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
        response.widget_info(|| WidgetInfo::labeled(egui::Role::ListItem, true, said.clone()));
        super::say_selected(ui, id, selected);
        if selected && self.focus {
            response.request_focus();
            response.scroll_to_me(None);
        }
        if response.has_focus() {
            // The arrows move the selection, not egui's focus.
            let filtering = !self.state.filter.is_empty();
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(id, egui::EventFilter { vertical_arrows: true, escape: filtering, ..Default::default() });
            });
        }
        // The menu key's chord opens the focused row's menu, as a right click does.
        if response.has_focus() && ui.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::F10)) {
            self.state.menu_for = Some(file.path.clone());
            self.state.selected = Some(Pick::File(file.path.clone()));
        }
        if response.clicked() || response.secondary_clicked() {
            self.state.selected = Some(Pick::File(file.path.clone()));
            response.request_focus();
        }
        if response.double_clicked() {
            self.asked.push(Asked::Open(file.path.clone()));
        }
        let actions = selected || ui.rect_contains_pointer(rect);
        if ui.is_rect_visible(rect) {
            self.paint_row(ui, rect, at, file, selected);
            focus_ring(ui, &response, rect, radius(self.tokens.shape.radius.control), &self.tokens);
        }

        let mut more = None;
        if actions {
            let side = |from_end: f32| {
                Rect::from_center_size(
                    pos2(rect.right() - WHEN_WIDE - 8.0 - from_end * (ACTION + 4.0) - ACTION / 2.0, rect.center().y),
                    vec2(ACTION, ACTION),
                )
            };
            // A folder's file says more at its end, so its buttons stand further in.
            let shift = if file.folder.is_some() { vec2(-60.0, 0.0) } else { vec2(0.0, 0.0) };
            let reveal = reveal_words();
            if halopdf_desktop::open::CAN_REVEAL && self.action(ui, side(2.0).translate(shift), &file.path, "fluent-folder-open", reveal) {
                self.asked.push(Asked::Reveal(file.path.clone()));
            }
            let (star, words) =
                if file.favourite { ("fluent-star-filled", tl!("Remove from Favourites")) } else { ("fluent-star", tl!("Add to Favourites")) };
            if self.action(ui, side(1.0).translate(shift), &file.path, star, words) {
                self.asked.push(Asked::Favourite(file.path.clone(), file.name.clone()));
            }
            let clicked = self.action(ui, side(0.0).translate(shift), &file.path, "fluent-more", tl!("More"));
            if clicked {
                self.state.selected = Some(Pick::File(file.path.clone()));
            }
            more = ui.ctx().read_response(id_of_action(&file.path, "fluent-more"));
        }
        let response = response.on_hover_text(&file.tooltip);
        self.row_menu(ui, file, &response, more.as_ref());
    }

    fn paint_row(&self, ui: &mut Ui, rect: Rect, at: usize, file: &Row, selected: bool) {
        let hovered = ui.rect_contains_pointer(rect);
        let actions = selected || hovered;
        let c = &self.tokens.color;
        let corners = radius(self.tokens.shape.radius.control);
        let fill = if selected {
            Some(c.accent.soft)
        } else if hovered {
            Some(c.state.hover)
        } else if at % 2 == 1 {
            Some(c.surface.background)
        } else {
            None
        };
        if let Some(fill) = fill {
            ui.painter().rect_filled(rect, corners, color(fill));
        }
        let picture = Rect::from_center_size(pos2(rect.left() + 8.0 + FILE_ICON / 2.0, rect.center().y), vec2(FILE_ICON, FILE_ICON));
        icon(ui, "halopdf-document", picture, None);
        let body = self.tokens.typography.body.size;
        let caption = self.tokens.typography.caption.size;
        let left = picture.right() + 10.0;
        let buttons = if actions { 3.0 * (ACTION + 4.0) + 8.0 } else { 0.0 };
        let end = if file.folder.is_some() { WHEN_WIDE + 60.0 } else { WHEN_WIDE };
        let wide = rect.right() - end - buttons - left - 8.0;
        line(ui, pos2(left, rect.top() + 4.0), wide, &file.name, body, color(c.text.normal));
        line(ui, pos2(left, rect.top() + 23.0), wide, &file.under, caption, color(c.text.muted));
        line(ui, pos2(rect.right() - end, rect.center().y - caption * 0.7), end - 8.0, &file.end, caption, color(c.text.muted));
    }

    /// One of a row's buttons; true when pressed.
    fn action(&mut self, ui: &mut Ui, rect: Rect, path: &str, name: &'static str, words: &'static str) -> bool {
        let id = id_of_action(path, name);
        self.stop(ui, id);
        let response = ui.interact(rect, id, Sense::click());
        response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, words));
        let corners = radius(self.tokens.shape.radius.control);
        if response.hovered() {
            ui.painter().rect_filled(rect, corners, color(self.tokens.color.state.pressed));
        }
        focus_ring(ui, &response, rect, corners, &self.tokens);
        icon(ui, name, Rect::from_center_size(rect.center(), vec2(16.0, 16.0)), None);
        response.on_hover_text(words).clicked()
    }

    /// The menu of a row, by its More button or a right click on the row.
    fn row_menu(&mut self, ui: &mut Ui, file: &Row, row: &egui::Response, more: Option<&egui::Response>) {
        let mut menu = Menu::context(tl!("Recent file").to_owned(), row);
        if let Some(more) = more {
            menu = menu.opened_by(more, Trigger::Click);
        }
        let by_key = self.state.menu_for.as_deref() == Some(file.path.as_str());
        let mut open = true;
        if by_key {
            menu = menu.anchor(Anchor::Rect(row.rect)).open(Bind::bound(&mut open));
        }
        let recent_tab = self.state.tab == HomeTab::Recent;
        let asked = &mut self.asked;
        let shown = ui.push_id(("home-menu", &file.path), |ui| {
            menu.show(ui, |ui, _| {
                let mut item = |ui: &mut Ui, label: &'static str, ask: Asked| {
                    if MenuItem::new(label.to_owned()).show(ui).ran {
                        asked.push(ask);
                    }
                };
                item(ui, tl!("Open"), Asked::Open(file.path.clone()));
                if halopdf_desktop::open::CAN_REVEAL {
                    item(ui, reveal_words(), Asked::Reveal(file.path.clone()));
                }
                item(ui, tl!("Copy path"), Asked::Copy(file.path.clone()));
                let favourite = if file.favourite { tl!("Remove from Favourites") } else { tl!("Add to Favourites") };
                item(ui, favourite, Asked::Favourite(file.path.clone(), file.name.clone()));
                if file.recent {
                    item(ui, tl!("Remove from list"), Asked::Remove(file.path.clone()));
                }
                if recent_tab {
                    item(ui, tl!("Clear recent files"), Asked::ClearRecent);
                }
            })
        });
        let closed = shown.inner.output.closed.is_some();
        if by_key && (!open || closed) {
            self.state.menu_for = None;
            // Back to the row it was opened from.
            self.state.focus_selected = true;
        }
    }

    /// The pinned folders: each a heading that folds, then its newest PDFs.
    pub(super) fn folders(&mut self, app: &HaloPdfApp, ui: &mut Ui, files: &[Row]) {
        if app.pinned.folders.is_empty() {
            self.note(ui, tl!("Pin the folders you open often."));
            return;
        }
        for folder in &app.pinned.folders {
            let base = folder_name(folder);
            let shared = app.pinned.folders.iter().any(|f| f != folder && folder_name(f) == base);
            let name = if shared { format!("{base} ({})", location(folder)) } else { base };
            self.folder_head(app, ui, folder, &name);
            if app.pinned.collapsed.contains(folder) {
                continue;
            }
            let Some(listing) = app.pinned.listing(folder) else {
                self.note(ui, tl!("Listing…"));
                continue;
            };
            if listing.unavailable {
                self.note(ui, tl!("Folder unavailable"));
                continue;
            }
            if listing.total == 0 {
                self.note(ui, tl!("No PDF files"));
                continue;
            }
            self.rows(ui, &name, files.iter().filter(|row| row.folder.as_ref() == Some(folder)));
            if self.state.filter.is_empty() && listing.files.len() > PINNED_FILES_SHOWN {
                let expanded = app.pinned.expanded.contains(folder);
                let label = if expanded { tl!("Show less") } else { tl!("Show more") };
                if Button::new(label.to_owned()).id_salt(("home-folder-more", folder)).show(ui).clicked() {
                    self.asked.push(Asked::Expand(folder.clone()));
                }
                if expanded && listing.total > listing.files.len() {
                    let (shown, total) = (listing.files.len().to_string(), listing.total.to_string());
                    let newest = crate::i18n::fmt(tl!("The newest {shown} of {total}"), &[("shown", &shown), ("total", &total)]);
                    self.note(ui, &newest);
                }
            }
        }
    }

    fn folder_head(&mut self, app: &HaloPdfApp, ui: &mut Ui, folder: &str, name: &str) {
        let height = self.tokens.size.control.md + 8.0;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let c = self.tokens.color;
        let collapsed = app.pinned.collapsed.iter().any(|f| f == folder);
        let id = Id::unique(("home-folder", folder));
        self.stop(ui, id);
        let head = Rect::from_min_max(rect.min, pos2(rect.right() - ACTION - 8.0, rect.bottom()));
        let response = ui.interact(head, id, Sense::click());
        let said = crate::i18n::fmt(if collapsed { tl!("Expand {name}") } else { tl!("Collapse {name}") }, &[("name", name)]);
        response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, said.clone()));
        if response.hovered() {
            ui.painter().rect_filled(head, radius(self.tokens.shape.radius.control), color(c.state.hover));
        }
        focus_ring(ui, &response, head, radius(self.tokens.shape.radius.control), &self.tokens);
        let chevron = if collapsed { "fluent-chevron-right" } else { "fluent-chevron-down" };
        icon(ui, chevron, Rect::from_center_size(pos2(rect.left() + 14.0, rect.center().y), vec2(16.0, 16.0)), None);
        let title = self.tokens.typography.title.size;
        let caption = self.tokens.typography.caption.size;
        let left = rect.left() + 30.0;
        let taken = line(ui, pos2(left, rect.center().y - title * 0.65), head.width() * 0.6, name, title, color(c.text.normal));
        let place = location(folder);
        line(
            ui,
            pos2(left + taken + 10.0, rect.center().y - caption * 0.6),
            head.right() - left - taken - 18.0,
            &place,
            caption,
            color(c.text.muted),
        );
        ui.painter().hline(rect.x_range(), rect.bottom(), Stroke::new(self.tokens.stroke.thin, color(c.line.divider)));
        if response.clicked() {
            self.asked.push(Asked::Fold(folder.to_owned()));
        }
        // Delete unpins; Left folds the folder and Right opens it, as in any list of folding headings.
        if response.has_focus() {
            ui.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
            let pressed = |key| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
            if pressed(egui::Key::Delete) {
                self.asked.push(Asked::Unpin(folder.to_owned()));
            } else if (!collapsed && pressed(egui::Key::ArrowLeft)) || (collapsed && pressed(egui::Key::ArrowRight)) {
                self.asked.push(Asked::Fold(folder.to_owned()));
            }
        }
        let response = response.on_hover_text(folder);
        let asked = &mut self.asked;
        ui.push_id(("home-folder-menu", folder), |ui| {
            Menu::context(tl!("Pinned folder").to_owned(), &response).show(ui, |ui, _| {
                if halopdf_desktop::open::CAN_REVEAL && MenuItem::new(reveal_words().to_owned()).show(ui).ran {
                    asked.push(Asked::Reveal(folder.to_owned()));
                }
                if MenuItem::new(tl!("Unpin").to_owned()).show(ui).ran {
                    asked.push(Asked::Unpin(folder.to_owned()));
                }
            });
        });
        let close = Rect::from_center_size(pos2(rect.right() - ACTION / 2.0, rect.center().y), vec2(ACTION, ACTION));
        let unpin = crate::i18n::fmt(tl!("Unpin {name}"), &[("name", name)]);
        let id = Id::unique(("home-unpin", folder));
        self.stop(ui, id);
        let button = ui.interact(close, id, Sense::click());
        button.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, unpin.clone()));
        let corners = CornerRadius::same(4);
        if button.hovered() {
            ui.painter().rect_filled(close, corners, color(c.state.pressed));
        }
        focus_ring(ui, &button, close, corners, &self.tokens);
        icon(ui, "fluent-dismiss", Rect::from_center_size(close.center(), vec2(14.0, 14.0)), None);
        if button.on_hover_text(tl!("Unpin")).clicked() {
            self.asked.push(Asked::Unpin(folder.to_owned()));
        }
    }
}

fn id_of_action(path: &str, name: &str) -> Id {
    Id::unique(("home-action", path, name))
}

/// What showing a file in its folder is called here.
pub(super) fn reveal_words() -> &'static str {
    if cfg!(target_os = "macos") { tl!("Show in Finder") } else { tl!("Show in Folder") }
}
