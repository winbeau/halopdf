//! Side panels: the Tools panel, the rail and the open side panel.

use crate::support::AppHarness as _;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use halopdf_ui_egui::HaloPdfApp;

const FIXTURE: &[u8] = b"%PDF-1.7
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj
2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 400] >> endobj
trailer << /Root 1 0 R >>
%%EOF";

const WIDTH: f32 = 1400.0;
const NO_BOOKMARKS: &str = "This document has no bookmarks.";

fn harness_sized(size: egui::Vec2, setup: impl FnOnce(&mut HaloPdfApp) + 'static) -> Harness<'static, HaloPdfApp> {
    let mut h = Harness::builder().with_size(size).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::support::apps::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "doc.pdf", None, FIXTURE.to_vec()).unwrap();
            setup(&mut app);
            app
        }
    });
    h.run_steps(6);
    h
}

fn harness(setup: impl FnOnce(&mut HaloPdfApp) + 'static) -> Harness<'static, HaloPdfApp> {
    harness_sized(egui::vec2(WIDTH, 900.0), setup)
}

/// The status bar's button, which opens and closes the navigation pane.
fn toggle(h: &Harness<'static, HaloPdfApp>) -> egui::Rect {
    h.get_by_role_and_label(Role::Button, "Navigation pane").rect()
}

fn side(h: &Harness<'static, HaloPdfApp>) -> egui::Rect {
    h.get_by_label(NO_BOOKMARKS).rect()
}

/// The Tools panel's All tools header button.
fn tools(h: &Harness<'static, HaloPdfApp>) -> egui::Rect {
    h.get_by_label("Expand all tools").rect()
}

/// The x of the dock divider next to the navigation pane, on its page side.
fn divider_x(h: &Harness<'static, HaloPdfApp>) -> f32 {
    let side_right = side(h).right();
    h.get_all_by_label("Resize panels")
        .map(|n| n.rect().center().x)
        .filter(|x| *x > side_right && *x < WIDTH / 2.0)
        .min_by(f32::total_cmp)
        .expect("the navigation pane has a divider")
}

#[test]
fn read_mode_shows_the_side_panel_without_tools() {
    let mut h = harness(|app| app.set_option(&egui::Context::default(), "panel", "bookmarks").unwrap());
    h.set_option("mode", "read").unwrap();
    h.run_steps(4);
    assert!(h.query_by_label("Expand all tools").is_none());
    // The panel is docked in the window's left half, above the status bar's toggle.
    assert!(side(&h).bottom() < toggle(&h).top() && side(&h).right() < WIDTH / 2.0);
    // The toggle closes and opens it there too.
    h.get_by_role_and_label(Role::Button, "Navigation pane").click();
    h.run_steps(4);
    assert!(h.query_by_label(NO_BOOKMARKS).is_none());
    h.get_by_role_and_label(Role::Button, "Navigation pane").click();
    h.run_steps(4);
    assert!(side(&h).bottom() < toggle(&h).top() && side(&h).right() < WIDTH / 2.0);
}

#[test]
fn a_dragged_width_is_remembered_across_restarts() {
    let mut h = harness(|app| app.set_option(&egui::Context::default(), "panel", "bookmarks").unwrap());
    let before = divider_x(&h);
    let edge = egui::pos2(before, side(&h).center().y);
    h.hover_at(edge);
    h.run_steps(1);
    h.drag_at(edge);
    h.run_steps(1);
    for i in 1..=4 {
        h.hover_at(edge + egui::vec2(10.0 * i as f32, 0.0));
        h.run_steps(1);
    }
    h.drop_at(edge + egui::vec2(40.0, 0.0));
    h.run_steps(3);
    let dragged = divider_x(&h);
    assert!(dragged > before + 20.0, "dragging the divider right widens the pane: {before} -> {dragged}");
    let snapshot = h.state().settings_snapshot();
    let restored = harness(move |app| app.apply_settings(&snapshot));
    let after = divider_x(&restored);
    assert!((after - dragged).abs() <= 1.0, "{dragged} -> {after}");
}

#[test]
fn f4_toggles_the_side_panel_and_shift_f4_the_tools_panel() {
    // The default workspace starts with the Tools panel closed; this test opens it.
    let mut h = harness(|app| {
        app.set_option(&egui::Context::default(), "panel", "bookmarks").unwrap();
        app.set_left_open(true);
    });
    h.get_by_label(NO_BOOKMARKS);
    h.key_press(egui::Key::F4);
    h.run_steps(3);
    assert!(h.query_by_label(NO_BOOKMARKS).is_none());
    // F4 again reopens the panel that was open, not the default.
    h.key_press(egui::Key::F4);
    h.run_steps(3);
    h.get_by_label(NO_BOOKMARKS);
    assert!(tools(&h).left() > WIDTH / 2.0);
    // Shift+F4 closes Tools and leaves the side panel alone.
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::F4);
    h.run_steps(3);
    assert!(h.query_by_label("Expand all tools").is_none());
    h.get_by_label(NO_BOOKMARKS);
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::F4);
    h.run_steps(3);
    h.get_by_label("Expand all tools");
}

