//! Tools and panels driven the way a user drives them: typing into fields, dragging on the page, and the
//! labels a screen reader reads.

use crate::support::AppHarness as _;
use crate::support::apps::{harness, harness_pages};
use crate::support::drive::{App, click_label, click_rect, count_labelled, count_with_role, dirty, page_texts, pages, run_command, search_text};
use crate::support::input::{Button, click_at, drag_between, move_to, press_command, type_text};
use crate::support::off_ribbon;
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable as _;
use halopdf_ui_egui::QuickTool;
use halopdf_ui_egui::comments::CommentTool;
use halopdf_ui_egui::fill_sign::FillTool;

fn selected_pages(h: &App) -> Vec<usize> {
    h.state().views[0].selected.items.iter().map(|p| p + 1).collect()
}

#[test]
fn bookmark_titles_can_be_searched_by_typing() {
    let mut h = harness();
    for (index, title, page) in [(0, "Background", 0), (1, "Target chapter", 3)] {
        let ctx = h.ctx.clone();
        h.state_mut().apply_edit(&ctx, halopdf_engine::Edit::AddBookmark { parent: vec![], index, title: title.into(), page, left: None, top: None });
    }
    h.set_option("panel", "bookmarks").unwrap();
    h.run_steps(3);
    let field = h.get_by_role_and_label(Role::TextInput, "Search").rect();
    click_rect(&mut h, field);
    type_text(&mut h, "target");
    assert_eq!(search_text(&h), "target", "the Search field holds what was typed");
    h.get_by_label("Target chapter");
    assert!(h.query_by_label("Background").is_none());
    click_label(&mut h, "Target chapter");
    assert_eq!(h.state().views[0].current(), 3);
    if let Ok(dir) = std::env::var("HALOPDF_BOOKMARK_SHOTS") {
        let _gpu = crate::gpu();
        h.render().unwrap().save(format!("{dir}/filtered-bookmarks.png")).unwrap();
    }
    click_label(&mut h, "Clear");
    assert_eq!(search_text(&h), "", "Clear empties the Search field");
    h.get_by_label("Background");
    h.get_by_label("Target chapter");
    if let Ok(dir) = std::env::var("HALOPDF_BOOKMARK_SHOTS") {
        let _gpu = crate::gpu();
        h.render().unwrap().save(format!("{dir}/cleared-bookmarks.png")).unwrap();
    }
}

#[test]
fn ctrl_dragging_a_thumbnail_copies_the_page() {
    let mut h = harness_pages(3);
    // Exercise the OS the tests run on in the shell, not the pinned Linux one: the gesture reads the OS.
    craft::ui::testing::windows::set_os(&h.ctx, craft::host::target::Os::current());
    h.set_option("tool", "organize").unwrap();
    h.run_steps(3);
    // The grid cell of a page: the node labelled exactly "Page N" (the checkbox says "Select page N").
    let (a, b) = (h.get_by_label("Page 1").rect(), h.get_by_label("Page 3").rect());
    // The gesture reads the OS the context reports: Option on macOS, Ctrl elsewhere.
    let copy = if h.ctx.os() == egui::os::OperatingSystem::Mac { Modifiers::ALT } else { crate::support::input::command_key(&h) };
    drag_between(&mut h, a.center(), egui::pos2(b.right() - 4.0, b.center().y), 8, copy, Button::Primary);
    h.run_steps(3);
    assert_eq!(pages(&h), 4, "the drag copied the page instead of moving it");
    assert_eq!(selected_pages(&h), [4]);
    assert_eq!(page_texts(h.state()), ["Page 1", "Page 2", "Page 3", "Page 1"], "the copy landed at the drop gap, after page 3");
}

#[test]
fn the_organize_overview_selects_and_rotates_pages() {
    let mut h = harness();
    h.set_option("tool", "organize").unwrap();
    assert!(h.state().views[0].organize);
    h.run_steps(3);
    for label in ["Select 1", "Select 3"] {
        click_label(&mut h, label);
    }
    let page = h.get_by_label("Page 1").rect().center();
    move_to(&mut h, page);
    click_label(&mut h, "Rotate page 1 clockwise");
    assert_eq!(selected_pages(&h), [1, 3]);
    let app = h.state();
    let rotations: Vec<_> = app.session.get(app.views[0].id).unwrap().info.pages.iter().map(|p| p.rotation).collect();
    assert_eq!(rotations, [90, 0, 0, 0, 0]);
}

