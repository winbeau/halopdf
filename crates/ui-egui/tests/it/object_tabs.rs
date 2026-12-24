//! The tab that comes with a selected picture, shape, comment or form field.

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable};
use halopdf_engine::{Edit, NewAnnotation, Session, Shape, export};
use halopdf_ui_egui::comments::CommentTool;
use halopdf_ui_egui::{HaloPdfApp, QuickTool};

use crate::support::AppHarness as _;
use crate::support::apps::new_app;
use crate::support::fixtures::numbered_pages;
use crate::support::ribbon_tab;

type App = Harness<'static, HaloPdfApp>;

fn harness(bytes: Vec<u8>) -> App {
    let mut h = Harness::builder().with_size(egui::vec2(1600.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "report.pdf", None, bytes).unwrap();
        app
    });
    h.run_steps(4);
    h
}

/// The names of the ribbon's tabs, from the start.
fn tabs(h: &App) -> Vec<String> {
    let strip = h.get_by_role_and_label(Role::TabList, "Tools").rect();
    let mut found: Vec<(f32, String)> = h
        .query_all_by_role(Role::Tab)
        .filter(|tab| strip.contains_rect(tab.rect()))
        .filter_map(|tab| Some((tab.rect().left(), tab.accesskit_node().label()?)))
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, name)| name).collect()
}

fn in_front(h: &App, tab: &str) -> bool {
    ribbon_tab(h, tab).accesskit_node().is_selected() == Some(true)
}

/// The button of the ribbon called `name`.
fn button<'h>(h: &'h App, name: &str) -> egui_kittest::Node<'h> {
    let top = h.get_by_role_and_label(Role::TabList, "Tools").rect().bottom();
    let wanted = name.to_owned();
    h.query_all_by(move |n| n.role() == Role::Button && n.label().as_deref() == Some(wanted.as_str()))
        .find(|n| (top..top + 76.0).contains(&n.rect().center().y))
        .unwrap_or_else(|| panic!("the ribbon has no button {name:?}"))
}

fn press(h: &mut App, name: &str) {
    button(h, name).click();
    h.run_steps(4);
}

fn row(h: &mut App, name: &str) {
    let rows = [Role::MenuItem, Role::MenuItemRadio];
    h.query_all_by(|n| rows.contains(&n.role()) && n.label().as_deref() == Some(name)).last().unwrap_or_else(|| panic!("no row {name:?}")).click();
    h.run_steps(4);
}

fn apply(h: &mut App, edit: Edit) {
    let ctx = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx, edit));
    h.run_steps(4);
}

fn undo_depth(h: &App) -> usize {
    h.state().session.docs()[0].undo_depth()
}

/// A page with a picture in its middle.
fn with_picture() -> App {
    let rgba: Vec<u8> = (0..40 * 20).flat_map(|at| if at % 40 < 20 { [200, 30, 30, 255] } else { [30, 30, 200, 255] }).collect();
    let png = export::encode_png(40, 20, &rgba).unwrap();
    let mut s = Session::new();
    let id = s.open("report.pdf", None, numbered_pages(2).into(), None).unwrap();
    s.apply(id, Edit::AddImage { page: 0, rect: Some([60.0, 100.0, 140.0, 140.0]), name: "picture.png".into(), bytes: std::sync::Arc::new(png) })
        .unwrap();
    harness(s.save_bytes(id).unwrap().to_vec())
}

fn click_page(h: &mut App, x: f32, y: f32) {
    let page = h.state().views[0].page_screen_rect(0).unwrap();
    let size = h.state().session.docs()[0].info.pages[0].width;
    let scale = page.width() / size;
    let at = egui::pos2(page.left() + x * scale, page.top() + y * scale);
    h.hover_at(at);
    h.run_steps(2);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.run_steps(2);
    }
    h.run_steps(2);
}

const ALWAYS: [&str; 8] = ["Home", "Insert", "Draw", "Layout", "Forms & Sign", "Review", "Convert", "View"];

