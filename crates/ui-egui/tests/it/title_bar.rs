//! The title bar and the document tabs, as in Word for Mac: quick access at the start, the document's name in the middle,
//! the search at the end, and a row of tabs under the ribbon only when there is another tab to go to.

use egui::accesskit::Role;
use egui::{Key, Modifiers, Rect};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use halopdf_engine::Edit;
use halopdf_host::target::Os;
use halopdf_ui_egui::HaloPdfApp;

use crate::support::AppHarness as _;
use crate::support::apps::new_app;
use crate::support::fixtures::numbered_pages;
use crate::support::{ribbon_tab, shown_notice, skip_without_catalogs, skip_without_glyphs};

type App = Harness<'static, HaloPdfApp>;

const CUSTOMIZE: &str = "Customize Quick Access Toolbar";

/// A window with `docs` open, the last one in front.
fn harness_at(size: egui::Vec2, docs: &'static [&'static str]) -> App {
    let mut h = Harness::builder().with_size(size).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        for name in docs {
            app.open_bytes(&egui::Context::default(), name, None, numbered_pages(5)).unwrap();
        }
        app
    });
    h.run_steps(4);
    h
}

fn harness(docs: &'static [&'static str]) -> App {
    harness_at(egui::vec2(1440.0, 900.0), docs)
}

fn bar(h: &App) -> Rect {
    h.query_all_by_role(Role::Group)
        .find(|n| n.accesskit_node().label().is_some_and(|name| ["Title Bar", "标题栏"].contains(&name.as_str())))
        .expect("the window has a title bar")
        .rect()
}

/// The names of the buttons in the title bar, from its start.
fn buttons(h: &App) -> Vec<String> {
    let bar = bar(h);
    let mut found: Vec<(f32, String)> = h
        .query_all_by(|n| n.role() == Role::Button)
        .filter(|n| bar.contains_rect(n.rect()))
        .filter_map(|n| Some((n.rect().left(), n.accesskit_node().label()?)))
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, name)| name).collect()
}

/// The names of the document tabs, `None` while their row is not there.
fn tabs(h: &App) -> Option<Vec<String>> {
    let strip = h.query_by_role_and_label(Role::TabList, "Documents")?.rect();
    let ribbon = h.query_by_role_and_label(Role::TabList, "Tools").map(|ribbon| ribbon.rect());
    assert!(ribbon.is_none_or(|ribbon| strip.top() > ribbon.bottom()), "the tabs {strip:?} are under the ribbon {ribbon:?}");
    Some(h.query_all_by_role(Role::Tab).filter(|tab| strip.contains_rect(tab.rect())).filter_map(|tab| tab.accesskit_node().label()).collect())
}

fn edit(h: &mut App, edit: Edit) {
    let ctx = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx, edit));
    h.run_steps(3);
}

fn rotate(page: usize) -> Edit {
    Edit::RotatePages { pages: vec![page], degrees: 90 }
}

#[test]
fn the_title_bar_has_quick_access_the_name_and_the_search() {
    let h = harness(&["report.pdf"]);
    assert_eq!(buttons(&h), ["Home", "Save", "Undo", "Steps to undo", "Redo", "Print…", CUSTOMIZE, "report.pdf", "Search"]);
    let (bar, name) = (bar(&h), h.get_by_label("report.pdf").rect());
    assert!((name.center().x - bar.center().x).abs() <= 1.0, "the name {name:?} is in the middle of {bar:?}");
}

