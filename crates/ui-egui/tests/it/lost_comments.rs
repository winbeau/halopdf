//! Comments by the keyboard and by a double click, a long pop-up, the hover of marks side by side, and the kept tool in
//! settings files.

use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use halopdf_engine::{Edit, NewAnnotation, NoteIcon, Shape, Style};
use halopdf_render::Annotation;
use halopdf_settings::{Location, OpenOptions, SettingsStore};
use halopdf_ui_egui::settings::HaloPdfSettings;
use halopdf_ui_egui::{HaloPdfApp, QuickTool};

use crate::support::AppHarness as _;
use crate::support::fixtures::{pdf_of, stream};

type App = Harness<'static, HaloPdfApp>;

/// Three pages of 300 x 200 pt, each reading "The quick brown fox"; the annotation dictionaries `annots` are on the first.
fn text_pages(annots: &[&str]) -> Vec<u8> {
    let refs: Vec<String> = (0..annots.len()).map(|i| format!("{} 0 R", 8 + i)).collect();
    let page = |annots: &str| format!("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 3 0 R >> >> {annots} >>").into_bytes();
    let mut objs = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [5 0 R 6 0 R 7 0 R] /Count 3 /MediaBox [0 0 300 200] >>".to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
        stream("", b"BT /F1 14 Tf 20 150 Td (The quick brown fox) Tj ET"),
        page(&format!("/Annots [{}]", refs.join(" "))),
        page(""),
        page(""),
    ];
    objs.extend(annots.iter().map(|annot| annot.as_bytes().to_vec()));
    pdf_of(&objs)
}

/// `bytes` open at 150 %, frames a sixtieth of a second apart, so that two clicks count as a double one.
fn harness(bytes: Vec<u8>, setup: impl FnOnce(&mut HaloPdfApp, &egui::Context) + 'static) -> App {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 1000.0)).with_step_dt(1.0 / 60.0).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let ctx = egui::Context::default();
        let mut app = crate::support::apps::new_app();
        app.set_option(&ctx, "language", "en").unwrap();
        app.open_bytes(&ctx, "text.pdf", None, bytes).expect("opens");
        for (key, value) in [("left", "closed"), ("author", "Tester"), ("zoom", "150")] {
            app.set_option(&ctx, key, value).unwrap();
        }
        setup(&mut app, &ctx);
        app
    });
    h.run_steps(4);
    crate::support::settle(&mut h);
    crate::support::wait_until(&mut h, "the page's text", |app| app.views[0].has_page_text(0));
    h
}

fn note(app: &mut HaloPdfApp, ctx: &egui::Context, text: &str) {
    note_at(app, ctx, text, [250.0, 180.0]);
}

/// A note whose icon has its upper left corner at `at`, in PDF points.
fn note_at(app: &mut HaloPdfApp, ctx: &egui::Context, text: &str, at: [f64; 2]) {
    let shape = Shape::Note { at, icon: NoteIcon::Comment };
    let style = Style::default_for(&shape);
    assert!(app.apply_edit(ctx, Edit::AddAnnotation(NewAnnotation { page: 0, shape, style, contents: text.into(), author: "Tester".into() })));
}

fn comments(h: &App) -> Vec<Annotation> {
    let app = h.state();
    app.session.get(app.views[0].id).unwrap().info.annotations.to_vec()
}

fn contents(h: &App) -> Vec<String> {
    comments(h).iter().map(|a| a.contents.clone().unwrap_or_default()).collect()
}

/// A point of page 1 in PDF points, on screen.
fn at(h: &App, x: f32, y: f32) -> Pos2 {
    let r = h.state().views[0].page_screen_rect(0).expect("page 1 on screen");
    pos2(r.left() + x / 300.0 * r.width(), r.top() + (200.0 - y) / 200.0 * r.height())
}

fn button(h: &mut App, pos: Pos2, pressed: bool) {
    h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
    h.run_steps(1);
}

fn click(h: &mut App, pos: Pos2) {
    // Past the time in which it would count with a click before.
    h.run_steps(40);
    h.hover_at(pos);
    h.run_steps(1);
    button(h, pos, true);
    button(h, pos, false);
    h.run_steps(3);
}

