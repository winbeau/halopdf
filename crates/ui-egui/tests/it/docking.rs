//! The dock around the page: panes open and close from the rail and the options, the toolbar docks
//! beside or above the page, and the layout is saved and restored.

use std::sync::Arc;

use crate::support::AppHarness as _;
use crate::support::apps::harness;
use crate::support::drive::{App, doc_facts, pages, run_command};
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable as _;
use halopdf_behavior::DockSide;
use halopdf_behavior::dock::{Action, DockPlacement, Permissions};
use halopdf_ui_egui::settings::import_json;
use halopdf_ui_egui::side_panels::{self, PanelId};
use serde_json::{Value, json};

/// The dock's state, as the app reports it.
fn dock(h: &App) -> Value {
    side_panels::state(h.state())
}

/// A dock request, then the frames that lay it out.
fn dock_request(h: &mut App, params: Value) {
    side_panels::command(h.state_mut(), false, &params).unwrap_or_else(|e| panic!("{params}: {e}"));
    h.run_steps(3);
}

/// What the app lets the user do to each panel, restated: the tools and the toolbar never collapse to icons or share
/// their column, and the page area is protected.
fn permissions(panel: &PanelId) -> Permissions {
    match panel {
        PanelId::Document => Permissions::PROTECTED,
        PanelId::Tools | PanelId::Toolbar => Permissions::ALL.collapses(false).shares_column(false),
        _ => Permissions::ALL,
    }
}

/// Dropping the toolbar on the page's top or bottom edge reserves its controls and grip.
#[test]
fn a_horizontal_toolbar_fits_its_controls_above_or_below_the_page() {
    for side in [DockSide::Top, DockSide::Bottom] {
        let mut h = harness();
        h.set_option("mode", "edit").unwrap();
        // The toolbar is tucked away in a new window (the ribbon holds the tools); it is opened to be docked.
        dock_request(&mut h, json!({"panel": "toolbar", "open": true}));
        let dock_bottom = h.get_by_role_and_label(Role::Canvas, "Pages").rect().bottom();
        let action = Action::move_beside(PanelId::Toolbar, PanelId::Document, DockPlacement::Edge(side));
        Arc::make_mut(&mut h.state_mut().dock).apply(action, false, permissions).expect("the toolbar docks at the page's edge");
        for width in [1400.0, 820.0, 1400.0] {
            h.set_size(egui::vec2(width, 900.0));
            h.run_steps(6);
            let rail = h.get_by_role_and_label(Role::Toolbar, "Toolbar").rect();
            let pages = h.get_by_role_and_label(Role::Canvas, "Pages").rect();
            let grip = h.get_by_role_and_label(Role::Button, "Toolbar").rect();
            let gap = if side == DockSide::Top { pages.top() - rail.bottom() } else { grip.top() - pages.bottom() + dock_bottom - rail.bottom() };
            let sizes = halopdf_ui::docking::DockSizes::of(&h.ctx);
            // The dock also enforces its theme's minimum panel body and strip height.
            let floor = (sizes.least_pane + sizes.strip - grip.height() - rail.height()).max(0.0);
            assert!((-1.0..=floor + sizes.gap + 1.0).contains(&gap), "{side:?}, width {width}: {gap} blank points between the toolbar and the pages");
            assert!(rail.contains(h.get_by_role_and_label(Role::Button, "Edit toolbar").rect().center()));
        }
    }
}

#[test]
fn a_docked_toolbar_opens_the_editor_from_its_gear() {
    let mut h = harness();
    dock_request(&mut h, json!({"panel": "tools", "open": false}));
    // The toolbar is tucked away in a new window (the ribbon holds the tools); it is opened to be docked.
    dock_request(&mut h, json!({"panel": "toolbar", "open": true}));
    dock_request(&mut h, json!({"panel": "toolbar", "edge": "left"}));
    let gear = h.get_by_label("Edit toolbar").rect();
    crate::support::drive::click_rect(&mut h, gear);
    assert!(h.query_by_role_and_label(Role::TextInput, "Search Tools").is_some(), "the editor opens beside the docked rail");
}

#[test]
fn panes_open_close_and_survive_a_restore() {
    let mut h = harness();
    h.set_option("panel", "bookmarks").unwrap();
    h.run_steps(3);
    dock_request(&mut h, json!({"panel": "tools", "open": false}));
    assert_eq!(dock(&h)["tools_open"], false);
    dock_request(&mut h, json!({"panel": "side", "open": false}));
    assert_eq!(dock(&h)["side_open"], false);
    assert!(h.query_by_label("This document has no bookmarks.").is_none());
    // Reopening the side panel brings back the one open last.
    dock_request(&mut h, json!({"panel": "side", "open": true}));
    h.get_by_label("This document has no bookmarks.");
    assert_eq!(dock(&h)["side_panel"], "Bookmarks");
    // What the app would save holds the layout in its dock section; a fresh app that starts from it
    // shows the same panes.
    let saved = h.state().settings_snapshot();
    assert!(saved.dock.dock.is_some(), "the layout is in the saved dock section");
    let mut reloaded = harness();
    reloaded.state_mut().apply_settings(&saved);
    reloaded.run_steps(4);
    assert_eq!(dock(&reloaded), dock(&h), "the restored panes are the saved ones");
    dock_request(&mut reloaded, json!({"panel": "tools", "open": true}));
    assert_eq!(dock(&reloaded)["tools_open"], true);
    reloaded.set_option("tools-side", "right").unwrap();
    assert_eq!(dock(&reloaded)["tools_side"], "right");
    run_command(&mut reloaded, "ui.dock.reset");
    let state = dock(&reloaded);
    // A new window keeps the Tools pane closed (the ribbon holds the tools), so that is where reset puts it back.
    assert_eq!((state["tools_side"].clone(), state["tools_open"].clone()), (json!("left"), json!(false)), "reset puts the Tools pane back");
    assert_eq!(pages(&reloaded), 5);
}