/// The Open… button on the tab strip names the command by its `@id` row, in the interface
/// language (the way the menus do), not by the English command label (#8960).
#[test]
fn the_open_button_on_the_tab_strip_is_in_the_interface_language() {
    if crate::support::skip_without_catalogs("the_open_button_on_the_tab_strip_is_in_the_interface_language") {
        return;
    }
    let de = halopdf_ui_egui::i18n::Lang::from_code("de").unwrap();
    let expected = {
        halopdf_ui_egui::i18n::set_current(de);
        let expected = halopdf_ui_egui::i18n::menu_label("file.open", "Open…");
        halopdf_ui_egui::i18n::set_current(halopdf_ui_egui::i18n::Lang::EN);
        expected
    };
    if expected == "Open…" {
        eprintln!("skipping: German has no @id row for file.open");
        return;
    }
    let mut h = harness(|_| {});
    // The strip comes with a second document.
    let ctx = h.ctx.clone();
    for name in ["one.pdf", "two.pdf"] {
        h.state_mut().open_bytes(&ctx, name, None, crate::support::fixtures::numbered_pages(1)).unwrap();
    }
    h.set_option("language", "de").unwrap();
    h.run_steps(2);
    assert!(h.query_by_label(&expected).is_some(), "the Open… button is in the interface language: {expected:?}");
    assert!(h.query_by_label("Open…").is_none(), "the Open… button is not in English when the translation exists");
}

/// The ribbon's control that takes the place of the mode bar's tab for a workspace: Home's Edit text button, which opens
/// the panel Edit a PDF, and the strip's All tools button.
fn mode_control<'h>(h: &'h Harness<'static, HaloPdfApp>, label: &'h str) -> egui_kittest::Node<'h> {
    match label {
        "Edit" => h.get_by_role_and_label(Role::Button, "Edit text"),
        _ => h.get_by_role_and_label(Role::Button, label),
    }
}

/// Clicks the control that opens the tools of the workspace `label`.
fn click_mode_tab(h: &mut Harness<'static, HaloPdfApp>, label: &str) {
    if label == "Edit" {
        crate::support::ribbon_tab(h, "Home").click();
        h.run_steps(2);
    }
    mode_control(h, label).click();
    h.run_steps(4);
}

/// #8526: after the × closes Edit a PDF, clicking Home's Edit text, whose tool is already in hand, opens the panel again
/// rather than leaving no way back but Shift+F4. With the panel open, the click leaves it open.
#[test]
fn the_current_mode_tab_reopens_its_closed_tool_panel() {
    // A new window keeps the Tools pane closed (the ribbon holds the tools); this starts with it open to close it.
    let mut h = harness(crate::support::open_tools);
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::F4);
    h.run_steps(3);
    assert!(!h.state().left_open());
    click_mode_tab(&mut h, "All tools");
    h.get_by_label("Expand all tools");
    click_mode_tab(&mut h, "Edit");
    h.get_by_label("Close Edit a PDF").click();
    h.run_steps(4);
    assert!(!h.state().left_open(), "the × closes the Edit a PDF panel");
    click_mode_tab(&mut h, "Edit");
    assert!(h.state().left_open(), "Edit text opens the closed panel again");
    h.get_by_label("Close Edit a PDF");
    click_mode_tab(&mut h, "Edit");
    h.get_by_label("Close Edit a PDF");
}

#[test]
fn keyboard_and_accessibility_reopen_the_current_tool_panel() {
    // The Edit workspace, as for a person who has chosen it in the preferences.
    let mut h = harness(|app| app.set_option(&egui::Context::default(), "mode", "edit").unwrap());
    click_mode_tab(&mut h, "Edit");
    for key in [Some(egui::Key::Enter), Some(egui::Key::Space), None] {
        h.get_by_role_and_label(Role::Button, "Close Edit a PDF").click();
        h.run_steps(4);
        assert!(!h.state().left_open());
        // The ribbon's Home tab stays in front with the panel closed, so what shows the workspace is its mode.
        assert_eq!(h.state().mode, halopdf_ui_egui::Mode::Edit, "the workspace stays Edit while its panel is closed");
        let tab = mode_control(&h, "Edit");
        if let Some(key) = key {
            tab.focus();
            h.run_steps(2);
            h.key_press(key);
        } else {
            tab.click_accesskit();
        }
        h.run_steps(4);
        h.get_by_role_and_label(Role::Button, "Close Edit a PDF");
        assert!(h.state().left_open());
        assert_eq!(crate::support::ribbon_tab(&h, "Home").accesskit_node().is_selected(), Some(true));
    }
}
