//! What is done every day takes no more steps than in Word: what is typed goes where it should without a click first, and
//! what is asked for shows where the user is looking.

use egui::accesskit::Role;
use egui::{Key, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use halopdf_host::{Picked, ScriptedFiles};
use halopdf_ui_egui::comments::CommentTool;
use halopdf_ui_egui::{HaloPdfApp, QuickTool, RightPanel};

use crate::support::apps::{app_with_files, new_app};
use crate::support::fixtures::{numbered_pages, pdf_of, pdf_pages};
use crate::support::input::{press_key, type_text};
use crate::support::{AppHarness as _, in_ribbon, right, settle, wait_until};

type App = Harness<'static, HaloPdfApp>;

fn harness_of(bytes: Vec<u8>, files: Option<ScriptedFiles>) -> App {
    let files = files.map(std::sync::Arc::new);
    let mut h = Harness::builder().with_size(vec2(1400.0, 800.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = files.clone().map_or_else(new_app, app_with_files);
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "report.pdf", None, bytes.clone()).unwrap();
        app
    });
    h.run_steps(5);
    h
}

fn harness(bytes: Vec<u8>) -> App {
    harness_of(bytes, None)
}

/// The label of what has the keyboard.
fn focused(h: &App) -> Option<String> {
    h.query_all_by(|n| n.is_focused()).last().and_then(|n| n.accesskit_node().label())
}

#[test]
fn a_header_is_typed_as_soon_as_its_dialog_opens() {
    let mut h = harness(numbered_pages(2));
    assert!(h.execute("edit.header_footer"));
    h.run_steps(4);
    assert_eq!(focused(&h).as_deref(), Some("Center Header Text"));
    type_text(&mut h, "Report");
    assert_eq!(h.get_by(|n| n.label().as_deref() == Some("Center Header Text") && n.value().is_some()).value().as_deref(), Some("Report"));
    // The focus is given once: Tab goes on.
    press_key(&mut h, Key::Tab, egui::Modifiers::NONE);
    assert_eq!(focused(&h).as_deref(), Some("Right Header Text"));
}

/// The rows moved when the preview came, and the keyboard went to the Preview check box.
#[test]
fn a_watermark_is_typed_as_soon_as_its_dialog_opens() {
    let mut h = harness(numbered_pages(2));
    assert!(h.execute("edit.watermark"));
    settle(&mut h);
    type_text(&mut h, "Draft");
    let field = [Role::TextInput, Role::MultilineTextInput];
    assert_eq!(h.get_by(|n| n.label().as_deref() == Some("Text") && field.contains(&n.role())).value().as_deref(), Some("Draft"));
}

#[test]
fn tab_goes_from_the_password_to_its_repetition() {
    let mut h = harness(numbered_pages(1));
    assert!(h.execute("protect.password"));
    h.run_steps(4);
    assert_eq!(focused(&h).as_deref(), Some("Type Password"));
    type_text(&mut h, "Sesame-42");
    press_key(&mut h, Key::Tab, egui::Modifiers::NONE);
    assert_eq!(focused(&h).as_deref(), Some("Re-type Password"));
    type_text(&mut h, "Sesame-42");
    press_key(&mut h, Key::Enter, egui::Modifiers::NONE);
    h.run_steps(3);
    let app = h.state();
    assert!(app.session.get(app.views[0].id).unwrap().info.encrypted, "Enter protects");
}

/// Tab went through the buttons beside the query first.
#[test]
fn tab_goes_from_what_is_looked_for_to_what_replaces_it() {
    let mut h = harness(pdf_pages(1));
    settle(&mut h);
    assert!(h.execute("edit.replace"));
    h.run_steps(4);
    type_text(&mut h, "quick");
    press_key(&mut h, Key::Tab, egui::Modifiers::NONE);
    assert_eq!(focused(&h).as_deref(), Some("Replace with:"));
    type_text(&mut h, "slow");
    settle(&mut h);
    press_key(&mut h, Key::Enter, egui::Modifiers::NONE);
    settle(&mut h);
    let texts = crate::support::drive::page_texts(h.state());
    assert!(texts[0].contains("slow") && !texts[0].contains("quick"), "{texts:?}");
}

