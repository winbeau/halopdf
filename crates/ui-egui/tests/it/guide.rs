//! Help ▸ User guide: the guide that the program has in it, opened, searched and read without the pointer.

use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use halopdf_ui_egui::HaloPdfApp;

use crate::support::AppHarness as _;

type App = Harness<'static, HaloPdfApp>;

fn harness() -> App {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::support::apps::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app
    });
    h.run_steps(4);
    assert!(h.execute("help.guide"));
    h.run_steps(4);
    h
}

/// The names of the pages listed, and the page in front.
fn listed(h: &App) -> (Vec<String>, Option<String>) {
    let contents = h.get_by_label("Contents");
    let rows: Vec<String> =
        contents.children_recursive().filter(|n| n.accesskit_node().is_selected().is_some()).filter_map(|n| n.accesskit_node().label()).collect();
    let shown = contents.children_recursive().find(|n| n.accesskit_node().is_selected() == Some(true)).and_then(|n| n.accesskit_node().label());
    (rows, shown)
}

fn says(h: &App, text: &str) -> bool {
    h.query_all_by_label_contains(text).next().is_some()
}

#[test]
fn the_guide_is_opened_searched_and_read_by_keyboard() {
    let mut h = harness();
    let (rows, shown) = listed(&h);
    assert_eq!((rows.len(), rows[0].as_str(), shown.as_deref()), (11, "使用说明", Some("使用说明")));
    assert!(says(&h, "界面语言、主题、单位"), "the page in front is there");
    // The search has the keyboard: typing leaves the pages that have what is typed, and shows the first of them.
    h.event(Event::Text("骑马钉".into()));
    h.run_steps(4);
    assert_eq!(listed(&h), (vec!["打印".to_owned()], Some("打印".to_owned())));
    assert!(says(&h, "小册子") && !says(&h, "界面语言、主题、单位"));
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.key_press(Key::Backspace);
    h.run_steps(4);
    assert_eq!(listed(&h).0.len(), 11);
    // Tab goes to the names, whose arrows turn the pages.
    h.key_press(Key::Tab);
    h.run_steps(2);
    h.key_press(Key::ArrowDown);
    h.run_steps(4);
    assert_eq!(listed(&h).1.as_deref(), Some("保存、撤销、恢复"));
    h.key_press(Key::Home);
    h.run_steps(4);
    assert_eq!(listed(&h).1.as_deref(), Some("使用说明"));
    h.key_press(Key::Escape);
    h.run_steps(4);
    assert!(h.state().dialogs.is_empty(), "Escape closes it");
}

/// A search brings the page to the first thing found on it, however far down.
#[test]
fn a_search_brings_the_page_to_what_is_found() {
    let mut h = harness();
    h.event(Event::Text("需要权限密码".into()));
    h.run_steps(8);
    assert_eq!(listed(&h).1.as_deref(), Some("涂黑、清理、密码"));
    let window = h.get_by_role_and_label(egui::accesskit::Role::Dialog, "User guide").rect();
    let place = |text: &str| h.query_all_by_label_contains(text).map(|n| n.rect()).next().unwrap();
    let (first, found) = (place("用黑色方框盖住"), place("需要权限密码"));
    assert!(window.contains(found.center()) && !window.contains(first.center()), "{found:?} and {first:?} in {window:?}");
}

/// A link to another page of the guide goes there, also from a search that doesn't find it.
#[test]
fn a_link_in_the_guide_goes_to_its_page() {
    let mut h = harness();
    h.event(Event::Text("识别扫描件".into()));
    h.run_steps(4);
    assert_eq!(listed(&h).1.as_deref(), Some("使用说明"));
    h.get_by_role_and_label(egui::accesskit::Role::Link, "扫描件").click();
    h.run_steps(4);
    let (rows, shown) = listed(&h);
    assert_eq!((rows.len(), shown.as_deref()), (11, Some("扫描件")));
    assert!(says(&h, "直接改扫描件上的字"));
}