/// Selecting a picture adds its tab without going there; it changes the picture, and goes when the selection does.
#[test]
fn a_selected_picture_brings_its_tab_and_takes_it_along() {
    let mut h = with_picture();
    assert_eq!(tabs(&h), ALWAYS);
    ribbon_tab(&h, "Layout").click();
    h.run_steps(3);
    h.execute("edit.edit_text");
    h.state_mut().views[0].view.fit = halopdf_ui_egui::canvas::Fit::Page;
    h.run_steps(4);
    // The page is 200 x 300 points; the picture's middle is 180 down.
    click_page(&mut h, 100.0, 180.0);
    assert!(h.state().views[0].session.image_selection.is_some(), "the picture is selected");
    assert_eq!(tabs(&h).last().map(String::as_str), Some("Picture Format"));
    assert!(in_front(&h, "Layout"), "the tab in front stays");

    ribbon_tab(&h, "Picture Format").click();
    h.run_steps(4);
    let (depth, before) = (undo_depth(&h), h.state().session.docs()[0].page_images(0)[0].matrix);
    press(&mut h, "Rotate right");
    assert_eq!(undo_depth(&h), depth + 1);
    assert_ne!(h.state().session.docs()[0].page_images(0)[0].matrix, before);
    assert!(button(&h, "Remove crop").accesskit_node().is_disabled(), "nothing is cropped");
    press(&mut h, "Crop");
    assert!(h.state().views[0].session.image_selection.as_ref().is_some_and(|s| s.crop.is_some()), "the crop's handles are out");

    h.state_mut().views[0].session.image_selection = None;
    h.run_steps(3);
    assert_eq!(tabs(&h), ALWAYS);
    assert!(in_front(&h, "Layout"), "back to the tab before");
}

/// A shape just drawn has its tab in front at once; one selected later does not.
#[test]
fn a_shape_just_inserted_has_its_tab_in_front() {
    let mut h = harness(numbered_pages(2));
    ribbon_tab(&h, "Draw").click();
    h.run_steps(3);
    let style = h.state().comment_prefs.style(CommentTool::Rectangle);
    let shape = Shape::Rectangle { rect: [40.0, 100.0, 120.0, 160.0] };
    apply(&mut h, Edit::AddAnnotation(NewAnnotation { page: 0, shape, style, contents: String::new(), author: "A".into() }));
    assert_eq!(h.state().views[0].session.comments.primary(), Some((0, 0)));
    assert!(in_front(&h, "Shape Format"));

    let look = |h: &App| h.state().session.docs()[0].comment_props(0, 0).unwrap();
    press(&mut h, "Line thickness");
    row(&mut h, "4 pt");
    assert_eq!(look(&h).width, Some(4.0));
    press(&mut h, "Opacity");
    row(&mut h, "40%");
    assert!((look(&h).opacity - 0.4).abs() < 0.01);
    let depth = undo_depth(&h);
    h.query_all_by(|n| n.role() == Role::RadioButton && n.label().as_deref() == Some("Orange")).next().expect("the colours show").click();
    h.run_steps(4);
    assert!(look(&h).color.is_some_and(|[r, g, b]| r > 0.9 && g > 0.4 && g < 0.6 && b < 0.1), "{:?}", look(&h).color);
    assert_eq!(undo_depth(&h), depth + 1);

    h.state_mut().views[0].session.comments.clear_selection();
    h.run_steps(3);
    assert!(in_front(&h, "Draw") && tabs(&h) == ALWAYS);
    h.state_mut().views[0].session.comments.select_only((0, 0));
    h.run_steps(3);
    assert!(in_front(&h, "Draw"), "selected, not inserted");
    assert_eq!(tabs(&h).last().map(String::as_str), Some("Shape Format"));

    ribbon_tab(&h, "Shape Format").click();
    h.run_steps(3);
    press(&mut h, "Delete");
    assert!(h.state().session.docs()[0].info.annotations.is_empty());
    assert_eq!(tabs(&h), ALWAYS);
}

/// Marks on text come one after another: the tab they are taken from stays.
#[test]
fn a_highlight_leaves_the_tab_in_front() {
    let mut h = harness(numbered_pages(2));
    let style = h.state().comment_prefs.style(CommentTool::Highlight);
    let quads = vec![[20.0, 160.0, 90.0, 160.0, 20.0, 140.0, 90.0, 140.0]];
    let shape = Shape::TextMarkup { kind: halopdf_engine::Markup::Highlight, quads };
    apply(&mut h, Edit::AddAnnotation(NewAnnotation { page: 0, shape, style, contents: String::new(), author: "A".into() }));
    assert!(in_front(&h, "Home"));
    assert_eq!(tabs(&h).last().map(String::as_str), Some("Comment Format"));
}

