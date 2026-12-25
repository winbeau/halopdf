//! The editor a bookmark is renamed in: what typing replaces, where the caret stays and what Escape leaves.

use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use halopdf_engine::Edit;
use halopdf_ui_egui::HaloPdfApp;

use crate::support::fixtures::numbered_pages;
use crate::support::{AppHarness as _, off_ribbon};

type App = Harness<'static, HaloPdfApp>;

/// A document with the bookmarks "Intro" and "Results", saved as far as the app knows, its Bookmarks panel open.
fn harness() -> App {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let ctx = egui::Context::default();
        let mut app = crate::support::apps::new_app();
        app.set_option(&ctx, "language", "en").unwrap();
        app.open_bytes(&ctx, "pages.pdf", None, numbered_pages(3)).unwrap();
        for (index, title) in ["Intro", "Results"].into_iter().enumerate() {
            assert!(app.apply_edit(&ctx, Edit::AddBookmark { parent: vec![], index, title: title.into(), page: index, left: None, top: None }));
        }
        app.set_option(&ctx, "left", "closed").unwrap();
        app.set_option(&ctx, "panel", "bookmarks").unwrap();
        app
    });
    h.run_steps(6);
    h
}

fn titles(h: &App) -> Vec<String> {
    let app = h.state();
    app.session.get(app.views[0].id).unwrap().info.outline.iter().map(|item| item.title.clone()).collect()
}

/// How many steps can be undone.
fn steps(h: &App) -> usize {
    let app = h.state();
    app.session.get(app.views[0].id).unwrap().undo_depth()
}

/// Opens the editor on `title` from its menu.
fn rename(h: &mut App, title: &str) {
    h.get_by_label(title).click_secondary();
    h.run_steps(2);
    off_ribbon(h, h.query_all_by_label("Rename")).click();
    h.run_steps(4);
    assert_eq!(editor(h).as_deref(), Some(title), "the editor is open with the title");
}

/// What the open editor holds: the text field that has the keyboard.
fn editor(h: &App) -> Option<String> {
    let field = h.query_all_by_role(Role::TextInput).find(|field| field.accesskit_node().is_focused());
    field.and_then(|field| field.value())
}

fn type_text(h: &mut App, text: &str) {
    h.event(egui::Event::Text(text.into()));
    h.run_steps(2);
}

/// Escape closes the editor and leaves the title, with no step to undo and the panel still open.
#[test]
fn escape_cancels_a_rename() {
    let mut h = harness();
    let before = steps(&h);
    rename(&mut h, "Results");
    type_text(&mut h, "Findings");
    assert_eq!(editor(&h).as_deref(), Some("Findings"));
    h.key_press(Key::Escape);
    h.run_steps(4);
    assert_eq!(editor(&h), None, "the editor is closed");
    assert_eq!(titles(&h), ["Intro", "Results"]);
    assert_eq!(steps(&h), before);
    assert!(h.query_by_label("Results").is_some(), "the panel is still there");
    // The next one starts from the title, not from what was given up.
    rename(&mut h, "Results");
    h.key_press(Key::Enter);
    h.run_steps(4);
    assert_eq!((titles(&h), steps(&h)), (vec!["Intro".to_owned(), "Results".to_owned()], before), "a title kept is no change");
}

/// The whole title is selected as the editor opens, from the menu and on a new bookmark: typing replaces it at once.
#[test]
fn typing_replaces_the_title_when_the_editor_opens() {
    let mut h = harness();
    rename(&mut h, "Results");
    type_text(&mut h, "Findings");
    h.key_press(Key::Enter);
    h.run_steps(4);
    assert_eq!(titles(&h), ["Intro", "Findings"]);

    h.key_press_modifiers(Modifiers::COMMAND, Key::B);
    h.run_steps(4);
    assert_eq!(editor(&h).as_deref(), Some("Untitled"));
    type_text(&mut h, "Appendix");
    h.key_press(Key::Enter);
    h.run_steps(4);
    assert!(titles(&h).contains(&"Appendix".to_owned()), "{:?}", titles(&h));
}

/// The title is selected once, as the editor opens: a caret moved afterwards stays where it is, however many frames
/// pass before the next letter.
#[test]
fn a_rename_editor_keeps_the_users_caret_across_frames() {
    let mut h = harness();
    rename(&mut h, "Results");
    h.key_press(Key::End);
    h.run_steps(20);
    for letter in [" ", "2", "7"] {
        type_text(&mut h, letter);
        h.run_steps(10);
    }
    assert_eq!(editor(&h).as_deref(), Some("Results 27"));
    h.key_press(Key::Home);
    h.run_steps(20);
    type_text(&mut h, "Our ");
    h.key_press(Key::Enter);
    h.run_steps(4);
    assert_eq!(titles(&h), ["Intro", "Our Results 27"]);
}
