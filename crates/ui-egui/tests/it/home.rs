//! Home, the start page: what recent files remember, favourites and clearing, filtering and the keyboard, New, Cancel
//! and what a file that is gone says.

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable};
use halopdf_ui_egui::settings::import_json;
use halopdf_ui_egui::{HaloPdfApp, HomeTab, RecentFile, RecentSort};

use crate::support;

const PDF: &[u8] = include_bytes!("../data/form.pdf");

fn file(name: &str, opened: i64) -> RecentFile {
    RecentFile { name: name.into(), path: format!("/nowhere/{name}"), pages: 1, size: 100, opened: Some(opened), favorite: false }
}

fn harness(setup: impl FnOnce(&mut HaloPdfApp) + 'static) -> Harness<'static, HaloPdfApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 1100.0)).build_eframe(move |cc| {
        support::install_runtime(&cc.egui_ctx);
        let mut app = support::inline_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        setup(&mut app);
        app
    });
    h.run_steps(4);
    h
}

fn three(app: &mut HaloPdfApp) {
    app.recent = vec![file("alpha.pdf", 3000), file("beta.pdf", 2000), file("gamma.pdf", 1000)];
}

/// The file rows on screen, by name, in order.
fn rows(h: &Harness<'static, HaloPdfApp>) -> Vec<String> {
    let list = h.query_by_role_and_label(Role::ListBox, "Recent files").or_else(|| h.query_by_role_and_label(Role::ListBox, "Favourites"));
    let Some(list) = list else { return Vec::new() };
    list.query_all_by_role(Role::ListItem)
        .filter_map(|row| row.accesskit_node().label())
        .map(|l| l.split(',').next().unwrap_or_default().to_owned())
        .collect()
}

fn row<'h>(h: &'h Harness<'static, HaloPdfApp>, name: &str) -> egui_kittest::Node<'h> {
    let start = format!("{name},");
    h.get_by(move |n| n.role() == Role::ListItem && n.label().is_some_and(|s| s.starts_with(&start)))
}

fn selected(h: &Harness<'static, HaloPdfApp>, name: &str) -> bool {
    row(h, name).accesskit_node().is_selected() == Some(true)
}

fn names(app: &HaloPdfApp) -> Vec<&str> {
    app.recent.iter().map(|r| r.name.as_str()).collect()
}