fn double_click(h: &mut App, pos: Pos2) {
    h.run_steps(40);
    h.hover_at(pos);
    h.run_steps(1);
    for pressed in [true, false, true, false] {
        button(h, pos, pressed);
    }
    h.run_steps(4);
}

fn type_text(h: &mut App, text: &str) {
    h.event(Event::Text(text.into()));
    h.run_steps(2);
}

/// A text field by its placeholder.
fn field<'h>(h: &'h App, placeholder: &str) -> egui_kittest::Node<'h> {
    let wanted = placeholder.to_owned();
    h.query_all_by(move |n| n.placeholder() == Some(wanted.as_str())).next().unwrap_or_else(|| panic!("no field {placeholder:?}"))
}

/// The text of the note open for typing in the Comments panel.
fn editing(h: &App) -> Option<String> {
    h.state().views[0].session.comments.panel.editing.as_ref().map(|(_, _, text)| text.clone())
}

/// With text in the note being placed and in a card's reply, Ctrl+Enter posts the one that has the keyboard and leaves
/// the other as it is.
#[test]
fn the_comment_composer_shortcut_only_posts_the_focused_editor() {
    for reply_focused in [false, true] {
        let mut h = harness(text_pages(&[]), |app, ctx| {
            note(app, ctx, "First");
            app.set_option(ctx, "panel", "comments").unwrap();
        });
        h.set_option("quick", "note").unwrap();
        h.run_steps(2);
        let place = at(&h, 60.0, 60.0);
        click(&mut h, place);
        assert!(h.state().views[0].session.comments.composer.is_some(), "the new note's box is open");
        type_text(&mut h, "A note");
        h.state_mut().views[0].session.comments.select_only((0, 0));
        h.run_steps(4);
        field(&h, "Add a reply").click();
        h.run_steps(3);
        type_text(&mut h, "A reply");
        if !reply_focused {
            h.query_all_by_value("A note").next().expect("the note's box").click();
            h.run_steps(3);
        }
        h.key_press_modifiers(Modifiers::CTRL, Key::Enter);
        h.run_steps(4);
        let posted = if reply_focused { "A reply" } else { "A note" };
        assert_eq!(contents(&h), ["First", posted], "only the one with the keyboard");
        if reply_focused {
            let kept = h.state().views[0].session.comments.composer.as_ref().map(|c| c.text.clone());
            assert_eq!(kept.as_deref(), Some("A note"), "the note is still being written");
        } else {
            h.state_mut().views[0].session.comments.select_only((0, 0));
            h.run_steps(4);
            let reply = h.query_all_by_role_and_label(Role::TextInput, "Add a reply").next().and_then(|n| n.value());
            assert_eq!(reply.as_deref(), Some("A reply"), "the reply is still being written");
        }
    }
}

/// A reply begun under a comment stays with it while another one is looked at, and is not posted to that one.
#[test]
fn a_reply_begun_stays_with_its_comment() {
    let mut h = harness(text_pages(&[]), |app, ctx| {
        note_at(app, ctx, "First", [250.0, 180.0]);
        note_at(app, ctx, "Second", [250.0, 80.0]);
        app.set_option(ctx, "panel", "comments").unwrap();
    });
    let reply = |h: &App| h.query_all_by_role_and_label(Role::TextInput, "Add a reply").next().expect("the reply box").value().unwrap_or_default();
    // A click on the comment's icon on the page.
    let pick = |h: &mut App, index: usize| {
        let icon = at(h, 258.0, [172.0, 72.0][index]);
        click(h, icon);
        let picked = h.state().views[0].session.comments.primary();
        let text = comments(h).into_iter().find(|a| Some((a.page, a.index)) == picked).and_then(|a| a.contents);
        assert_eq!(text.as_deref(), Some(["First", "Second"][index]));
    };
    pick(&mut h, 0);
    field(&h, "Add a reply").click();
    h.run_steps(3);
    type_text(&mut h, "For the first");
    pick(&mut h, 1);
    assert_eq!(reply(&h), "", "nothing was typed under the second");
    // Picked in the list, not on the page.
    let card = h.query_all_by(|n| n.label().is_some_and(|l| l.contains("First")) || n.value().is_some_and(|v| v.contains("First")));
    let card = card.map(|n| n.rect()).min_by(|a, b| a.area().total_cmp(&b.area())).expect("the first card").center();
    click(&mut h, card);
    assert_eq!(reply(&h), "For the first");
    pick(&mut h, 1);
    pick(&mut h, 0);
    h.query_all_by_value("For the first").next().expect("the reply").click();
    h.run_steps(3);
    h.key_press_modifiers(Modifiers::CTRL, Key::Enter);
    h.run_steps(4);
    let posted: Vec<_> = comments(&h).iter().filter(|a| a.is_reply()).map(|a| (a.parent, a.contents.clone())).collect();
    assert_eq!(posted, [(Some((0, 0)), Some("For the first".to_owned()))]);
    pick(&mut h, 1);
    pick(&mut h, 0);
    assert_eq!(reply(&h), "", "posted, it does not come back");
}