#[test]
fn invalid_panel_requests_change_nothing() {
    let mut h = harness();
    let before = dock(&h);
    for params in [
        json!({"panel": "canvas"}),
        json!({"panel": "inspector", "open": true}),
        json!({}),
        json!({"panel": "tools", "open": "yes"}),
        json!({"panel": "tools", "width": "wide"}),
        json!({"panel": "side", "width": 300, "open": 1}),
    ] {
        assert!(side_panels::command(h.state_mut(), false, &params).is_err(), "{params} is refused");
        assert_eq!(dock(&h), before);
        assert_eq!(pages(&h), 5);
        assert!(!crate::support::drive::dirty(&h));
    }
}

#[test]
fn home_and_combine_hide_the_side_panel_without_forgetting_it() {
    let mut h = harness();
    h.set_option("panel", "bookmarks").unwrap();
    let before = dock(&h);
    for combine in [false, true] {
        if combine {
            h.state_mut().open_combine_tab();
        } else {
            h.state_mut().active = None;
        }
        h.run_steps(4);
        assert!(h.query_by_label("This document has no bookmarks.").is_none());
        assert_eq!(dock(&h)["side_panel"], "Bookmarks", "the panel is remembered while hidden");
        assert_eq!(dock(&h), before);
        h.state_mut().active = Some(0);
        h.state_mut().combine_tab.focused = false;
        h.run_steps(4);
        h.get_by_label("This document has no bookmarks.");
        assert_eq!(dock(&h), before);
    }
}

/// A saved dock section that does not read leaves the dock at its default and costs the other
/// preferences nothing, whether it came from the last release's file or from this one's.
#[test]
fn malformed_panel_settings_preserve_other_preferences() {
    for json in [
        r#"{"docking":{"layout":{"root":null,"floating":[]},"hidden":[]},"default_mode":"edit","flatten_fill_sign":true}"#,
        r#"{"side_panels":"not a layout","default_mode":"edit","flatten_fill_sign":true}"#,
    ] {
        let (settings, _) = import_json(json);
        let mut h = harness();
        let default_dock = dock(&h);
        h.state_mut().apply_settings(&settings);
        h.run_steps(3);
        assert_eq!(dock(&h), default_dock, "{json}");
        let saved = h.state().settings_snapshot();
        assert_eq!(saved.layout.default_mode, Some(halopdf_ui_egui::Mode::Edit), "{json}");
        assert_eq!(saved.behavior.flatten_fill_sign, Some(true), "{json}");
    }
}

#[test]
fn the_status_bar_opens_the_navigation_pane_and_closes_it() {
    let mut h = harness();
    let document = doc_facts(&h);
    h.get_by_role_and_label(Role::Button, "Navigation pane").click();
    h.run_steps(4);
    h.get_by_role_and_label(Role::Button, "Bookmarks").click();
    h.run_steps(4);
    h.get_by_label("This document has no bookmarks.");
    h.get_by_role_and_label(Role::Button, "Navigation pane").click();
    h.run_steps(4);
    assert_eq!(dock(&h)["side_open"], false);
    assert!(h.query_by_label("This document has no bookmarks.").is_none());
    assert_eq!(doc_facts(&h), document);
}

#[test]
fn read_mode_keeps_the_rail_click_to_close_policy() {
    let mut h = harness();
    h.set_option("panel", "bookmarks").unwrap();
    h.set_option("mode", "read").unwrap();
    h.run_steps(3);
    assert_eq!(dock(&h)["side_panel"], "Bookmarks");
    h.get_by_role_and_label(Role::Button, "Navigation pane").click();
    h.run_steps(3);
    assert_eq!(dock(&h)["side_open"], false);
    assert_eq!(h.state().mode, halopdf_ui_egui::Mode::Read);
}

#[test]
fn the_navigation_rail_and_modes_align_with_neighboring_controls() {
    let h = harness();
    let midpoint = |role, name| h.get_by_role_and_label(role, name).rect().center();
    // The modes are the ribbon's tabs now, on a line of their own with the buttons that end the strip.
    let tab = crate::support::ribbon_tab(&h, "Home").rect().center();
    let end = midpoint(Role::Button, "All tools");
    assert!((tab.y - end.y).abs() <= 2.0, "the tabs and the strip's buttons share a line: {tab:?}, {end:?}");
    // The rail's view controls moved to the status bar, where the pane's button and the zoom controls share a line.
    let pages = midpoint(Role::Button, "Navigation pane");
    let zoom = midpoint(Role::Button, "Zoom in");
    assert!((pages.y - zoom.y).abs() <= 1.0, "the view controls align with the panel icons: {pages:?}, {zoom:?}");
}