#[test]
fn the_saved_signature_can_be_changed_and_removed() {
    let mut h = harness();
    h.state_mut().signature = Some(craft::review::SavedSignature::Typed("Ada Lovelace".into()));
    run_command(&mut h, "sign.fill.signature.change");
    h.run_steps(1);
    // The pad opens on the saved text: its text field shows it.
    let field = h.query_all_by_role(Role::TextInput).find(|n| n.value().as_deref() == Some("Ada Lovelace")).expect("the signature text field").rect();
    click_rect(&mut h, field);
    press_command(&mut h, Key::A, Modifiers::NONE);
    type_text(&mut h, "Grace Hopper");
    click_label(&mut h, "Apply");
    assert_eq!(h.state().signature, Some(craft::review::SavedSignature::Typed("Grace Hopper".into())));
    assert_eq!(h.state().quick_tool, QuickTool::Fill(FillTool::Signature));
    run_command(&mut h, "sign.fill.signature.remove");
    assert_eq!(h.state().signature, None);
    h.state_mut().initials = Some(craft::review::SavedSignature::Typed("GH".into()));
    run_command(&mut h, "sign.fill.initials.remove");
    assert_eq!(h.state().initials, None);
}

#[test]
fn drawing_a_comment_by_drag_and_its_context_menu() {
    let mut h = harness();
    run_command(&mut h, "comment.square");
    assert_eq!(h.state().quick_tool, QuickTool::Comment(CommentTool::Rectangle));
    let r = h.state().views[0].visible_page_rects()[0].1;
    let (a, b) = (r.min + r.size() * egui::vec2(0.2, 0.2), r.min + r.size() * egui::vec2(0.5, 0.4));
    drag_between(&mut h, a, b, 8, Modifiers::NONE, Button::Primary);
    h.run_steps(2);
    assert_eq!(h.state().views[0].session.comments.primary(), Some((0, 0)), "the new comment is selected");
    assert!(dirty(&h));
    // A right-click on it offers the comment menu.
    click_at(&mut h, a.lerp(b, 0.5), Button::Secondary);
    assert!(count_labelled(&h, "Set status") >= 1, "the comment menu offers Set status");
}

#[test]
fn format_text_controls_have_accessible_labels() {
    let mut h = harness();
    // Open Add Text so the Format text panel is visible.
    run_command(&mut h, "edit.text");
    h.run_steps(1);
    assert!(count_with_role(&h, Role::ComboBox, "Font") >= 1, "the font has an accessible label");
    assert!(count_labelled(&h, "Font size") >= 1, "the size has an accessible label");
    assert!(count_with_role(&h, Role::ComboBox, "Line spacing") >= 1, "the line spacing has an accessible label");
    assert!(count_with_role(&h, Role::SpinButton, "Horizontal scale") >= 1, "the horizontal scale has an accessible label");
    assert!(count_with_role(&h, Role::SpinButton, "Character spacing") >= 1, "the character spacing has an accessible label");
}

/// Format text's size field keeps room for its value in the Tools pane at its default width, beside the colour well, the list
/// buttons and the alignment menu (the field was 38 points, "tT" with no readable value, at production's 272).
#[test]
fn format_text_size_field_keeps_room_for_its_value() {
    let mut h = harness();
    run_command(&mut h, "edit.text");
    h.run_steps(4);
    let size = off_ribbon(&h, h.query_all_by_label_contains("Font size")).rect();
    assert!(size.width() >= 64.0, "the size field is {} wide: {size:?}", size.width());
    let align = h.get_by_label_contains("Alignment").rect();
    // The pane is at the right of the window, which is 1400 points wide, with a margin of 20.
    assert!(align.min.x >= 1112.0 && align.max.x <= 1380.0, "the alignment menu stays inside the pane: {align:?}");
}