/// The note of a new highlight: Shift+Enter begins another line and Ctrl+Enter saves it.
#[test]
fn ctrl_enter_posts_a_highlight_comment_and_shift_enter_adds_a_line() {
    let mut h = harness(text_pages(&[]), |app, ctx| {
        app.set_option(ctx, "panel", "comments").unwrap();
        app.set_option(ctx, "quick", "highlight").unwrap();
    });
    let (from, to) = {
        let view = &h.state().views[0];
        (view.glyph_screen_pos(0, 4).unwrap(), view.glyph_screen_pos(0, 14).unwrap())
    };
    h.hover_at(from);
    h.run_steps(1);
    button(&mut h, from, true);
    for k in 1..=4 {
        h.hover_at(from + (to - from) * (k as f32 / 4.0));
        h.run_steps(1);
    }
    button(&mut h, to, false);
    h.run_steps(6);
    assert_eq!(editing(&h), Some(String::new()), "its note is open for typing");
    type_text(&mut h, "one");
    h.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
    h.run_steps(2);
    type_text(&mut h, "two");
    assert_eq!(editing(&h).as_deref(), Some("one\ntwo"), "Shift+Enter posts nothing");
    assert_eq!(contents(&h), [""]);
    h.key_press_modifiers(Modifiers::CTRL, Key::Enter);
    h.run_steps(4);
    assert_eq!(contents(&h), ["one\ntwo"]);
    assert_eq!(editing(&h), None, "the editor is closed");
}

/// A double click on the text of a card in the Comments panel opens it for typing where it stands.
#[test]
fn double_clicking_a_cards_text_edits_it() {
    let mut h = harness(text_pages(&[]), |app, ctx| {
        note(app, ctx, "Look here");
        app.set_option(ctx, "panel", "comments").unwrap();
    });
    let text = h.query_all_by(|n| n.label().is_some_and(|l| l.contains("Look here")) || n.value().is_some_and(|v| v.contains("Look here")));
    let text = text.map(|n| n.rect()).min_by(|a, b| a.area().total_cmp(&b.area())).expect("the card's text").center();
    double_click(&mut h, text);
    assert_eq!(editing(&h).as_deref(), Some("Look here"));
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(2);
    type_text(&mut h, "Look there");
    h.key_press_modifiers(Modifiers::CTRL, Key::Enter);
    h.run_steps(4);
    assert_eq!(contents(&h), ["Look there"]);
}