#[test]
fn one_document_has_no_tab_and_more_have_a_row_under_the_ribbon() {
    let mut h = harness(&["one.pdf"]);
    assert_eq!(tabs(&h), None, "one document needs no tab");
    let ctx = h.ctx.clone();
    h.state_mut().open_bytes(&ctx, "two.pdf", None, numbered_pages(2)).unwrap();
    h.run_steps(4);
    assert_eq!(tabs(&h).unwrap(), ["one.pdf", "two.pdf"]);
    assert!(buttons(&h).contains(&"two.pdf".to_owned()), "the title bar names the one in front");
    h.get_by_role_and_label(Role::Tab, "one.pdf").click();
    h.run_steps(3);
    assert!(buttons(&h).contains(&"one.pdf".to_owned()), "{:?}", buttons(&h));
    assert!(h.execute("file.close"));
    h.run_steps(3);
    assert_eq!(tabs(&h), None, "one is left");
    // Home has no document in front, so the one that is open is somewhere to go.
    h.get_by_role_and_label(Role::Button, "Home").click();
    h.run_steps(3);
    assert_eq!(tabs(&h).unwrap(), ["two.pdf"]);
    h.get_by_role_and_label(Role::Tab, "two.pdf").click();
    h.run_steps(3);
    assert_eq!((h.state().active, tabs(&h)), (Some(0), None));
}

#[test]
fn unsaved_changes_are_said_beside_the_name() {
    let mut h = harness(&["report.pdf"]);
    edit(&mut h, rotate(0));
    assert!(buttons(&h).contains(&"report.pdf — Edited".to_owned()), "{:?}", buttons(&h));
    assert!(h.execute("edit.undo"));
    h.run_steps(3);
    assert!(buttons(&h).contains(&"report.pdf".to_owned()), "{:?}", buttons(&h));
}

/// The menu of the name, by pointer and by keyboard, has what to do with the document first; what is about tabs is there
/// once there is a row of them.
#[test]
fn the_name_opens_the_menu_of_its_tab() {
    let mut h = harness(&["report.pdf"]);
    h.get_by_label("report.pdf").click();
    h.run_steps(3);
    let rows = |h: &App| -> Vec<String> {
        let menus = h.get_by_role(Role::MenuBar).rect();
        let mut rows: Vec<(f32, String)> = h
            .query_all_by_role(Role::MenuItem)
            .filter(|row| !menus.contains_rect(row.rect()))
            .filter_map(|row| Some((row.rect().top(), row.accesskit_node().label()?)))
            .collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        rows.into_iter().map(|(_, name)| name).collect()
    };
    let document = |h: &App| rows(h).iter().take(3).map(|row| row.replace("File Explorer", "Finder")).collect::<Vec<_>>();
    assert_eq!(document(&h), ["Rename…", "Reveal in Finder", "Duplicate tab"]);
    assert_eq!(rows(&h)[3..], ["Split right", "Split down"], "nothing about tabs for one document");
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(h.query_by_role_and_label(Role::MenuItem, "Split right").is_none());
    h.get_by_label("report.pdf").focus();
    h.run_steps(1);
    h.key_press(Key::Enter);
    h.run_steps(3);
    h.get_by_role_and_label(Role::MenuItem, "Duplicate tab").click();
    h.run_steps(4);
    assert_eq!(h.state().views.len(), 2);
    assert_eq!(tabs(&h).unwrap().len(), 2);
    let names = "report.pdf";
    h.query_all_by_role_and_label(Role::Button, names).next().expect("the name").click();
    h.run_steps(3);
    assert_eq!(document(&h), ["Rename…", "Reveal in Finder", "Duplicate tab"], "the document still comes first");
    for row in ["Pin tab", "Close Tab", "Close other tabs"] {
        assert!(rows(&h).contains(&row.to_owned()), "{row}: {:?}", rows(&h));
    }
}