/// What fills in a form comes one after another as well: the tab with the marks stays.
#[test]
fn a_mark_of_fill_and_sign_leaves_the_tab_in_front() {
    let mut h = harness(numbered_pages(2));
    ribbon_tab(&h, "Forms & Sign").click();
    h.run_steps(3);
    press(&mut h, "Checkmark");
    h.state_mut().views[0].view.fit = halopdf_ui_egui::canvas::Fit::Page;
    h.run_steps(4);
    for (count, y) in [(1, 60.0), (2, 90.0)] {
        click_page(&mut h, 100.0, y);
        assert_eq!(h.state().session.docs()[0].info.annotations.len(), count, "a check mark is on the page");
        assert!(in_front(&h, "Forms & Sign"));
    }
}

/// The fields of a form being prepared: one has its properties, several can be lined up.
#[test]
fn selected_fields_are_lined_up_from_their_tab() {
    let mut h = harness(include_bytes!("../data/form.pdf").to_vec());
    h.execute("form.prepare");
    h.run_steps(4);
    let names: Vec<String> = h.state().session.docs()[0].form.iter().filter(|f| f.widgets.len() == 1).map(|f| f.name.clone()).collect();
    assert!(names.len() > 1, "{names:?}");
    h.state_mut().views[0].session.prepare.selected = Some((names[0].clone(), 0));
    h.run_steps(4);
    assert_eq!(tabs(&h).last().map(String::as_str), Some("Field Format"));
    ribbon_tab(&h, "Field Format").click();
    h.run_steps(4);
    assert!(button(&h, "Align").accesskit_node().is_disabled(), "one field has nothing to line up with");
    h.state_mut().views[0].session.prepare.also = vec![(names[1].clone(), 0)];
    h.run_steps(4);
    let left = |h: &App, name: &str| h.state().session.docs()[0].form.iter().find(|f| f.name == name).unwrap().widgets[0].rect[0];
    press(&mut h, "Same size");
    row(&mut h, "Both");
    press(&mut h, "Align");
    row(&mut h, "Left");
    assert!((left(&h, &names[0]) - left(&h, &names[1])).abs() < 0.01);
    press(&mut h, "Properties");
    assert!(crate::support::dialog_open(&h), "the field's properties open");
}

/// Next and Previous go through the comments in reading order, round to the other end, and bring each into view.
#[test]
fn next_and_previous_go_through_the_comments() {
    let mut h = harness(numbered_pages(6));
    let note = |page: usize, y: f64| {
        let shape = Shape::Note { at: [50.0, y], icon: halopdf_engine::NoteIcon::Comment };
        Edit::AddAnnotation(NewAnnotation { page, shape, style: Default::default(), contents: format!("{page} at {y}"), author: "A".into() })
    };
    // Added out of order.
    for edit in [note(4, 200.0), note(1, 80.0), note(1, 250.0)] {
        apply(&mut h, edit);
    }
    h.state_mut().views[0].session.comments.clear_selection();
    h.state_mut().quick_tool = QuickTool::Select;
    ribbon_tab(&h, "Review").click();
    h.run_steps(3);
    let selected = |h: &App| {
        let key = h.state().views[0].session.comments.primary().expect("a comment is selected");
        let doc = &h.state().session.docs()[0];
        doc.info.annotations.iter().find(|a| (a.page, a.index) == key).unwrap().contents.clone().unwrap()
    };
    for wanted in ["1 at 250", "1 at 80", "4 at 200", "1 at 250"] {
        press(&mut h, "Next comment");
        assert_eq!(selected(&h), wanted);
        assert_eq!(h.state().views[0].current().to_string(), wanted[..1], "its page shows");
    }
    press(&mut h, "Previous comment");
    assert_eq!(selected(&h), "4 at 200");
}

/// A mark for redaction is no comment to format, and Apply stays in sight.
#[test]
fn a_mark_for_redaction_brings_no_tab() {
    let mut h = harness(numbered_pages(1));
    h.set_option("ribbon-tab", "review").unwrap();
    assert!(h.execute("redact.mark"));
    h.run_steps(3);
    let page = h.state().views[0].page_screen_rect(0).expect("on screen");
    let (from, to) = (page.min + page.size() * 0.2, page.min + page.size() * 0.4);
    crate::support::input::drag_between(&mut h, from, to, 6, Default::default(), crate::support::input::Button::Primary);
    h.run_steps(4);
    assert_eq!(h.state().session.get(h.state().views[0].id).unwrap().redaction_marks(), 1);
    assert_eq!(h.state().views[0].session.comments.primary(), Some((0, 0)), "it is selected");
    assert!(in_front(&h, "Review") && !tabs(&h).iter().any(|tab| tab.ends_with("Format")), "{:?}", tabs(&h));
    assert!(!button(&h, "Apply").accesskit_node().is_disabled());
}