/// A thread longer than its pop-up scrolls inside it with the wheel: the window keeps its place and size, the page
/// under it stands still, and the last reply comes into view.
#[test]
fn a_long_thread_scrolls_inside_its_pop_up() {
    let mut annots = vec![
        "<< /Type /Annot /Subtype /Text /Rect [20 160 40 180] /T (Alpha) /Contents (First) /Popup 9 0 R /Open true >>".to_owned(),
        "<< /Type /Annot /Subtype /Popup /Rect [60 40 280 190] /Parent 8 0 R /Open true >>".to_owned(),
    ];
    annots.extend(
        (1..=20).map(|n| format!("<< /Type /Annot /Subtype /Text /Rect [20 160 40 180] /T (Beta) /Contents (Reply {n}) /IRT 8 0 R /F 30 >>")),
    );
    let annots: Vec<&str> = annots.iter().map(String::as_str).collect();
    let mut h = harness(text_pages(&annots), |_, _| {});
    let window = |h: &App| h.query_all_by(|n| n.role() == Role::Group && n.label().is_some_and(|l| l.ends_with("– Alpha"))).next().map(|n| n.rect());
    let pop_up = window(&h).expect("the pop-up is open");
    // What shows of the text `text` inside the pop-up.
    let shown = |h: &App, text: &str| {
        let text = text.to_owned();
        h.query_all_by(move |n| !n.is_hidden() && (n.label().as_deref() == Some(text.as_str()) || n.value().as_deref() == Some(text.as_str())))
            .any(|n| pop_up.contains_rect(n.rect()))
    };
    let page = h.state().views[0].page_screen_rect(0);
    assert!(shown(&h, "First") && !shown(&h, "Reply 20"), "it opens at its beginning");
    for _ in 0..60 {
        crate::support::drive::wheel_over(&mut h, pop_up, -80.0);
        if shown(&h, "Reply 20") {
            break;
        }
    }
    assert!(shown(&h, "Reply 20"), "the last reply can be reached");
    assert!(!shown(&h, "First"), "what was above scrolled out");
    assert_eq!(window(&h), Some(pop_up), "the window stays");
    assert_eq!(h.state().views[0].page_screen_rect(0), page, "and so does the page");
}

/// Of two marks side by side the pointer shows the comment of the one it is on, also as it goes from one to the other.
#[test]
fn neighboring_markup_hover_changes_to_its_own_comment() {
    let mark = |x0: u32, x1: u32, author: &str, text: &str| {
        format!(
            "<< /Type /Annot /Subtype /Highlight /Rect [{x0} 100 {x1} 120] /QuadPoints [{x0} 120 {x1} 120 {x0} 100 {x1} 100] /C [1 1 0] /T ({author}) /Contents ({text}) >>"
        )
    };
    let (left, right) = (mark(40, 140, "Ada", "Left note"), mark(142, 240, "Bob", "Right note"));
    let mut h = harness(text_pages(&[&left, &right]), |app, ctx| app.set_option(ctx, "panel", "none").unwrap());
    let tips = |h: &App| ["Ada\nLeft note", "Bob\nRight note"].map(|tip| h.query_by_label(tip).is_some());
    for (x, want) in [(120.0, [true, false]), (160.0, [false, true]), (138.0, [true, false]), (144.0, [false, true])] {
        let p = at(&h, x, 110.0);
        h.hover_at(p);
        h.run_steps(60);
        assert_eq!(tips(&h), want, "at {x}");
    }
    let off = at(&h, 200.0, 40.0);
    h.hover_at(off);
    h.run_steps(60);
    assert_eq!(tips(&h), [false, false], "off both");
}

/// Alt+← and Alt+→ go back and forward through the views also with a comment selected, which the arrows alone move.
#[test]
fn alt_arrows_navigate_instead_of_nudging_the_selected_comment() {
    let mut h = harness(text_pages(&[]), |app, ctx| note(app, ctx, "First"));
    h.set_option("quick", "select").unwrap();
    for page in [2, 0] {
        h.state_mut().views[0].go_to_page(page);
        h.run_steps(3);
    }
    h.state_mut().views[0].session.comments.select_only((0, 0));
    h.run_steps(2);
    let place = |h: &App| comments(h)[0].rect;
    let before = place(&h);
    h.key_press_modifiers(Modifiers::ALT, Key::ArrowLeft);
    h.run_steps(3);
    assert_eq!((h.state().views[0].current(), place(&h)), (2, before), "back, and the comment stands still");
    h.key_press_modifiers(Modifiers::ALT, Key::ArrowRight);
    h.run_steps(3);
    assert_eq!((h.state().views[0].current(), place(&h)), (0, before), "forward");
    assert_eq!(h.state().views[0].session.comments.primary(), Some((0, 0)), "still selected");
    h.key_press(Key::ArrowRight);
    h.run_steps(3);
    assert!(place(&h)[0] > before[0], "the arrow alone moves it");
}