#[test]
fn the_list_beside_undo_takes_back_every_step_down_to_the_one_picked() {
    let mut h = harness(&["report.pdf"]);
    assert!(h.get_by_label("Undo").accesskit_node().is_disabled(), "nothing to undo yet");
    edit(&mut h, rotate(0));
    edit(&mut h, Edit::DeletePages { pages: vec![4] });
    edit(&mut h, Edit::DeletePages { pages: vec![3] });
    let undo = h.get_by_label("Undo");
    undo.focus();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::ALT, Key::ArrowDown);
    h.run_steps(3);
    let menus = h.get_by_role(Role::MenuBar).rect();
    let rows = h.query_all_by_role(Role::MenuItem).filter(|row| !menus.contains_rect(row.rect()));
    let rows: Vec<String> = rows.filter_map(|row| row.accesskit_node().label()).collect();
    assert_eq!(rows, ["Delete page", "Delete page", "Rotate page"], "the last step first");
    h.get_all_by_role_and_label(Role::MenuItem, "Delete page").nth(1).unwrap().click();
    h.run_steps(4);
    let doc = h.state().session.get(h.state().views[0].id).unwrap();
    assert_eq!((doc.info.pages.len(), doc.undo_depth()), (5, 1), "both pages are back, and the rotation stays");
    assert_eq!(shown_notice(&h).as_deref(), Some("Undid 2 steps"));
    // The button itself takes back one.
    h.get_by_label("Undo").click();
    h.run_steps(3);
    assert_eq!(h.state().session.get(h.state().views[0].id).unwrap().undo_depth(), 0);
}

/// The check row `name` of the open menu.
fn row<'h>(h: &'h App, name: &str) -> egui_kittest::Node<'h> {
    h.get_all_by_role(Role::MenuItemCheckBox).find(|row| row.accesskit_node().label().as_deref() == Some(name)).expect("the menu has the row")
}

#[test]
fn the_user_chooses_the_quick_access_buttons_and_they_are_kept() {
    let mut h = harness(&["report.pdf"]);
    h.get_by_label(CUSTOMIZE).click();
    h.run_steps(3);
    let checked = |h: &App, name: &str| row(h, name).accesskit_node().toggled() == Some(egui::accesskit::Toggled::True);
    assert!(checked(&h, "Save") && !checked(&h, "Open"));
    // The menu stays open while the rows are switched.
    row(&h, "Open").click();
    h.run_steps(3);
    row(&h, "Print…").click();
    h.run_steps(3);
    assert!(checked(&h, "Open") && !checked(&h, "Print…"));
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert_eq!(buttons(&h), ["Home", "Open", "Save", "Undo", "Steps to undo", "Redo", CUSTOMIZE, "report.pdf", "Search"]);

    let saved = h.state().settings_snapshot();
    let mut fresh = new_app();
    fresh.apply_settings(&saved);
    assert_eq!(fresh.quick_access, ["file.open", "file.save", "edit.undo", "edit.redo"]);
}

#[test]
fn a_button_that_cannot_run_says_why() {
    let mut h = harness(&["report.pdf"]);
    for (button, why) in [("Undo", "Nothing to undo"), ("Redo", "Nothing to redo")] {
        assert!(h.get_by_label(button).accesskit_node().is_disabled());
        let at = h.get_by_label(button).rect().left_center() + egui::vec2(8.0, 0.0);
        h.hover_at(at);
        h.run_steps(8);
        h.get_by_label_contains(why);
    }
}

/// Tab goes through the title bar in the order it reads.
#[test]
fn the_keyboard_reaches_everything_in_the_title_bar() {
    let mut h = harness(&["report.pdf"]);
    edit(&mut h, rotate(0));
    h.get_by_role_and_label(Role::Button, "Home").focus();
    h.run_steps(1);
    let mut reached = Vec::new();
    for _ in 0..8 {
        reached.extend(h.query_all_by(|n| n.is_focused()).filter_map(|n| n.accesskit_node().label()));
        h.key_press(Key::Tab);
        h.run_steps(2);
    }
    reached.dedup();
    let bar = buttons(&h);
    // Redo has nothing to do now but is a stop, so that its name is read; the arrow beside Undo is one stop with it, and
    // Alt and the down arrow open its list.
    let stops: Vec<&String> = bar.iter().filter(|name| *name != "Steps to undo").collect();
    assert_eq!(reached.iter().filter(|name| bar.contains(name)).collect::<Vec<_>>(), stops);
}

