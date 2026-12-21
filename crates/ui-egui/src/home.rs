//! Home tab: the start screen. A navigation rail at the start; the tools as a grid of action cards that fills the
//! row; pinned folders when there are any; and the recent files.

use std::cell::RefCell;

use craft::behavior::IconId;
use craft::ui::buttons::IconButton;
use craft::ui::contract::{Gap, Props as _, Show as _, ShowContainer as _};
use craft::ui::sections::{HeaderStrength, Section};
use craft::ui::shell::{RecentFile, StartAction, StartLink, StartPlace, StartScreen};
use pdfcraft_engine::catalog::{self, ToolGroup};

use crate::cards::{ActionCard, CardEvent, EmptyState, card_grid, empty_state};
use crate::{PdfCraftApp, panels::human_size};

pub mod folders_ui;

const RECOMMENDED: [&str; 6] = ["edit", "comment", "organize", "form", "convert", "protect"];

/// What a section of the page asked for; the page runs it once the screen has been shown.
enum Asked {
    Select(&'static str),
    Unpin(&'static str),
    PinTools,
    Open,
}

/// Shows `groups` as a grid of action cards named `name`; `unpinnable` gives each card the hover action that takes it
/// off Home.
fn tool_cards(ui: &mut egui::Ui, name: &str, groups: &[&'static ToolGroup], unpinnable: bool, asked: &RefCell<Vec<Asked>>) {
    let cards: Vec<ActionCard<'_>> = groups.iter().map(|g| ActionCard { label: tl!(g.label), icon: g.icon, hue: g.hue }).collect();
    let remove = unpinnable.then(|| tl!("Unpin"));
    for event in card_grid(ui, name, &cards, remove) {
        match event {
            CardEvent::Open(at) => {
                if let Some(g) = groups.get(at) {
                    asked.borrow_mut().push(Asked::Select(g.id));
                }
            }
            CardEvent::Remove(at) => {
                if let Some(g) = groups.get(at) {
                    asked.borrow_mut().push(Asked::Unpin(g.id));
                }
            }
        }
    }
}

/// Draw the Home page using the Office-style Backstage desktop layout:
/// left rail (`New`, `Open`, navigation, `Settings` / `Shortcuts`) + airy right content canvas.
pub fn show(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    #[cfg(not(target_arch = "wasm32"))]
    app.refresh_pinned(ui.input(|i| i.time));

    let files: Vec<RecentFile> = app
        .recent
        .iter()
        .map(|r| {
            let pages = crate::i18n::trn(crate::i18n::current(), r.pages as u64, "{n} page", "{n} pages");
            RecentFile::new(r.path.as_str(), r.name.as_str()).note(format!("{pages} · {}", human_size(r.size)))
        })
        .collect();
    #[cfg(not(target_arch = "wasm32"))]
    let pinned_folders = app.pinned_folders(&craft::ui::runtime::env::Env::of(ui));

    let pinned_tools: Vec<&'static ToolGroup> = app.pinned_tools.iter().filter_map(|id| catalog::group(id)).collect();
    let recommended: Vec<&'static ToolGroup> = RECOMMENDED.iter().filter(|id| !app.is_tool_pinned(id)).filter_map(|id| catalog::group(id)).collect();
    let asked = RefCell::new(Vec::new());
    let no_recent = files.is_empty() && app.recent_limit > 0;

    let nav_links = [
        StartLink::command(tl!("Home"), Some(IconId::new("home")), "tools.all").selected(true),
        StartLink::command(tl!("Combine"), Some(IconId::new("files")), "page.combine"),
        StartLink::command(tl!("All tools"), Some(IconId::new("layout_grid")), "view.tools_pane"),
        StartLink::command(tl!("Search"), Some(IconId::new("search")), "view.palette"),
    ];
    let footer_links = [
        StartLink::command(tl!("Preferences"), Some(IconId::new("settings")), "app.preferences"),
        StartLink::command(tl!("Shortcuts"), Some(IconId::new("circle-help")), "help.shortcuts"),
    ];

    let (mut view, mut sort) = (app.recent_view, app.recent_sort);
    let mut screen = StartScreen::new(craft::ui::contract::Bind::bound(&mut view), craft::ui::contract::Bind::bound(&mut sort), &files)
        .home_layout("PdfCraft", &footer_links)
        .links(&nav_links)
        // With no recent files the Recent section gives way to the shared empty-state card below the tools.
        .max_recent(if files.is_empty() { 0 } else { app.recent_limit })
        .heading_sections()
        .offers_new(true)
        .offers_open(true)
        .pinned_title(tl!("Folders").to_string())
        .section(StartPlace::BeforeRecent, |ui, _| {
            if !recommended.is_empty() {
                let _ = Section::fixed(tl!("Tools").to_string())
                    .strength(HeaderStrength::Heading)
                    .quiet_header()
                    .header_gap(Gap::Row)
                    .controls(|ui, _| {
                        if IconButton::new(IconId::new("pin")).id_salt("pin-a-tool").label(tl!("Pin a tool…")).show(ui).clicked() {
                            asked.borrow_mut().push(Asked::PinTools);
                        }
                    })
                    .show(ui, |ui, _| {
                        tool_cards(ui, tl!("Recommended tools"), &recommended, false, &asked);
                    });
            }
            if !pinned_tools.is_empty() {
                let _ = Section::fixed(tl!("Pinned Tools").to_string()).strength(HeaderStrength::Heading).quiet_header().header_gap(Gap::Row).show(
                    ui,
                    |ui, _| {
                        tool_cards(ui, tl!("Pinned Tools"), &pinned_tools, true, &asked);
                    },
                );
            }
            if no_recent {
                let empty = EmptyState {
                    icon: "file-input",
                    title: tl!("Drop a PDF here to open it"),
                    hint: tl!("The files you open are listed here."),
                    actions: &[tl!("Browse files…")],
                };
                if empty_state(ui, "home-recent", &empty).is_some() {
                    asked.borrow_mut().push(Asked::Open);
                }
            }
        });
    // Keep the start screen serene: only display Pinned Folders when the user actually pinned one.
    #[cfg(not(target_arch = "wasm32"))]
    if !pinned_folders.is_empty() {
        screen = screen.pinned(&pinned_folders);
    }
    let actions = screen.show(ui).actions;
    app.recent_view = view;
    app.recent_sort = sort;

    for action in actions {
        match action {
            StartAction::New => {
                app.execute(ui.ctx(), "create.blank");
            }
            StartAction::Open => app.open_dialog(),
            StartAction::OpenRecent(path) | StartAction::OpenPinnedFile(path) => app.open_recent(&path.to_string_lossy()),
            StartAction::RemoveRecent(path) => {
                let path = path.to_string_lossy();
                app.recent.retain(|r| r.path != path);
            }
            StartAction::ClearRecent => {
                app.execute(ui.ctx(), "file.clear_recent");
            }
            #[cfg(not(target_arch = "wasm32"))]
            StartAction::RevealRecent(path) | StartAction::OpenPinned(path) => crate::menus::tab_context::reveal_on_jobs(app, path),
            StartAction::PinFolder => app.pin_folder_dialog(),
            StartAction::UnpinFolder(path) => app.unpin_folder(&path.to_string_lossy()),
            StartAction::FoldPinned(path) => app.pinned.toggle_collapsed(&path.to_string_lossy()),
            StartAction::ExpandPinned(path) => app.pinned.toggle_expanded(&path.to_string_lossy()),
            _ => {}
        }
    }
    for ask in asked.into_inner() {
        match ask {
            Asked::Select(id) => app.select_tool(ui.ctx(), id),
            Asked::Unpin(id) => app.unpin_tool(id),
            Asked::PinTools => app.open_pin_tools(),
            Asked::Open => app.open_dialog(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review_pinned_recommended_tools_appear_once() {
        use egui_kittest::kittest::Queryable;
        let label = catalog::group("edit").map_or("", |g| g.label);
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1500.0, 1200.0)).build_eframe(|cc| {
            crate::PdfCraftApp::install_runtime(&cc.egui_ctx);
            {
                let info = craft::host::AppInfo { id: "pdfcraft", name: "PdfCraft", version: "0" };
                let jobs = std::sync::Arc::new(craft::host::ManualJobs::new());
                let host = craft::host::Host::builder(info).jobs(jobs).build();
                let mut app = PdfCraftApp::for_unit_tests_on(std::sync::Arc::new(host));
                app.set_option(&egui::Context::default(), "language", "en").ok();
                app.pinned_tools = vec!["edit".into()];
                app
            }
        });
        h.run_steps(4);
        // The tiles of Home's two tool grids; the All tools panel beside Home lists the tool too.
        let tiles: usize = [tl!("Recommended tools"), tl!("Pinned Tools")]
            .into_iter()
            .filter_map(|grid| h.query_by_role_and_label(egui::accesskit::Role::ListBox, grid))
            .map(|grid| grid.query_all_by_role_and_label(egui::accesskit::Role::ListItem, tl!(label)).count())
            .sum();
        assert_eq!(tiles, 1, "one tile for the tool");
    }
}