/// A folder under the temp dir with `names` in it, and the recent entries for them.
fn on_disk(folder: &str, names: &[&str]) -> (std::path::PathBuf, Vec<RecentFile>) {
    let dir = std::env::temp_dir().join(format!("halopdf-home-{folder}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let files = names
        .iter()
        .enumerate()
        .map(|(at, name)| {
            let path = dir.join(name);
            std::fs::write(&path, PDF).unwrap();
            RecentFile { path: path.to_string_lossy().into_owned(), ..file(name, 100 - at as i64) }
        })
        .collect();
    (dir, files)
}

fn text(h: &mut Harness<'static, HaloPdfApp>, text: &str) {
    h.event(egui::Event::Text(text.into()));
    h.run_steps(3);
}

fn press(h: &mut Harness<'static, HaloPdfApp>, key: egui::Key) {
    h.key_press(key);
    h.run_steps(3);
}

fn double_click(h: &mut Harness<'static, HaloPdfApp>, at: egui::Pos2) {
    support::input::double_click(h, at);
}

/// Past egui's double-click time, so that the next click is a first one.
fn pause(h: &mut Harness<'static, HaloPdfApp>) {
    h.run_steps(30);
}

#[test]
fn settings_from_before_times_and_favourites_read_with_no_time() {
    let old = serde_json::json!({ "recent": [{ "name": "a.pdf", "path": "/nowhere/a.pdf", "pages": 2, "size": 5 }], "recent_view": "grid", "recent_sort": "created" });
    let mut app = support::apps::new_app();
    app.apply_settings(&import_json(&old.to_string()).0);
    assert_eq!(app.recent.len(), 1);
    assert_eq!((app.recent[0].opened, app.recent[0].favorite), (None, false));
    assert_eq!(app.home.sort, RecentSort::Opened, "sorting by creation reads as sorting by time");
    let saved = app.settings_snapshot().recent;
    assert_eq!(saved.recent_view.as_deref(), Some("list"), "a saved grid reads as the list");
    assert!(!saved.recent.unwrap().contains("opened"), "no time is made up");
}

#[test]
fn opening_records_the_time_and_keeps_the_favourite_mark() {
    let mut app = support::apps::new_app();
    app.recent = vec![RecentFile { favorite: true, opened: None, ..file("a.pdf", 0) }];
    app.open_bytes(&egui::Context::default(), "a.pdf", Some("/nowhere/a.pdf".into()), PDF.to_vec()).unwrap();
    assert!(app.recent[0].opened.is_some_and(|at| at > 1_700_000_000), "{:?}", app.recent[0]);
    assert!(app.recent[0].favorite);
}

#[test]
fn sort_and_the_folded_new_section_are_remembered() {
    let mut h = harness(three);
    h.get_by_role_and_label(Role::Button, "Collapse New").click();
    h.run_steps(2);
    assert!(h.query_by_role_and_label(Role::ListBox, "New").is_none());
    h.get_by_role_and_label(Role::Button, "Name").click();
    h.run_steps(2);
    let mut again = support::apps::new_app();
    again.apply_settings(&h.state().settings_snapshot());
    assert!(again.home.new_collapsed);
    assert_eq!(again.home.sort, RecentSort::Name);
}

#[test]
fn the_columns_sort_by_name_and_by_time() {
    let mut h = harness(|app| app.recent = vec![file("beta.pdf", 3000), file("alpha.pdf", 1000), file("gamma.pdf", 2000)]);
    assert_eq!(rows(&h), ["beta.pdf", "gamma.pdf", "alpha.pdf"]);
    h.get_by_role_and_label(Role::Button, "Name").click();
    h.run_steps(2);
    assert_eq!(rows(&h), ["alpha.pdf", "beta.pdf", "gamma.pdf"]);
}

#[test]
fn clearing_keeps_favourites_and_undo_brings_the_rest_back() {
    let mut h = harness(|app| {
        three(app);
        app.recent[1].favorite = true;
    });
    h.get_by_role_and_label(Role::Button, "Clear recent files").click();
    h.run_steps(3);
    assert_eq!(names(h.state()), ["beta.pdf"], "the favourite stays");
    assert!(h.query_by_role_and_label(Role::Button, "Clear recent files").is_none(), "nothing left to clear");
    h.get_by_role_and_label(Role::Link, "Undo").click();
    h.run_steps(3);
    assert_eq!(names(h.state()), ["alpha.pdf", "beta.pdf", "gamma.pdf"]);
    assert!(h.state().recent[1].favorite);
}

#[test]
fn the_star_marks_a_favourite_which_the_favourites_tab_lists() {
    let mut h = harness(|app| {
        three(app);
        app.recent_limit = 3;
    });
    row(&h, "gamma.pdf").hover();
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Add to Favourites").click();
    h.run_steps(2);
    assert!(h.state().recent[2].favorite);
    h.get_by_role_and_label(Role::Tab, "Favourites").click();
    h.run_steps(2);
    assert_eq!(rows(&h), ["gamma.pdf"]);
    // A favourite is kept over the limit.
    h.state_mut().set_option(&egui::Context::default(), "recent-files", "1").unwrap();
    assert_eq!(names(h.state()), ["alpha.pdf", "gamma.pdf"]);
}

#[test]
fn typing_filters_and_escape_clears() {
    let mut h = harness(three);
    text(&mut h, "g");
    text(&mut h, "am");
    assert_eq!(h.state().home.filter, "gam");
    assert_eq!(h.get_by_role_and_label(Role::TextInput, "Filter files").accesskit_node().value().as_deref(), Some("gam"));
    assert_eq!(rows(&h), ["gamma.pdf"]);
    press(&mut h, egui::Key::Escape);
    assert_eq!(h.state().home.filter, "");
    assert_eq!(rows(&h), ["alpha.pdf", "beta.pdf", "gamma.pdf"]);
    text(&mut h, "zzz");
    assert!(rows(&h).is_empty());
    h.get_by_label("No matching files");
}

#[test]
fn the_arrows_move_the_selection_and_enter_opens_it() {
    let (dir, files) = on_disk("keys", &["one.pdf", "two.pdf", "three.pdf"]);
    let mut h = harness(move |app| app.recent = files);
    press(&mut h, egui::Key::ArrowDown);
    assert!(selected(&h, "one.pdf"));
    press(&mut h, egui::Key::ArrowDown);
    assert!(selected(&h, "two.pdf") && !selected(&h, "one.pdf"));
    press(&mut h, egui::Key::ArrowDown);
    press(&mut h, egui::Key::ArrowDown);
    assert!(selected(&h, "three.pdf"), "the last row stays");
    press(&mut h, egui::Key::ArrowUp);
    assert!(row(&h, "two.pdf").accesskit_node().is_focused(), "the focus goes with the selection");
    press(&mut h, egui::Key::Enter);
    support::wait_until(&mut h, "the selected file", |app| app.views.len() == 1);
    assert_eq!(h.state().session.get(h.state().views[0].id).unwrap().name, "two.pdf");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn enter_after_typing_opens_the_first_file_found() {
    let (dir, files) = on_disk("typed", &["one.pdf", "two.pdf"]);
    let mut h = harness(move |app| app.recent = files);
    text(&mut h, "two");
    press(&mut h, egui::Key::Enter);
    support::wait_until(&mut h, "the file found", |app| app.views.len() == 1);
    assert_eq!(h.state().session.get(h.state().views[0].id).unwrap().name, "two.pdf");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn one_click_selects_two_open_and_so_does_the_button() {
    let (dir, files) = on_disk("clicks", &["one.pdf", "two.pdf"]);
    let mut h = harness(move |app| app.recent = files);
    assert!(h.get_by_role_and_label(Role::Button, "Open").accesskit_node().is_disabled(), "nothing is selected");
    assert!(h.query_by_role_and_label(Role::Button, "Cancel").is_none(), "there is no file to go back to");
    row(&h, "one.pdf").click();
    h.run_steps(3);
    assert!(selected(&h, "one.pdf") && h.state().views.is_empty());
    pause(&mut h);
    let at = row(&h, "one.pdf").rect().center();
    double_click(&mut h, at);
    support::wait_until(&mut h, "the double-clicked file", |app| app.views.len() == 1);
    h.get_by_role_and_label(Role::Button, "Home").click();
    h.run_steps(3);
    row(&h, "two.pdf").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Open").click();
    support::wait_until(&mut h, "the file the button opens", |app| app.views.len() == 2);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cancel_goes_back_to_the_file_in_front() {
    let mut h = harness(|app| {
        for name in ["first.pdf", "second.pdf"] {
            app.open_bytes(&egui::Context::default(), name, None, PDF.to_vec()).unwrap();
        }
        app.active = Some(0);
    });
    h.get_by_role_and_label(Role::Button, "Home").click();
    h.run_steps(3);
    assert_eq!(h.state().active, None);
    h.get_by_role_and_label(Role::Button, "Cancel").click();
    h.run_steps(3);
    assert_eq!(h.state().active, Some(0));
}

#[test]
fn a_recent_file_that_is_gone_says_so_and_offers_to_remove_it() {
    let mut h = harness(three);
    let at = row(&h, "beta.pdf").rect().center();
    double_click(&mut h, at);
    h.run_steps(5);
    let said = support::shown_notice(&h).unwrap_or_default();
    assert!(said.contains("Can't find this file") && said.contains("beta.pdf"), "{said}");
    assert_eq!(h.state().recent.len(), 3, "nothing leaves the list unasked");
    h.get_by_role_and_label(Role::Link, "Remove from list").click();
    h.run_steps(3);
    assert_eq!(names(h.state()), ["alpha.pdf", "gamma.pdf"]);
}

#[test]
fn a_gone_favourite_stays_listed_at_startup() {
    let entries = serde_json::json!([
        { "name": "a.pdf", "path": "/nowhere/a.pdf", "pages": 1, "size": 1, "favorite": true },
        { "name": "b.pdf", "path": "/nowhere/b.pdf", "pages": 1, "size": 1 }
    ]);
    let json = serde_json::json!({ "recent": entries }).to_string();
    let h = harness(move |app| app.apply_settings(&import_json(&json).0));
    assert_eq!(names(h.state()), ["a.pdf"]);
}

#[test]
fn a_new_card_is_selected_by_a_click_and_started_by_two_or_the_button_or_enter() {
    let mut h = harness(|_| {});
    let card = |h: &Harness<'static, HaloPdfApp>| {
        h.get_by_role_and_label(Role::ListBox, "New").get_by_role_and_label(Role::ListItem, "Blank document").rect().center()
    };
    for way in ["button", "double", "enter"] {
        let at = card(&h);
        let before = h.state().views.len();
        h.get_by_role_and_label(Role::ListBox, "New").get_by_role_and_label(Role::ListItem, "Blank document").click();
        h.run_steps(3);
        assert_eq!(h.state().views.len(), before, "one click at {at:?} only selects");
        match way {
            "button" => h.get_by_role_and_label(Role::Button, "New").click(),
            "enter" => h.key_press(egui::Key::Enter),
            _ => {
                pause(&mut h);
                double_click(&mut h, at);
            }
        }
        h.run_steps(5);
        assert_eq!(h.state().views.len(), before + 1, "{way}");
        h.get_by_role_and_label(Role::Button, "Home").click();
        h.run_steps(3);
    }
}

#[test]
fn a_pinned_tool_is_one_button_under_new() {
    let h = harness(|app| app.pinned_tools = vec!["edit".into()]);
    let pinned = h.get_by_role_and_label(Role::ListBox, "Pinned Tools");
    assert_eq!(pinned.query_all_by_role(Role::ListItem).count(), 1);
    assert!(h.query_by_role_and_label(Role::ListBox, "Recommended tools").is_none());
}

#[test]
fn the_rail_takes_the_keyboard_to_new_and_to_recent() {
    let mut h = harness(three);
    h.get_by_role_and_label(Role::Link, "New").click();
    h.run_steps(6);
    let blank = h.get_by_role_and_label(Role::ListBox, "New").get_by_role_and_label(Role::ListItem, "Blank document");
    assert!(blank.accesskit_node().is_focused());
    h.get_by_role_and_label(Role::Tab, "Folders").click();
    h.run_steps(3);
    assert_eq!(h.state().home.tab, HomeTab::Folders);
    h.get_by_role_and_label(Role::Link, "Recent").click();
    h.run_steps(6);
    assert!(row(&h, "alpha.pdf").accesskit_node().is_focused());
    // Tab goes on to the row's buttons.
    press(&mut h, egui::Key::Tab);
    let focused = h.query_all_by_role(Role::Button).find(|b| b.accesskit_node().is_focused()).and_then(|b| b.accesskit_node().label());
    assert!(focused.is_some_and(|name| name.starts_with("Show in ")), "Tab reaches the row's buttons");
}

#[test]
fn a_file_of_a_pinned_folder_can_be_a_favourite_without_joining_recent() {
    let (dir, _) = on_disk("folder-favourite", &["scan.pdf"]);
    let folder = dir.to_string_lossy().into_owned();
    let mut h = harness(move |app| {
        app.pin_folder(&folder);
    });
    h.run_steps(5);
    assert_eq!(h.state().home.tab, HomeTab::Folders, "what was pinned shows");
    let scan = h.get_by_label_contains("scan.pdf, ");
    scan.hover();
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Add to Favourites").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::Tab, "Favourites").click();
    h.run_steps(2);
    assert_eq!(rows(&h), ["scan.pdf"]);
    h.get_by_role_and_label(Role::Tab, "Recent").click();
    h.run_steps(2);
    assert!(rows(&h).is_empty(), "it was never opened");
    std::fs::remove_dir_all(dir).unwrap();
}

/// Not a check of a limit: prints what drawing Home with 200 recent files takes, for the report.
#[test]
fn home_with_two_hundred_recent_files_draws_and_reports_its_frame_time() {
    let mut h = harness(|app| {
        app.recent_limit = 200;
        app.recent = (0..200).map(|n| file(&format!("file {n}.pdf"), 1_700_000_000 - i64::from(n) * 40_000)).collect();
    });
    let mut times: Vec<std::time::Duration> = (0..60)
        .map(|_| {
            let start = std::time::Instant::now();
            h.step();
            start.elapsed()
        })
        .collect();
    times.sort();
    println!("home, 200 recent files: median {:?}, slowest {:?}", times[30], times[59]);
    assert_eq!(rows(&h).len(), 200);
}

#[test]
fn the_menu_key_opens_a_rows_menu_and_delete_takes_the_row_off() {
    let mut h = harness(three);
    press(&mut h, egui::Key::ArrowDown);
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::F10);
    h.run_steps(3);
    h.get_by_role_and_label(Role::MenuItem, "Copy path");
    press(&mut h, egui::Key::Escape);
    press(&mut h, egui::Key::Delete);
    assert_eq!(names(h.state()), ["beta.pdf", "gamma.pdf"]);
}

#[test]
fn a_double_click_on_the_pages_empty_room_asks_for_a_file() {
    let (dir, files) = on_disk("room", &["picked.pdf"]);
    let picked = craft::host::Picked::Paths(vec![std::path::PathBuf::from(&files[0].path)]);
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 1100.0)).build_eframe(move |cc| {
        support::install_runtime(&cc.egui_ctx);
        let scripted = std::sync::Arc::new(craft::host::ScriptedFiles::answering([picked]));
        let mut app = support::test_app(support::host_with(std::sync::Arc::new(craft::host::InlineJobs), scripted));
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.recent = vec![file("other.pdf", 1)];
        app
    });
    h.run_steps(4);
    double_click(&mut h, egui::pos2(700.0, 900.0));
    support::wait_until(&mut h, "the picked file", |app| app.views.len() == 1);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_folder_heading_folds_and_unpins_by_key() {
    let (dir, _) = on_disk("folder-keys", &["scan.pdf"]);
    let folder = dir.to_string_lossy().into_owned();
    let pin = folder.clone();
    let mut h = harness(move |app| {
        app.pin_folder(&pin);
    });
    h.run_steps(5);
    let name = halopdf_ui_egui::folders_ui::folder_name(&folder);
    h.get_by_role_and_label(Role::Button, &format!("Collapse {name}")).focus();
    h.run_steps(2);
    press(&mut h, egui::Key::ArrowLeft);
    assert_eq!(h.state().pinned.collapsed, std::slice::from_ref(&folder));
    press(&mut h, egui::Key::ArrowRight);
    assert!(h.state().pinned.collapsed.is_empty());
    press(&mut h, egui::Key::Delete);
    assert!(h.state().pinned.folders.is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

/// Tab goes through the whole page, stopping once at the thumbnails, along which the arrows go.
#[test]
fn tab_reaches_every_part_of_the_page() {
    let mut h = harness(three);
    let mut reached = Vec::new();
    for _ in 0..30 {
        press(&mut h, egui::Key::Tab);
        let label = h.query_all_by(|n| n.is_focused()).last().and_then(|n| n.accesskit_node().label()).expect("something has the keyboard");
        if reached.contains(&label) {
            break;
        }
        reached.push(label);
    }
    for part in ["New", "Open…", "Preferences", "Blank document", "Favourites", "Folders"] {
        assert!(reached.iter().any(|label| label == part), "{part} among {reached:?}");
    }
    assert!(reached.iter().any(|label| label.starts_with("alpha.pdf")), "the list among {reached:?}");
    assert!(!reached.iter().any(|label| label == "From images"), "one stop for the thumbnails: {reached:?}");
    while !h.query_all_by(|n| n.is_focused()).any(|n| n.accesskit_node().label().as_deref() == Some("Blank document")) {
        press(&mut h, egui::Key::Tab);
    }
    for _ in 0..3 {
        press(&mut h, egui::Key::ArrowRight);
    }
    assert_eq!(h.state().home.selected, Some(halopdf_ui_egui::Pick::New(halopdf_ui_egui::NewCard::PowerPoint)));
    press(&mut h, egui::Key::ArrowLeft);
    assert_eq!(h.state().home.selected, Some(halopdf_ui_egui::Pick::New(halopdf_ui_egui::NewCard::Word)));
}