#[test]
fn a_new_comment_is_on_the_text_selected_before() {
    let mut h = harness(pdf_pages(1));
    settle(&mut h);
    h.state_mut().views[0].select_text(0, 4, 8);
    h.run_steps(2);
    assert!(h.execute("comment.note"));
    h.run_steps(3);
    assert_eq!(h.state().quick_tool, QuickTool::Select, "there is no page to click any more");
    type_text(&mut h, "Check this");
    press_key(&mut h, Key::Enter, egui::Modifiers { mac_cmd: true, command: true, ..Default::default() });
    let app = h.state();
    let doc = app.session.get(app.views[0].id).unwrap();
    let made: Vec<_> = doc.info.annotations.iter().filter(|a| a.is_comment()).map(|a| (a.subtype.as_str(), a.contents.as_deref())).collect();
    assert_eq!(made, [("Highlight", Some("Check this"))]);
    // With nothing selected it is the tool that leaves a note where the page is clicked.
    assert!(h.execute("comment.note"));
    assert_eq!(h.state().quick_tool, QuickTool::Comment(CommentTool::Note));
}

#[test]
fn going_to_a_comment_shows_what_it_says() {
    let mut h = harness(pdf_pages(1));
    settle(&mut h);
    for (from, to, text) in [(4, 8, "The first remark"), (10, 14, "The second remark")] {
        h.state_mut().views[0].select_text(0, from, to);
        h.run_steps(2);
        assert!(h.execute("comment.note"));
        h.run_steps(3);
        type_text(&mut h, text);
        press_key(&mut h, Key::Enter, egui::Modifiers { mac_cmd: true, command: true, ..Default::default() });
    }
    h.state_mut().views[0].session.comments.select_only((0, 1));
    h.set_option("panel", "none").unwrap();
    h.set_option("ribbon-tab", "review").unwrap();
    h.run_steps(3);
    assert_eq!(right(h.state()), None);
    in_ribbon(&h, "Next comment").click();
    h.run_steps(4);
    assert_eq!(right(h.state()), Some(RightPanel::Comments));
    assert_eq!(h.state().views[0].session.comments.primary(), Some((0, 0)));
    assert!(h.query_all_by(|n| [n.label(), n.value()].iter().flatten().any(|t| t.contains("The first remark"))).next().is_some());
}

/// The first picture of the page in view, on screen.
fn picture(h: &App) -> Rect {
    let app = h.state();
    let (view, doc) = (&app.views[0], app.session.get(app.views[0].id).unwrap());
    let page = view.current();
    let (on_screen, info) = (view.page_screen_rect(page).expect("on screen"), &doc.info.pages[page]);
    let [x0, y0, x1, y1] = doc.page_images(page).first().expect("a picture").rect;
    let at = |x: f64, y: f64| {
        let [x, y] = info.user_to_view_f64(x, y);
        on_screen.min + vec2(x as f32, y as f32) * (on_screen.width() / info.width)
    };
    Rect::from_two_pos(at(x0, y0), at(x1, y1))
}

