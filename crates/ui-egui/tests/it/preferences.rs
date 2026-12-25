//! Preferences rows apply as they change and persist when the window closes.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
// PLAN: assumed public `halopdf_ui_egui::{Mode, units::Unit}` and `halopdf_theme::selection::MotionChoice` for tests
use halopdf_theme::selection::MotionChoice;
use halopdf_ui_egui::units::Unit;
use halopdf_ui_egui::{HaloPdfApp, Mode, side_panels};

const PDF: &[u8] = include_bytes!("../data/form.pdf");

type H = Harness<'static, HaloPdfApp>;

/// One row edit and the app state it must produce immediately.
struct Case {
    name: &'static str,
    page: &'static str,
    edit: fn(&mut H),
    applied: fn(&HaloPdfApp) -> bool,
}

fn harness() -> H {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::support::apps::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "form.pdf", None, PDF.to_vec()).unwrap();
            app.recent.extend((0..5).map(|n| halopdf_ui_egui::RecentFile {
                name: format!("{n}.pdf"),
                path: format!("/nowhere/{n}.pdf"),
                pages: 1,
                size: 0,
                ..Default::default()
            }));
            // The Tools panel side applies to an open panel: a closed one has no edge to move, and the default
            // workspace starts it closed.
            app.set_left_open(true);
            app
        }
    });
    h.run_steps(4);
    h
}

/// Whether the Preferences window is on screen: its search field shows while it is open.
fn preferences_shown(h: &H) -> bool {
    h.query_by_role_and_label(egui::accesskit::Role::TextInput, "Search settings").is_some()
}

fn click(h: &mut H, label: &str) {
    // A long page scrolls: bring the row into view first.
    h.get_by(|node| !node.is_hidden() && node.role() != egui::accesskit::Role::Label && node.label().as_deref() == Some(label)).scroll_to_me();
    h.run_steps(3);
    h.get_by(|node| !node.is_hidden() && node.role() != egui::accesskit::Role::Label && node.label().as_deref() == Some(label)).click();
    h.run_steps(3);
}

/// Picks `option` of the choice row `row`: a short choice is a row of radio buttons, a long one a drop-down whose
/// options show once it opens.
fn choose(h: &mut H, row: &str, option: &str) {
    use egui::accesskit::Role;
    if h.query_by_role_and_label(Role::RadioGroup, row).is_some() {
        h.get_by_role_and_label(Role::RadioGroup, row).scroll_to_me();
        h.run_steps(3);
        h.get_by_role_and_label(Role::RadioGroup, row).get_by_label(option).click();
        h.run_steps(3);
    } else {
        click(h, row);
        click(h, option);
    }
}

/// Replaces the text of the field named `label` through the keyboard, as a user would.
fn type_into(h: &mut H, label: &str, text: &str) {
    let role = if label == "Recent files to keep" { egui::accesskit::Role::SpinButton } else { egui::accesskit::Role::TextInput };
    h.get_by_role_and_label(role, label).scroll_to_me();
    h.run_steps(3);
    h.get_by_role_and_label(role, label).click();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(role, label).type_text(text);
    h.run_steps(3);
}

fn cases() -> Vec<Case> {
    vec![
        Case {
            name: "default mode",
            page: "General",
            edit: |h| {
                // A choice row is a drop-down: its options show once it opens.
                choose(h, "Default workspace mode", "E-Sign");
            },
            applied: |a| a.default_mode == Mode::Sign,
        },
        Case {
            name: "layout and continuous on the active view",
            page: "View",
            edit: |h| {
                // A choice row is a drop-down: its options show once it opens.
                choose(h, "Default page display", "Two-page view");
                click(h, "Continuous scrolling");
            },
            applied: |a| {
                let v = &a.views[0].view;
                v.display == halopdf_pages::PageDisplay::TwoUp && v.continuous != crate::support::apps::new_app().views.first().is_none_or(|_| true)
            },
        },
        Case {
            name: "units",
            page: "Language & units",
            edit: |h| {
                choose(h, "Units", Unit::Millimetres.label());
            },
            applied: |a| a.units == Unit::Millimetres,
        },
        Case {
            name: "tools side and rail side",
            page: "General",
            edit: |h| {
                // Each side row is a drop-down of Left and Right.
                choose(h, "Tools panel side", "Left");
                choose(h, "Navigation rail side", "Right");
            },
            applied: |a| {
                let dock = side_panels::state(a);
                dock["tools_side"] == "left" && dock["rail_side"] == "right"
            },
        },
        Case {
            name: "animation effects",
            page: "Appearance",
            edit: |h| {
                choose(h, "Animation effects", "Off");
            },
            applied: |a| a.animation_effects == MotionChoice::Off,
        },
        Case {
            name: "recent limit truncates",
            page: "General",
            edit: |h| type_into(h, "Recent files to keep", "2"),
            applied: |a| a.recent_limit == 2 && a.recent.len() == 2,
        },
        Case {
            name: "comment author",
            page: "Comments",
            edit: |h| type_into(h, "Name on new comments", "Ada"),
            applied: |a| a.comment_prefs.author == "Ada",
        },
        Case {
            name: "date format",
            page: "Forms & signatures",
            edit: |h| type_into(h, "Pattern", "dd.mm.yyyy"),
            applied: |a| a.session.date_format() == "dd.mm.yyyy",
        },
    ]
}

fn edited(case: &Case) -> H {
    let mut h = harness();
    h.state_mut().open_preferences();
    h.run_steps(4);
    crate::support::preferences_page(&mut h, case.page);
    (case.edit)(&mut h);
    h
}

#[test]
fn preference_rows_apply_live_and_survive_closing() {
    for case in cases() {
        let mut h = edited(&case);
        assert!((case.applied)(h.state()), "{} ({}): a row applies immediately", case.name, case.page);
        // A change applies at once, so there is no OK: the window is closed.
        click(&mut h, "Close");
        h.run_steps(3);
        assert!(!preferences_shown(&h), "{}: Close closes the window", case.name);
        assert!((case.applied)(h.state()), "{}: closing keeps the change", case.name);

        let mut h = edited(&case);
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        assert!(preferences_shown(&h), "{}: the first Escape goes back to the categories", case.name);
        assert!((case.applied)(h.state()), "{}: leaving the page keeps the change", case.name);
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        assert!(!preferences_shown(&h), "{}: the second Escape closes the window", case.name);
        assert!((case.applied)(h.state()), "{}: Escape keeps the change", case.name);
    }
}
