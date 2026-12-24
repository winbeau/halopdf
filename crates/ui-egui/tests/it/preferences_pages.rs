//! Preferences as categories: every setting can be found, a search leads to it, a page's defaults come back and can be
//! taken back, and the units follow the system until one is picked.

use crate::support::{AppHarness as _, preferences_page};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use halopdf_ui_egui::units::Unit;
use halopdf_ui_egui::{HaloPdfApp, settings};

type H = Harness<'static, HaloPdfApp>;

/// The categories as the first view shows them, with a setting of each page.
const CATEGORIES: [(&str, &str); 8] = [
    ("General", "Recent files to keep"),
    ("Appearance", "Interface size"),
    ("Language & units", "Interface language"),
    ("View", "Continuous scrolling"),
    ("Editing", "Show rulers"),
    ("Comments", "Name on new comments"),
    ("Forms & signatures", "Highlight fields"),
    ("Print", "Collate copies"),
];

fn opened(size: egui::Vec2) -> H {
    let mut h = Harness::builder().with_size(size).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::support::apps::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_preferences();
        app
    });
    h.run_steps(5);
    h
}

fn dialog(h: &H) -> egui::Rect {
    h.get_by_role_and_label(Role::Dialog, "Preferences").rect()
}

fn has(h: &H, label: &str) -> bool {
    h.query_all_by_label(label).any(|node| !node.accesskit_node().is_hidden())
}

fn escape(h: &mut H) {
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
}

/// Each category opens its page and Show All comes back, the window as wide on every page; in a small window it stays on
/// screen with its Close button.
#[test]
fn each_category_opens_its_page_and_back() {
    for size in [egui::vec2(1440.0, 900.0), egui::vec2(1100.0, 700.0)] {
        let mut h = opened(size);
        let width = dialog(&h).width();
        for (category, setting) in CATEGORIES {
            assert!(has(&h, category), "{category}");
            assert!(!has(&h, setting), "{setting} waits on its page");
            preferences_page(&mut h, category);
            assert!(has(&h, setting), "{category} has {setting}");
            assert_eq!(dialog(&h).width(), width, "{category}");
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            assert!(screen.contains_rect(dialog(&h)), "{category}: {:?}", dialog(&h));
            assert!(dialog(&h).contains_rect(h.get_by_role_and_label(Role::Button, "Close").rect()), "{category}");
            h.get_by_role_and_label(Role::Button, "Show All").click();
            h.run_steps(4);
        }
    }
}

/// The place of `text` as it is painted, when all of it is: a text cut short ends in an ellipsis or leaves its place.
fn painted_whole(h: &H, text: &str) -> Option<egui::Rect> {
    fn find(shape: &egui::Shape, clip: egui::Rect, wanted: &str) -> Option<egui::Rect> {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| find(shape, clip, wanted)),
            egui::Shape::Text(text) if text.galley.text() == wanted && !text.galley.elided => {
                Some(text.visual_bounding_rect()).filter(|rect| clip.expand(1.0).contains_rect(*rect))
            }
            _ => None,
        }
    }
    h.output().shapes.iter().find_map(|shape| find(&shape.shape, shape.clip_rect, text))
}

/// In English the names of the categories show whole, and so does the longest sentence beside a check box, in as many
/// lines as it takes and clear of the box under it.
#[test]
fn long_english_names_show_whole() {
    let mut h = opened(egui::vec2(1440.0, 900.0));
    for name in ["General", "Appearance", "Editing", "Comments"] {
        assert!(painted_whole(&h, name).is_some(), "{name} is cut short");
    }
    preferences_page(&mut h, "General");
    let sentence = "Restore the last view (page, zoom and page display) when a document is opened again";
    let long = painted_whole(&h, sentence).expect("the sentence is cut short");
    let next = painted_whole(&h, "Reload documents when their files change on disk").expect("the next box shows");
    assert!(next.top() > long.bottom(), "{long:?} runs into {next:?}");
    assert!(dialog(&h).contains_rect(long));
}

/// The first view is reached by the keyboard: Tab to a category, Enter opens it.
#[test]
fn a_category_opens_from_the_keyboard() {
    let mut h = opened(egui::vec2(1440.0, 900.0));
    h.get_by_role(Role::Dialog).get_by_role_and_label(Role::Button, "Comments").focus();
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert!(has(&h, "Name on new comments"));
    escape(&mut h);
    assert!(has(&h, "Forms & signatures"), "back at the categories");
    escape(&mut h);
    assert!(h.query_by_role(Role::Dialog).is_none());
}

#[test]
fn keyboard_shortcuts_open_their_own_window() {
    let mut h = opened(egui::vec2(1440.0, 900.0));
    preferences_page(&mut h, "Keyboard shortcuts");
    assert!(h.query_all_by_role(Role::Dialog).count() >= 2, "the shortcuts open over Preferences");
}