/// The settings in the file `text`, as a start reads them.
fn read(name: &str, text: &str) -> HaloPdfSettings {
    let dir = std::env::temp_dir().join(format!("halopdf-lost-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("config.toml"), text).unwrap();
    let (store, _) = SettingsStore::<HaloPdfSettings>::open_with(OpenOptions::new(Location::Dir(dir.clone())));
    let read = store.get().clone();
    let _ = std::fs::remove_dir_all(dir);
    read
}

/// A file from before the preference was there: tools are used once, as before it, and the rest of the file counts.
#[test]
fn legacy_settings_keep_the_default_and_other_preferences() {
    let saved = read("no-pin", "schema_version = 1\n\n[view]\nauthor = \"Kim\"\nhide_empty_highlight_hover = true\n");
    let mut app = crate::support::apps::new_app();
    assert!(!app.comment_prefs.pinned, "a tool goes back to Select by default");
    app.apply_settings(&saved);
    assert!(!app.comment_prefs.pinned);
    assert_eq!(app.comment_prefs.author, "Kim");
    assert!(app.comment_prefs.hide_empty_highlight_hover);
}

/// A value that is none leaves the choice as it stands, and does not take the settings beside it along.
#[test]
fn malformed_pin_values_preserve_the_current_choice() {
    for (n, value) in ["\"yes\"", "1", "[true]", "{ on = true }"].into_iter().enumerate() {
        let text = format!("schema_version = 1\n\n[view]\nauthor = \"Kim\"\ncomment_tool_pinned = {value}\n\n[behavior]\nshow_rulers = true\n");
        let saved = read(&format!("pin-{n}"), &text);
        for pinned in [false, true] {
            let mut app = crate::support::apps::new_app();
            app.comment_prefs.pinned = pinned;
            app.apply_settings(&saved);
            assert_eq!(app.comment_prefs.pinned, pinned, "{value}");
        }
        assert_eq!(saved.view.comment_tool_pinned, None, "{value}");
        assert_eq!(saved.behavior.show_rulers, Some(true), "{value}: the other tables are read");
        assert_eq!(saved.view.author.as_deref(), Some("Kim"), "{value}: and what stands beside it");
    }
}

/// The middle button belongs to the view under every tool: a drag with it moves the page and draws nothing.
#[test]
fn a_middle_drag_with_a_drawing_tool_scrolls_instead_of_drawing() {
    use crate::support::input::{Button, drag_between};
    for tool in ["ink", "square", "line", "highlight"] {
        let mut h = harness(text_pages(&[]), |app, ctx| app.set_option(ctx, "zoom", "400").unwrap());
        h.set_option("quick", tool).unwrap();
        h.run_steps(2);
        assert!(matches!(h.state().quick_tool, QuickTool::Comment(_)), "{tool}");
        let middle = h.state().views[0].viewport_rect().center();
        let before = h.state().views[0].page_screen_rect(0).unwrap();
        drag_between(&mut h, middle, middle + egui::vec2(-40.0, -120.0), 12, Modifiers::NONE, Button::Middle);
        h.run_steps(10);
        let after = h.state().views[0].page_screen_rect(0).unwrap();
        assert!(after.top() < before.top() - 20.0, "{tool}: the page moved, {before:?} -> {after:?}");
        assert!(comments(&h).is_empty() && !crate::support::drive::dirty(&h), "{tool}: nothing is drawn");
        assert!(matches!(h.state().quick_tool, QuickTool::Comment(_)), "{tool}: still in hand");
        // The primary button draws with it.
        drag_between(&mut h, middle, middle + egui::vec2(120.0, 80.0), 12, Modifiers::NONE, Button::Primary);
        h.run_steps(6);
        assert_eq!(comments(&h).len(), 1, "{tool}: the primary button draws");
    }
}