/// A page larger than the window: the picture used to go to its middle, below the window's edge, and the page back to its
/// top.
#[test]
fn a_picture_comes_where_the_page_is_seen() {
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(80, 40, image::Rgb([200, 30, 30])).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let path = std::env::temp_dir().join(format!("halopdf-everyday-{}.png", std::process::id()));
    std::fs::write(&path, png.into_inner()).unwrap();
    let files = ScriptedFiles::new();
    for _ in 0..2 {
        files.queue(Picked::Paths(vec![path.clone()]));
    }
    let mut h = harness_of(numbered_pages(1), Some(files));
    h.set_option("zoom", "600").unwrap();
    h.run_steps(4);
    for lines in [0.0, -700.0] {
        let middle = h.state().views[0].viewport_rect().center();
        h.hover_at(middle);
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, lines),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Unknown,
        });
        h.run_steps(8);
        let before = h.state().views[0].page_screen_rect(0).unwrap();
        assert!(h.execute("edit.image"));
        wait_until(&mut h, "the picture", |app| app.session.get(app.views[0].id).is_some_and(|doc| !doc.page_images(0).is_empty()));
        h.run_steps(4);
        let (seen, now) = (picture(&h), h.state().views[0].viewport_rect());
        assert!(now.contains_rect(seen), "{seen:?} within {now:?}");
        let after = h.state().views[0].page_screen_rect(0).unwrap();
        assert!((before.top() - after.top()).abs() < 2.0, "the page stays: {before:?}, {after:?}");
        assert!(h.execute("edit.undo"));
        h.run_steps(4);
    }
    std::fs::remove_file(path).unwrap();
}

/// A document with `count` fields, attached files and layers each.
fn full_document(count: usize) -> Vec<u8> {
    let refs = |from: usize| (0..count).map(|i| format!("{} 0 R", from + i)).collect::<Vec<_>>().join(" ");
    let (fields, files, layers, stream) = (4, 4 + count, 4 + 2 * count, 4 + 3 * count);
    let names: String = (0..count).map(|i| format!("(f{i:03}) {} 0 R ", files + i)).collect();
    let mut objects: Vec<Vec<u8>> = vec![
        format!(
            "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [{}] >> /Names << /EmbeddedFiles << /Names [{names}] >> >> /OCProperties << /OCGs [{}] /D << /Order [{}] >> >> >>",
            refs(fields),
            refs(layers),
            refs(layers)
        )
        .into_bytes(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 400 300] >>".to_vec(),
        format!("<< /Type /Page /Parent 2 0 R /Annots [{}] >>", refs(fields)).into_bytes(),
    ];
    objects.extend((1..=count).map(|i| {
        let y = i * 4;
        format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T (Field {i}) /Rect [10 {y} 90 {}] /P 3 0 R /F 4 >>", y + 3).into_bytes()
    }));
    objects.extend((1..=count).map(|i| format!("<< /Type /Filespec /F (File {i}.txt) /UF (File {i}.txt) /EF << /F {stream} 0 R >> >>").into_bytes()));
    objects.extend((1..=count).map(|i| format!("<< /Type /OCG /Name (Layer {i}) >>").into_bytes()));
    objects.push(b"<< /Type /EmbeddedFile /Length 2 >>\nstream\nhi\nendstream".to_vec());
    pdf_of(&objects)
}

/// The lists were as high as their rows in a pane that doesn't scroll, so the rows below its edge were out of reach.
#[test]
fn the_last_row_of_a_long_pane_can_be_reached() {
    let mut h = harness(full_document(60));
    for (pane, last) in [("fields", "Field 60"), ("attachments", "File 60.txt"), ("layers", "Layer 60")] {
        h.set_option("panel", pane).unwrap();
        h.run_steps(4);
        let list = h.query_all_by(|n| matches!(n.role(), Role::ListBox | Role::Tree | Role::List)).next().map(|n| n.rect());
        let list = list.unwrap_or_else(|| panic!("{pane}: a list"));
        let window = h.ctx.content_rect();
        assert!(window.contains_rect(list), "{pane}: the list is within the window: {list:?}");
        for _ in 0..40 {
            crate::support::drive::wheel_over(&mut h, list, -400.0);
        }
        let row = h.query_all_by(|n| n.label().is_some_and(|label| label.starts_with(last))).next().map(|n| n.rect());
        assert!(row.is_some_and(|row| list.expand(1.0).contains_rect(row)), "{pane}: {last} at {row:?} in {list:?}");
    }
}