/// A search finds settings by their names and what they are about, says where each is, and a press leads to it.
#[test]
fn a_search_leads_to_the_setting() {
    let mut h = opened(egui::vec2(1440.0, 900.0));
    let search = |h: &H| h.get_by_role_and_label(Role::TextInput, "Search settings").rect().center();
    let at = search(&h);
    h.get_by_role_and_label(Role::TextInput, "Search settings").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, "Search settings").type_text("mouse wheel");
    h.run_steps(4);
    let found = h.query_all_by_label_contains("Scroll speed").next().expect("the setting is found").rect();
    assert!(found.top() > at.y, "listed under the field");
    assert!(has(&h, "1 match"));
    h.get_all_by_label_contains("Scroll speed").next().unwrap().click();
    h.run_steps(6);
    assert!(h.query_by_role_and_label(Role::RadioGroup, "Scroll speed").is_some(), "its page is open");
    assert!(has(&h, "Continuous scrolling") && !has(&h, "1 match"));

    h.get_by_role_and_label(Role::TextInput, "Search settings").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, "Search settings").type_text("no such setting");
    h.run_steps(4);
    assert!(has(&h, "No matching settings"));
}

/// Restore Defaults resets the page it stands on and no other, and Undo Restore brings the page back.
#[test]
fn defaults_come_back_for_one_page_and_can_be_taken_back() {
    let mut h = opened(egui::vec2(1440.0, 900.0));
    {
        let app = h.state_mut();
        app.comment_prefs.author = "Ada".into();
        app.comment_prefs.hide_empty_highlight_hover = !app.comment_prefs.hide_empty_highlight_hover;
        app.recent_limit = 3;
        // Opened again, the window shows what the app has now.
        app.set_option(&egui::Context::default(), "dialog", "none").unwrap();
        app.open_preferences_at("comment");
    }
    h.run_steps(5);
    let hidden = h.state().comment_prefs.hide_empty_highlight_hover;
    let press = |h: &mut H, label: &str| {
        h.get_by_role_and_label(Role::Button, label).click();
        h.run_steps(4);
    };
    press(&mut h, "Restore Defaults");
    assert_ne!(h.state().comment_prefs.author, "Ada");
    assert_eq!(h.state().recent_limit, 3, "another page keeps its settings");
    assert!(h.get_by_role_and_label(Role::Button, "Restore Defaults").accesskit_node().is_disabled());
    press(&mut h, "Undo Restore");
    assert_eq!((h.state().comment_prefs.author.as_str(), h.state().comment_prefs.hide_empty_highlight_hover), ("Ada", hidden));
    assert!(!has(&h, "Undo Restore"));
    // A change after the reset is not thrown away by an undo that no longer fits.
    press(&mut h, "Restore Defaults");
    h.get_by_role(Role::CheckBox).click();
    h.run_steps(4);
    assert!(!has(&h, "Undo Restore"));
}

#[test]
fn units_follow_the_system_until_one_is_picked() {
    let mut h = opened(egui::vec2(1440.0, 900.0));
    h.set_option("dialog", "none").unwrap();
    h.state_mut().set_units(None);
    h.state_mut().open_preferences_at("language");
    h.run_steps(4);
    let row = |h: &H| h.get_by_role_and_label(Role::ComboBox, "Units").value().unwrap_or_default();
    assert_eq!(row(&h), format!("Same as the system ({})", Unit::system().label()));
    h.get_by_role_and_label(Role::ComboBox, "Units").click();
    h.run_steps(3);
    h.get_all_by_label("cm").last().expect("centimetres are offered").click();
    h.run_steps(4);
    assert_eq!((h.state().units, h.state().units_follow_system), (Unit::Centimetres, false));

    let restored = |json: &str| {
        let mut app = crate::support::apps::new_app();
        app.apply_settings(&settings::import_json(json).0);
        (app.units, app.units_follow_system)
    };
    let mut again = crate::support::apps::new_app();
    again.apply_settings(&h.state().settings_snapshot());
    assert_eq!((again.units, again.units_follow_system), (Unit::Centimetres, false), "kept across a restart");
    again.set_units(None);
    let mut followed = crate::support::apps::new_app();
    followed.apply_settings(&again.settings_snapshot());
    assert_eq!((followed.units, followed.units_follow_system), (Unit::system(), true));
    // Settings from before the choice: a unit that is not the region's was picked and stays, the region's own follows on.
    assert_eq!(restored(r#"{"units": "points"}"#), (Unit::Points, false));
    let system = serde_json::to_string(&Unit::system()).unwrap();
    assert_eq!(restored(&format!(r#"{{"units": {system}}}"#)), (Unit::system(), true));
}

/// The Print page edits what the Print dialog starts with.
#[test]
fn the_print_page_sets_what_the_print_dialog_starts_with() {
    let mut h = opened(egui::vec2(1440.0, 900.0));
    preferences_page(&mut h, "Print");
    h.get_by_role_and_label(Role::RadioGroup, "Colour").get_by_label("Grayscale").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::CheckBox, "Collate copies").click();
    h.run_steps(3);
    let draft = &h.state().print_draft;
    assert!(draft.grayscale && !draft.collate);
}

/// The app's icon heads About, as large as a Mac app's.
#[test]
fn about_shows_the_app_icon_large() {
    let mut h = opened(egui::vec2(1440.0, 900.0));
    h.set_option("dialog", "none").unwrap();
    h.run_steps(2);
    h.set_option("dialog", "about").unwrap();
    h.run_steps(4);
    let icon = h.get_by_role_and_label(Role::Image, "HaloPDF").rect();
    assert_eq!(icon.size(), egui::vec2(64.0, 64.0));
    assert!((icon.center().x - h.get_by_role(Role::Dialog).rect().center().x).abs() < 1.0, "centred");
}
