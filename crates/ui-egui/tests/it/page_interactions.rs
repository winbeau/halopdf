//! Tools and panels driven the way a user drives them: typing into fields, dragging on the page, and the
//! labels a screen reader reads.

use crate::support::AppHarness as _;
use crate::support::apps::{harness, harness_pages};
use crate::support::drive::{App, click_label, click_rect, count_labelled, count_with_role, dirty, page_texts, pages, run_command, search_text};
use crate::support::input::{Button, click_at, drag_between, move_to, press_command, type_text};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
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
    halopdf_ui::testing::windows::set_os(&h.ctx, halopdf_host::target::Os::current());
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
    h.state_mut().signature = Some(halopdf_review::SavedSignature::Typed("Ada Lovelace".into()));
    run_command(&mut h, "sign.fill.signature.change");
    h.run_steps(1);
    // The pad opens on the saved text: its text field shows it.
    let field = h.query_all_by_role(Role::TextInput).find(|n| n.value().as_deref() == Some("Ada Lovelace")).expect("the signature text field").rect();
    click_rect(&mut h, field);
    press_command(&mut h, Key::A, Modifiers::NONE);
    type_text(&mut h, "Grace Hopper");
    click_label(&mut h, "Apply");
    assert_eq!(h.state().signature, Some(halopdf_review::SavedSignature::Typed("Grace Hopper".into())));
    assert_eq!(h.state().quick_tool, QuickTool::Fill(FillTool::Signature));
    run_command(&mut h, "sign.fill.signature.remove");
    assert_eq!(h.state().signature, None);
    h.state_mut().initials = Some(halopdf_review::SavedSignature::Typed("GH".into()));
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
    // Text open for typing: the ribbon has the font and the size, the pane the spacing.
    run_command(&mut h, "edit.edit_text");
    crate::support::open_tools(h.state_mut());
    h.run_steps(2);
    h.run_steps(2);
    let r = h.state().views[0].page_screen_rect(0).expect("on screen");
    let text = egui::pos2(r.left() + 40.0 / 200.0 * r.width(), r.top() + (300.0 - 158.0) / 300.0 * r.height());
    click_at(&mut h, text, Button::Primary);
    h.run_steps(3);
    assert!(h.state().views[0].session.line_editor.is_some(), "the paragraph opens for typing");
    for name in ["Font", "Font size", "Line spacing", "Paragraph spacing", "Character spacing"] {
        crate::support::in_ribbon(&h, name);
    }
    for name in ["Line spacing", "Paragraph spacing", "Horizontal scale", "Character spacing"] {
        assert!(count_with_role(&h, Role::SpinButton, name) >= 1, "{name} has an accessible label");
    }
}

/// The fields of the Edit a PDF pane keep room for their values and stay inside the pane, at its default width and as narrow
/// as its edge can be dragged. (The size field the pane had was 38 points at production's 272, with no readable value.)
#[test]
fn the_fields_of_the_edit_pane_keep_room_for_their_values_at_every_width() {
    let mut h = harness();
    run_command(&mut h, "edit.edit_text");
    crate::support::open_tools(h.state_mut());
    h.run_steps(2);
    h.run_steps(2);
    let r = h.state().views[0].page_screen_rect(0).expect("on screen");
    let text = egui::pos2(r.left() + 40.0 / 200.0 * r.width(), r.top() + (300.0 - 158.0) / 300.0 * r.height());
    click_at(&mut h, text, Button::Primary);
    h.run_steps(4);
    let names = ["Line spacing", "Paragraph spacing", "Horizontal scale", "Character spacing"];
    // The pane is what reaches from the splitter beside it to the right edge of the window.
    let window = h.ctx.content_rect().right();
    let edge = |h: &App| {
        let section = h.query_all_by_label("Spacing and scale").next().expect("the section shows").rect();
        let beside = h.query_all_by_role(Role::Splitter).map(|n| n.rect()).filter(|r| r.right() < section.left() && r.height() > 300.0);
        (section, beside.max_by(|a, b| a.left().total_cmp(&b.left())).expect("a splitter beside the pane").center())
    };
    let mut widths = Vec::new();
    for narrow in [false, true] {
        let (_, at) = edge(&h);
        if narrow {
            drag_between(&mut h, at, egui::pos2(window - 20.0, at.y), 8, Modifiers::NONE, Button::Primary);
            h.run_steps(6);
        }
        let (section, at) = edge(&h);
        let pane = egui::Rect::from_x_y_ranges(at.x..=window, section.top() - 2.0..=860.0);
        widths.push(pane.width());
        let fields = names.map(|name| h.get_by_role_and_label(Role::SpinButton, name).rect());
        for (name, field) in names.iter().zip(&fields) {
            assert!(field.width() >= 48.0 && field.height() >= 20.0, "{name} is {field:?} in a pane of {}", pane.width());
        }
        // One below another, each with its name, and none over the next one or its name.
        for (at, pair) in fields.windows(2).enumerate() {
            let next = names[at + 1];
            let named = |n: &egui_kittest::kittest::AccessKitNode<'_>| n.role() == Role::Label && n.label().is_some_and(|l| l.contains(next));
            let label = h.query_all_by(named).filter(|n| n.rect().left() > pane.left());
            let label = label.map(|n| n.rect()).find(|r| r.top() >= section.top()).unwrap_or(pair[1]);
            assert!(pair[0].bottom() <= pair[1].top() + 0.5, "{} is over {next}: {pair:?}", names[at]);
            assert!(!pair[0].shrink(1.0).intersects(label), "{} is over the name {next}: {:?} {label:?}", names[at], pair[0]);
        }
        // Nothing of the pane is cut off by its edge.
        let over: Vec<_> = h
            .query_all_by(|n| n.label().is_some() && n.role() != Role::Splitter)
            .filter(|n| pane.shrink(1.0).contains(n.rect().left_center()) && n.rect().height() < 200.0 && n.rect().right() > pane.right() + 0.5)
            .map(|n| (n.accesskit_node().label(), n.rect()))
            .collect();
        assert!(over.is_empty(), "past the edge of a pane {pane:?}: {over:?}");
    }
    assert!(widths[1] < widths[0], "the pane got narrower: {widths:?}");
}
