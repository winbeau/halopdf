//! The view options the command line and the settings file set: each key changes what it names,
//! a value it refuses changes nothing, and none of it dirties the document.

use crate::support::AppHarness as _;
use crate::support::apps::{harness, harness_pages, new_app};
use crate::support::drive::{App, dirty, doc_name, pages, resolved_theme, run_command};
use crate::support::fixtures::numbered_pages;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use halopdf_ui_egui::{HaloPdfApp, Mode};

#[test]
fn the_comment_tool_pin_is_an_option_and_is_saved() {
    let mut h = harness();
    assert!(!h.state().comment_prefs.pinned);
    for pinned in [true, false] {
        h.set_option("comment-tool-pinned", &pinned.to_string()).unwrap();
        assert_eq!(h.state().comment_prefs.pinned, pinned);
        // A fresh app that starts from what this one would save holds the same pin, whatever it held.
        let mut restarted = harness_pages(1);
        restarted.set_option("comment-tool-pinned", &(!pinned).to_string()).unwrap();
        restarted.state_mut().apply_settings(&h.state().settings_snapshot());
        restarted.run_steps(2);
        assert_eq!(restarted.state().comment_prefs.pinned, pinned);
        for invalid in ["yes", "1", "null", "[]", "{}"] {
            assert!(h.set_option("comment-tool-pinned", invalid).is_err(), "{invalid} is refused");
            assert_eq!(h.state().comment_prefs.pinned, pinned);
        }
        assert!(!dirty(&h));
    }
}

fn selected(h: &App) -> String {
    format!("{:?}", h.state().views[0].selected.items.iter().map(|p| p + 1).collect::<Vec<_>>())
}

/// Each option key changes the thing it names, a value it refuses changes nothing, and none of it
/// dirties the document.
#[test]
fn option_keys_change_what_they_name_and_refused_values_change_nothing() {
    let mut h = harness();
    assert_eq!(doc_name(&h), "doc.pdf");
    assert_eq!(pages(&h), 5);
    assert_eq!(h.state().views[0].current() + 1, 1);
    assert!(h.state().views[0].page_errors().is_empty());
    assert_eq!(selected(&h), "[]");
    assert_eq!(h.state().organize_zoom, 1.0);
    h.set_option("panel", "pages").unwrap();
    type Read = fn(&App) -> String;
    // The key, a value it takes, what reads the result and what it reads, and a value it refuses.
    let rows: [(&str, &str, Read, &str, &str); 6] = [
        ("thumbnail-zoom", "50", |h| h.state().views[0].thumbnail_zoom().to_string(), "0.5", "NaN"),
        ("page", "4", |h| (h.state().views[0].current() + 1).to_string(), "4", "not a page"),
        ("panel", "bookmarks", |h| h.query_by_label("This document has no bookmarks.").is_some().to_string(), "true", "nonsense"),
        ("select", "2,4", selected, "[2, 4]", "0,6"),
        ("select", "4-2,3", selected, "[2, 3, 4]", "0,6"),
        ("select", "", selected, "[]", "0,6"),
    ];
    for (key, value, read, expected, refused) in rows {
        h.set_option(key, value).unwrap();
        h.run_steps(3);
        assert_eq!(read(&h), expected, "{key} {value}");
        assert!(h.set_option(key, refused).is_err(), "{key} {refused} is refused");
        h.run_steps(2);
        assert_eq!(read(&h), expected, "a refused {key} changes nothing");
    }
    assert!(!dirty(&h));
    assert_eq!(h.state().organize_zoom, 1.0, "the thumbnail zoom is not the Organize grid's");
}

#[test]
fn page_shadows_are_an_app_wide_preference() {
    let mut h = harness();
    assert!(h.state().show_page_edge_shadows);
    for value in ["false", "true"] {
        h.set_option("show_page_edge_shadows", value).unwrap();
        assert_eq!(h.state().show_page_edge_shadows, value == "true");
    }
    for value in ["off", "1", "False", ""] {
        assert!(h.set_option("show_page_edge_shadows", value).is_err(), "{value:?} is refused");
        assert!(h.state().show_page_edge_shadows);
    }
    h.set_option("show_page_edge_shadows", "false").unwrap();
    assert!(!h.state().show_page_edge_shadows);
    h.state_mut().active = None;
    h.set_option("show_page_edge_shadows", "false").unwrap();
    assert!(!h.state().show_page_edge_shadows);
}

#[test]
fn the_default_workspace_applies_to_new_documents_and_a_session_choice_overrides_it() {
    let mut h = harness();
    h.set_option("default-mode", "edit").unwrap();
    assert_eq!(h.state().default_mode, Mode::Edit);
    assert!(h.set_option("default-mode", "unknown").is_err());
    let ctx = h.ctx.clone();
    h.state_mut().open_bytes(&ctx, "next.pdf", None, numbered_pages(1)).unwrap();
    assert_eq!(h.state().mode, Mode::Edit);
    h.set_option("mode", "read").unwrap();
    let ctx = h.ctx.clone();
    h.state_mut().open_bytes(&ctx, "another.pdf", None, numbered_pages(1)).unwrap();
    assert_eq!(h.state().mode, Mode::Read);
}

#[test]
fn theme_commands_and_options_set_the_preference_and_the_effective_colours() {
    use halopdf_theme::ModeChoice;
    let mut h = harness();
    // The desktop reports its scheme as the windowing integration does: the raw field and an event.
    let desktop = |h: &mut App, theme: egui::Theme| {
        h.input_mut().system_theme = Some(theme);
        h.input_mut().events.push(egui::Event::SystemTheme(theme));
    };
    desktop(&mut h, egui::Theme::Dark);
    h.run_steps(2);
    for (id, preference, effective) in [
        ("view.theme.system", ModeChoice::System, "Dark"),
        ("view.theme.light", ModeChoice::Light, "Light"),
        ("view.theme.dark", ModeChoice::Dark, "Dark"),
    ] {
        run_command(&mut h, id);
        assert_eq!(h.state().theme_preference, preference, "{id}");
        assert_eq!(resolved_theme(&h), effective, "{id}");
    }
    h.set_option("theme", "system").unwrap();
    desktop(&mut h, egui::Theme::Light);
    h.run_steps(2);
    assert_eq!(h.state().theme_preference, ModeChoice::System);
    assert_eq!(resolved_theme(&h), "Light", "the system's light scheme shows");
    assert!(h.set_option("theme", "purple").is_err());
    assert_eq!(h.state().theme_preference, ModeChoice::System);
}

#[test]
fn the_initial_zoom_option_is_applied_before_the_first_viewport_layout() {
    for percent in [50, 100, 200, 400] {
        let h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
            crate::support::install_runtime(&cc.egui_ctx);
            {
                let mut app: HaloPdfApp = new_app();
                app.open_bytes(&egui::Context::default(), "initial-zoom.pdf", None, numbered_pages(3)).unwrap();
                app.set_option(&egui::Context::default(), "zoom", &percent.to_string()).unwrap();
                assert_eq!(app.views[0].zoom(), f64::from(percent) / 100.0, "initial options must work before the viewport exists");
                app
            }
        });
        assert_eq!(h.state().views[0].zoom(), f64::from(percent) / 100.0);
    }
}
