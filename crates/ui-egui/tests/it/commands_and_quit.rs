//! Commands, the palette, undo with a widget in focus, and quitting with unsaved work.

use crate::support::AppHarness as _;
use crate::support::apps::{harness, harness_pages};
use crate::support::drive::{
    App, click_label, close_requested, command_enabled, count_labelled, dirty, pages, palette_on_screen, run_command, search_text,
};
use crate::support::fire_menu;
use crate::support::input::{Button, click_at, press_command, type_text};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable as _;

fn undo(h: &mut App) {
    press_command(h, Key::Z, Modifiers::NONE);
}

fn redo(h: &mut App) {
    press_command(h, Key::Z, Modifiers::SHIFT);
}

#[test]
fn a_focused_button_keeps_the_document_undo_and_redo_shortcuts() {
    let mut h = harness_pages(2);
    h.query_all_by_label("Convert").next().expect("the ribbon's Convert tab").focus();
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(2);
    // The ribbon's All tools button takes a click while a tab holds focus.
    h.get_by_role_and_label(Role::Button, "All tools").click_accesskit();
    h.run_steps(2);
    assert!(h.ctx.egui_wants_keyboard_input());
    assert!(!h.ctx.text_edit_focused());
    run_command(&mut h, "page.insert_blank");
    assert_eq!(pages(&h), 3);
    undo(&mut h);
    assert_eq!(pages(&h), 2);
    redo(&mut h);
    assert_eq!(pages(&h), 3);
}

#[test]
fn a_focused_text_field_keeps_the_undo_of_its_own_text() {
    let mut h = harness_pages(2);
    let ctx = h.ctx.clone();
    h.state_mut()
        .apply_edit(&ctx, halopdf_engine::Edit::AddBookmark { parent: vec![], index: 0, title: "Target".into(), page: 0, left: None, top: None });
    run_command(&mut h, "page.insert_blank");
    h.set_option("panel", "bookmarks").unwrap();
    h.run_steps(3);
    h.get_by_role_and_label(Role::TextInput, "Search").focus();
    h.run_steps(2);
    assert!(h.ctx.text_edit_focused());
    type_text(&mut h, "target");
    assert_eq!(search_text(&h), "target");
    undo(&mut h);
    assert_eq!(search_text(&h), "");
    assert_eq!(pages(&h), 3, "the document's own undo stays where it was");
}

#[test]
fn commands_follow_the_document_and_the_palette_finds_them() {
    let mut h = harness();
    assert!(!command_enabled(&h, "edit.undo"));
    assert!(!h.execute("edit.undo"), "Undo is refused while there is nothing to undo");
    assert!(!h.execute("nope"), "a command that does not exist is refused");
    run_command(&mut h, "page.rotate");
    assert!(command_enabled(&h, "edit.undo"));
    // ⇧⌘K opens the palette; typing filters it; Escape closes it.
    press_command(&mut h, Key::K, Modifiers::SHIFT);
    assert!(palette_on_screen(&h), "the palette is on screen");
    type_text(&mut h, "split");
    assert!(count_labelled(&h, "split document") >= 1, "the palette lists Split document");
    // First Escape clears the query; second closes the palette.
    h.key_press(Key::Escape);
    h.run_steps(2);
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert!(!palette_on_screen(&h), "Escape closes the palette");
}

#[test]
fn the_cover_page_command_needs_two_page_view() {
    let mut h = harness();
    assert!(!command_enabled(&h, "view.layout.cover"));
    assert!(!h.execute("view.layout.cover"), "the cover toggle is refused until two-page view");
    run_command(&mut h, "view.layout.two_up");
    assert!(command_enabled(&h, "view.layout.cover"));
    run_command(&mut h, "view.layout.cover");
    assert!(h.state().views[0].view.cover);
}

#[test]
fn quitting_with_unsaved_changes_asks_and_cancel_keeps_the_document_open() {
    let mut h = harness();
    run_command(&mut h, "page.insert_blank");
    assert!(!close_requested(&h));
    fire_menu(&mut h, "app.quit");
    h.run_steps(3);
    assert!(!close_requested(&h), "the window does not close over unsaved changes");
    h.get_by_label("Cancel");
    // A second quit while the question is asking leaves it as it is.
    fire_menu(&mut h, "app.quit");
    h.run_steps(3);
    assert!(!close_requested(&h));
    assert!(dirty(&h));
    assert_eq!(pages(&h), 6);
    click_label(&mut h, "Cancel");
    assert!(h.query_by_label("Cancel").is_none(), "Cancel closes the question");
    assert_eq!(h.state().views.len(), 1);
    assert!(dirty(&h));
    assert_eq!(pages(&h), 6);
    assert!(!close_requested(&h));
}

#[test]
fn quitting_with_nothing_unsaved_closes_the_window() {
    let mut h = harness();
    assert!(!dirty(&h));
    fire_menu(&mut h, "app.quit");
    assert!(close_requested(&h));
}

#[test]
fn quitting_keeps_typing_in_an_inactive_tab_after_cancel() {
    let mut h = harness();
    h.state_mut().views[0].session.fill_text = Some(halopdf_ui_egui::fill_sign::TypeBox {
        page: 0,
        at: [40.0, 200.0],
        text: "Unsaved signature note".into(),
        size: 10.0,
        color: [0.0; 3],
        border: halopdf_ui_egui::fill_sign::TextBorder::NONE,
        focus: false,
    });
    h.state_mut().active = None;
    assert!(!dirty(&h));
    fire_menu(&mut h, "app.quit");
    h.run_steps(3);
    assert!(!close_requested(&h));
    click_label(&mut h, "Cancel");
    assert_eq!(h.state().views[0].session.fill_text.as_ref().unwrap().text, "Unsaved signature note");
    assert_eq!(h.state().views.len(), 1);
    assert!(!close_requested(&h));
}

#[test]
fn quitting_keeps_blocked_content_typing_after_cancel() {
    if crate::support::skip_without_glyphs("quitting_keeps_blocked_content_typing_after_cancel", "en", "Keep ♔") {
        return;
    }
    let mut h = harness();
    run_command(&mut h, "edit.text");
    h.run_steps(1);
    // The page is taller than the window, so click the middle of the part that shows.
    let point = {
        let view = &h.state().views[0];
        view.page_screen_rect(0).unwrap().intersect(view.viewport_rect()).center()
    };
    click_at(&mut h, point, Button::Primary);
    h.event(egui::Event::Text("Keep ♔".into()));
    h.run_steps(3);
    assert_eq!(h.state().views[0].session.content.draft.as_ref().unwrap().text, "Keep ♔");
    h.state_mut().active = None;
    assert!(!dirty(&h));
    fire_menu(&mut h, "app.quit");
    h.run_steps(3);
    assert!(!close_requested(&h));
    click_label(&mut h, "Cancel");
    assert_eq!(h.state().views[0].session.content.draft.as_ref().unwrap().text, "Keep ♔");
    assert_eq!(h.state().views.len(), 1);
    assert!(!close_requested(&h));
}