/// In a narrow window the name gives way first; every button stays whole and apart.
#[test]
fn a_narrow_window_cuts_the_name_and_keeps_the_buttons() {
    for width in [1100.0, 760.0, 560.0] {
        let h = harness_at(egui::vec2(width, 700.0), &["a report with a long name that no narrow window has the room to show.pdf"]);
        let bar = bar(&h);
        let mut rects: Vec<(String, Rect)> = h
            .query_all_by(|n| n.role() == Role::Button)
            .filter(|n| bar.intersects(n.rect()) && n.rect().center().y < bar.bottom())
            .filter_map(|n| Some((n.accesskit_node().label()?, n.rect())))
            .filter(|(name, _)| name != "Steps to undo") // a part of Undo
            .collect();
        rects.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
        for name in ["Home", "Save", "Undo", "Redo", "Print…", CUSTOMIZE, "Search"] {
            assert!(rects.iter().any(|(label, rect)| label == name && bar.contains_rect(*rect)), "{width}: {name} is in {rects:?}");
        }
        for pair in rects.windows(2) {
            assert!(pair[0].1.right() <= pair[1].1.left() + 0.5, "{width}: {pair:?} overlap");
        }
    }
}

/// On a Mac the menus are at the top of the screen, so nothing stands between the title bar and the ribbon's tabs.
#[test]
fn nothing_stands_between_the_title_bar_and_the_ribbon_on_a_mac() {
    let mut h = harness(&["report.pdf"]);
    halopdf_ui::testing::windows::set_os(&h.ctx, Os::Mac);
    h.run_steps(4);
    let (bar, tab) = (bar(&h), ribbon_tab(&h, "Home").rect());
    assert!(tab.top() - bar.bottom() <= 8.0, "the tabs {tab:?} follow the title bar {bar:?}");
    // Nor is there an empty bar on Home, whose page starts right under the title bar.
    h.get_by_role_and_label(Role::Button, "Home").click();
    h.run_steps(4);
    let tabs = h.get_by_role_and_label(Role::TabList, "Documents").rect();
    assert!(tabs.top() - bar.bottom() <= 8.0, "the document tabs {tabs:?} follow the title bar {bar:?}");
}

#[test]
fn the_title_bar_is_all_in_chinese() {
    let name = "the_title_bar_is_all_in_chinese";
    if skip_without_catalogs(name) || skip_without_glyphs(name, "zh-hans", "") {
        return;
    }
    let mut h = harness(&["report.pdf"]);
    h.set_option("language", "zh-hans").unwrap();
    edit(&mut h, rotate(0));
    h.get_by_role_and_label(Role::Group, "标题栏");
    assert!(buttons(&h).contains(&"report.pdf — 已编辑".to_owned()), "{:?}", buttons(&h));
    h.get_by_label("自定义快速访问工具栏").click();
    h.run_steps(3);
    let mut texts: Vec<String> = h.query_all_by_role(Role::MenuItemCheckBox).filter_map(|row| row.accesskit_node().label()).collect();
    texts.extend(buttons(&h));
    h.key_press(Key::Escape);
    h.run_steps(3);
    h.get_by_label("report.pdf — 已编辑").click();
    h.run_steps(3);
    // The menu bar's titles are not of this menu; they hold their access keys, as in "文件(F)".
    let menus = h.get_by_role(Role::MenuBar).rect();
    let rows = h.query_all_by_role(Role::MenuItem).filter(|row| !menus.contains_rect(row.rect()));
    let rows: Vec<String> = rows.filter_map(|row| row.accesskit_node().label()).collect();
    assert!(rows.contains(&"复制标签页".to_owned()), "the menu of the name is open: {rows:?}");
    texts.extend(rows);
    for text in texts {
        // Finder is the name of an app.
        let own = text.replace("report.pdf", "").replace("Finder", "");
        assert!(!own.contains(|c: char| c.is_ascii_alphabetic()), "{text:?} is not in Chinese");
    }
}
