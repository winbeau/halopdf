//! What a press on the text of a page does under Edit text, as in Word: over the letters it selects, on the frame around them
//! it moves the paragraph, and recognized words stay on their picture.

use egui::{CursorIcon, Key, Modifiers, Pos2, Vec2, vec2};
use egui_kittest::kittest::Queryable;
use halopdf_engine::{ObjectKind, TextBlock};

use super::text_format::{App, MIXED_AT, PLAIN, PLAIN_AT, ROWS, ROWS_AT, at, clicks, depth, harness, harness_of, key, selected};
use crate::support::{AppHarness as _, shown_notice};

/// Drags the pointer from `from` to `to` with the button held.
fn drag(h: &mut App, from: Pos2, to: Pos2) {
    press(h, from);
    for part in 1..=5 {
        h.hover_at(from + (to - from) * (part as f32 / 5.0));
        h.run_steps(1);
    }
    h.drop_at(to);
    h.run_steps(5);
}

/// Presses the button at `at`, apart from the clicks before.
fn press(h: &mut App, at: Pos2) {
    for _ in 0..12 {
        h.step();
    }
    h.hover_at(at);
    h.run_steps(2);
    h.drag_at(at);
    h.run_steps(2);
}

fn blocks(h: &App) -> Vec<TextBlock> {
    h.state().session.docs()[0].text_blocks(0)
}

fn open(h: &App) -> Option<String> {
    h.state().views[0].session.line_editor.as_ref().map(|ed| ed.text.replace('\n', " "))
}

fn cursor(h: &mut App, at: Pos2) -> CursorIcon {
    h.hover_at(at);
    h.run_steps(3);
    h.output().platform_output.cursor_icon
}

/// Whether the box of one paragraph is selected.
fn boxed(h: &App) -> bool {
    h.query_by_label("1 object selected").is_some()
}

/// Above the middle of the paragraph that starts at `place`, on its frame.
fn frame(h: &App, place: (f64, f64, f64)) -> Pos2 {
    let top = blocks(h).iter().map(|block| block.rect).find(|r| (r[0] - place.0).abs() < 2.0 && r[1] < place.1 && r[3] > place.1).unwrap()[3];
    let r = h.state().views[0].page_screen_rect(0).expect("on screen");
    let letters = at(h, place, 3.0, 0.0);
    egui::pos2(letters.x, r.top() + (300.0 - top) as f32 * r.width() / 400.0 - 4.0)
}

/// A drag over the letters of a paragraph that isn't open selects them, in either direction and over its rows, and moves
/// nothing.
#[test]
fn a_drag_over_closed_text_selects_it() {
    let mut h = harness();
    let before = blocks(&h);
    let (from, to) = (at(&h, PLAIN_AT, 0.0, 0.0), at(&h, PLAIN_AT, 2.25, 0.0));
    assert_eq!(cursor(&mut h, from + vec2(6.0, 0.0)), CursorIcon::Text);
    drag(&mut h, from + vec2(4.0, 0.0), to);
    assert_eq!((selected(&h).as_str(), open(&h).as_deref()), ("Plain", Some(PLAIN)));
    // Another one, from its second row back up to its first.
    let (from, to) = (at(&h, ROWS_AT, 3.05, 1.0), at(&h, ROWS_AT, 2.0, 0.0));
    drag(&mut h, from, to);
    let (taken, whole) = (selected(&h).replace('\n', " "), ROWS.join(" "));
    assert!(taken.starts_with("first row") && taken.ends_with("so that") && whole.contains(&taken), "{taken:?}");
    assert_eq!((blocks(&h), depth(&h)), (before, 0), "nothing moved");
    // What is typed goes in its place, as in Word.
    h.event(egui::Event::Text("one".into()));
    h.run_steps(4);
    assert_eq!(open(&h).unwrap(), whole.replace(&taken, "one"));
}

/// The letters are selected as the pointer goes over them, before the button is up, and a scroll leaves both ends on their
/// letters.
#[test]
fn the_selection_follows_the_pointer() {
    let mut h = harness();
    let from = at(&h, PLAIN_AT, 0.0, 0.0) + vec2(4.0, 0.0);
    press(&mut h, from);
    assert_eq!((open(&h).as_deref(), selected(&h).as_str()), (Some(PLAIN), ""), "open as soon as it is pressed");
    let to = at(&h, PLAIN_AT, 2.25, 0.0);
    h.hover_at(to);
    h.run_steps(2);
    assert_eq!(selected(&h), "Plain");
    let back = at(&h, PLAIN_AT, 1.3, 0.0);
    h.hover_at(back);
    h.run_steps(2);
    assert!("Plain".starts_with(&selected(&h)) && selected(&h).len() < 5, "{:?}", selected(&h));
    h.drop_at(back);
    h.run_steps(4);
    // Released, it is the editor's own.
    let far = at(&h, PLAIN_AT, 9.0, 0.0);
    h.hover_at(far);
    h.run_steps(3);
    assert!(selected(&h).len() < 5);
}

/// A click puts the caret where it is, and two and three take a word and the paragraph.
#[test]
fn clicks_on_closed_text_go_where_they_are() {
    let mut h = harness();
    let p = at(&h, PLAIN_AT, 2.25, 0.0);
    clicks(&mut h, p, 1);
    h.event(egui::Event::Text("er".into()));
    h.run_steps(4);
    assert_eq!(open(&h).unwrap(), PLAIN.replace("Plain", "Plainer"));
    // 用Word编辑文档，很快。
    for (x, count, taken) in [(2.0, 2, "Word"), (5.8, 2, "文档"), (2.0, 3, super::text_format::MIXED), (9.0, 3, super::text_format::MIXED)] {
        let mut h = harness();
        let p = at(&h, MIXED_AT, x, 0.0);
        clicks(&mut h, p, count);
        assert_eq!(selected(&h), taken, "{count} clicks at {x}");
    }
    // A drag from the second click on goes by words.
    let mut h = harness();
    let (from, to) = (at(&h, MIXED_AT, 5.8, 0.0), at(&h, MIXED_AT, 3.6, 0.0));
    h.hover_at(from);
    h.step();
    h.drag_at(from);
    h.step();
    h.drop_at(from);
    h.step();
    h.drag_at(from);
    h.step();
    assert_eq!(selected(&h), "文档");
    h.hover_at(to);
    h.run_steps(2);
    assert_eq!(selected(&h), "编辑文档");
    h.drop_at(to);
    h.run_steps(3);
    assert_eq!(selected(&h), "编辑文档");
}

/// With changes in another paragraph, those go on the page first, and the letters that were dragged over are selected all the
/// same.
#[test]
fn a_drag_from_a_changed_paragraph_to_another_keeps_both() {
    let mut h = harness();
    let p = at(&h, PLAIN_AT, 2.25, 0.0);
    clicks(&mut h, p, 1);
    h.event(egui::Event::Text("er".into()));
    h.run_steps(4);
    let (from, to) = (at(&h, ROWS_AT, 0.0, 1.0) + vec2(4.0, 0.0), at(&h, ROWS_AT, 3.05, 1.0));
    drag(&mut h, from, to);
    assert_eq!((selected(&h).as_str(), depth(&h)), ("so that", 1));
    assert!(blocks(&h).iter().any(|block| block.editor_text == PLAIN.replace("Plain", "Plainer")));
}

/// The frame above and below the letters moves a paragraph, which the pointer says, and a click there selects its box: Delete
/// then removes it, and a drag over its letters still selects them.
#[test]
fn the_frame_moves_a_paragraph_and_a_click_on_it_selects_its_box() {
    let mut h = harness();
    let edge = frame(&h, PLAIN_AT);
    assert_eq!(cursor(&mut h, edge), CursorIcon::Move);
    let before = blocks(&h);
    drag(&mut h, edge, edge + vec2(40.0, 30.0));
    let after = blocks(&h);
    let scale = f64::from(h.state().views[0].page_screen_rect(0).unwrap().width()) / 400.0;
    assert_eq!((depth(&h), open(&h), boxed(&h)), (1, None, false));
    assert!((after[0].rect[0] - before[0].rect[0] - 40.0 / scale).abs() < 0.5, "{:?} -> {:?}", before[0].rect, after[0].rect);
    key(&mut h, super::text_format::CMD, Key::Z);
    assert_eq!(blocks(&h)[0].rect, before[0].rect);

    clicks(&mut h, edge, 1);
    assert!(boxed(&h) && open(&h).is_none());
    let (from, to) = (at(&h, PLAIN_AT, 0.0, 0.0) + vec2(4.0, 0.0), at(&h, PLAIN_AT, 2.25, 0.0));
    assert_eq!(cursor(&mut h, to), CursorIcon::Text);
    drag(&mut h, from, to);
    assert_eq!((selected(&h).as_str(), boxed(&h), depth(&h)), ("Plain", false, 0));
    key(&mut h, Modifiers::NONE, Key::Escape);
    assert!(boxed(&h) && open(&h).is_none());
    key(&mut h, Modifiers::NONE, Key::Delete);
    assert_eq!(blocks(&h).len(), before.len() - 1);
}

/// The sides of a paragraph set its width from outside its letters: a drag that begins on the first letter selects.
#[test]
fn a_paragraphs_first_letter_is_not_its_edge() {
    let mut h = harness();
    let row = at(&h, ROWS_AT, 0.0, 1.0);
    let letters = blocks(&h).into_iter().find(|block| block.rows.len() == 3).unwrap().rect;
    let r = h.state().views[0].page_screen_rect(0).unwrap();
    let left = r.left() + letters[0] as f32 * r.width() / 400.0;
    // Pointed at first, so that the handles are there.
    let beside = egui::pos2(left - 6.0, row.y);
    assert_eq!(cursor(&mut h, beside), CursorIcon::ResizeHorizontal);
    let first = egui::pos2(left + 4.0, row.y);
    assert_eq!(cursor(&mut h, first), CursorIcon::Text);
    let to = at(&h, ROWS_AT, 3.05, 1.0);
    drag(&mut h, first, to);
    assert_eq!((selected(&h).as_str(), depth(&h)), ("so that", 0));
}

/// All of the first and the last letter is text, to its very edge: a drag from there selects, and the caret can be put there.
/// The width is set from the line around the letters.
#[test]
fn the_edges_of_the_letters_are_text() {
    let mut h = harness();
    let row = at(&h, ROWS_AT, 0.0, 0.0);
    let letters = blocks(&h).into_iter().find(|block| block.rows.len() == 3).unwrap().rect;
    let r = h.state().views[0].page_screen_rect(0).unwrap();
    let side = |x: f64| r.left() + x as f32 * r.width() / 400.0;
    let (first, last) = (egui::pos2(side(letters[0]) + 0.5, row.y), egui::pos2(side(letters[2]) - 0.5, row.y));
    for edge in [first, last] {
        h.hover_at(edge + vec2(0.0, 40.0));
        h.run_steps(2);
        assert_eq!(cursor(&mut h, edge), CursorIcon::Text, "{edge:?}");
    }
    // Behind "The first row".
    let to = at(&h, ROWS_AT, 5.55, 0.0);
    drag(&mut h, first, to);
    assert_eq!((selected(&h).as_str(), depth(&h)), ("The first row", 0));
    let mut h = harness();
    let line = egui::pos2(side(letters[2]) + 2.0, row.y);
    assert_eq!(cursor(&mut h, line), CursorIcon::ResizeHorizontal);
    drag(&mut h, line, line - vec2(60.0, 0.0));
    let now = blocks(&h).into_iter().find(|block| block.editor_text.starts_with("The first")).unwrap().rect;
    assert!(now[2] < letters[2] - 10.0 && (now[0] - letters[0]).abs() < 0.5, "narrower: {letters:?}, {now:?}");
}

/// A scan: its picture with the words that were recognized in it unseen over it, and a printed row beside it.
fn scan() -> App {
    let page =
        "q 200 0 0 60 30 200 cm /Im0 Do Q BT 3 Tr /F1 16 Tf 40 225 Td (Recognized words) Tj ET BT 0 Tr /F1 16 Tf 30 100 Td (Printed row) Tj ET";
    let bytes = halopdf_testkit::Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 400 300] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> /XObject << /Im0 6 0 R >> >> >>")
        .stream("", page.as_bytes())
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        .stream("/Type /XObject /Subtype /Image /Width 2 /Height 2 /ColorSpace /DeviceGray /BitsPerComponent 8", [230, 235, 240, 245])
        .build();
    harness_of(bytes)
}

const WORDS_AT: (f64, f64, f64) = (40.0, 225.0, 16.0);

/// The boxes of the page's objects of `kind`.
fn rects(h: &App, kind: ObjectKind) -> Vec<[f64; 4]> {
    let doc = &h.state().session.docs()[0];
    doc.editable_objects(0).unwrap().into_iter().filter(|o| o.target.kind == kind).map(|o| o.rect).collect()
}

/// Recognized words are selected by a drag as others are, and neither their frame nor the arrow keys take them away from
/// their picture, which the app says.
#[test]
fn recognized_words_stay_on_their_picture() {
    let mut h = scan();
    let was = rects(&h, ObjectKind::Text);
    let (from, to) = (at(&h, WORDS_AT, 0.0, 0.0) + vec2(4.0, 0.0), at(&h, WORDS_AT, 5.2, 0.0));
    assert_eq!(cursor(&mut h, from), CursorIcon::Text);
    drag(&mut h, from, to);
    assert_eq!((selected(&h).as_str(), depth(&h)), ("Recognized", 0));
    let edge = frame(&h, WORDS_AT);
    assert_ne!(cursor(&mut h, edge), CursorIcon::Move);
    let why = "recognized in a picture";
    drag(&mut h, edge, edge + vec2(40.0, 60.0));
    assert!(boxed(&h) && shown_notice(&h).is_some_and(|said| said.contains(why)), "{:?}", shown_notice(&h));
    key(&mut h, Modifiers::SHIFT, Key::ArrowRight);
    assert!(shown_notice(&h).is_some_and(|said| said.contains(why)));
    assert_eq!((rects(&h, ObjectKind::Text), depth(&h)), (was, 0));
}

/// Several objects move together: words with their picture, not words with another text.
#[test]
fn recognized_words_move_with_their_picture_alone() {
    let mut h = scan();
    let (words, print) = (at(&h, WORDS_AT, 3.0, 0.0), at(&h, (30.0, 100.0, 16.0), 2.0, 0.0));
    let was = (rects(&h, ObjectKind::Text), rects(&h, ObjectKind::Image));
    let shift = |h: &mut App, at: Pos2| {
        h.hover_at(at);
        h.run_steps(1);
        for pressed in [true, false] {
            let event = egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::SHIFT };
            h.event_modifiers(event, Modifiers::SHIFT);
            h.run_steps(2);
        }
        h.run_steps(3);
    };
    shift(&mut h, words);
    shift(&mut h, print);
    h.get_by_label("2 objects selected");
    drag(&mut h, print, print + vec2(30.0, 30.0));
    assert!(shown_notice(&h).is_some_and(|said| said.contains("recognized in a picture")));
    assert_eq!(((rects(&h, ObjectKind::Text), rects(&h, ObjectKind::Image)), depth(&h)), (was.clone(), 0));
    // With the picture too.
    let corner = at(&h, (32.0, 205.0, 1.0), 0.0, 0.0);
    shift(&mut h, corner);
    h.get_by_label("3 objects selected");
    drag(&mut h, print, print + vec2(30.0, 30.0));
    let now = (rects(&h, ObjectKind::Text), rects(&h, ObjectKind::Image));
    assert_eq!(depth(&h), 1);
    let moved = |a: &[[f64; 4]], b: &[[f64; 4]]| a.iter().zip(b).all(|(a, b)| b[0] > a[0] + 5.0 && b[1] < a[1] - 5.0);
    assert!(moved(&was.0, &now.0) && moved(&was.1, &now.1), "{was:?} -> {now:?}");
}

/// On a page that lies on its side the rows run down the screen: the frame is above and below them as they stand, and moves the
/// paragraph from there, and their ends set its width, as on an upright page.
#[test]
fn the_frame_goes_round_the_text_of_a_turned_page() {
    let mut h = harness();
    let ctx = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx, halopdf_engine::Edit::RotatePages { pages: vec![0], degrees: 90 }));
    h.run_steps(4);
    let steps = depth(&h);
    let boxes = |h: &App| {
        let (app, page) = (h.state(), 0);
        let doc = &app.session.docs()[0];
        let xf = app.views[0].page_xform(page).unwrap();
        xf.user_rect(&doc.info, page, doc.text_blocks(page)[0].rect.map(|v| v as f32))
    };
    let r = boxes(&h);
    assert!(r.height() > r.width(), "the row runs down");
    assert_eq!(cursor(&mut h, r.center_top() + vec2(0.0, -5.0)), CursorIcon::ResizeVertical, "where the row starts");
    let sides: [(Pos2, Vec2); 2] = [(r.left_center(), vec2(-5.0, 0.0)), (r.right_center(), vec2(5.0, 0.0))];
    for (n, (side, out)) in sides.into_iter().enumerate() {
        let edge = side + out + (boxes(&h).min - r.min);
        assert_eq!(cursor(&mut h, edge), CursorIcon::Move);
        drag(&mut h, edge, edge + vec2(12.0, 9.0));
        assert_eq!((depth(&h), open(&h)), (steps + n + 1, None));
    }
    let r = boxes(&h);
    assert_eq!(cursor(&mut h, r.center()), CursorIcon::Text);
    clicks(&mut h, r.center(), 1);
    assert_eq!((open(&h).as_deref(), depth(&h)), (Some(PLAIN), steps + 2), "over the letters it opens");
}

/// The box of which paragraph the keyboard is on.
fn walked(h: &App) -> Option<String> {
    let (page, objects) = h.state().views[0].selected_objects()?;
    let [object] = objects.as_slice() else { return None };
    Some(h.state().session.docs()[0].text_blocks(page)[object.index].editor_text.replace('\n', " "))
}

/// With the keyboard alone: once Edit text is in hand, Tab goes from paragraph to paragraph, each in a frame, Enter opens it,
/// Escape comes back to its frame, and from there puts the tool down.
#[test]
fn the_keyboard_goes_from_paragraph_to_paragraph() {
    let mut h = harness();
    assert!(h.execute("view.select_tool") && h.execute("edit.edit_text"));
    h.run_steps(4);
    key(&mut h, Modifiers::NONE, Key::Tab);
    assert_eq!((walked(&h).as_deref(), boxed(&h)), (Some(PLAIN), true));
    key(&mut h, Modifiers::NONE, Key::Tab);
    assert_eq!(walked(&h).unwrap(), ROWS.join(" "));
    key(&mut h, Modifiers::SHIFT, Key::Tab);
    assert_eq!(walked(&h).as_deref(), Some(PLAIN));
    // What is typed goes behind what is there.
    key(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!((open(&h).as_deref(), walked(&h)), (Some(PLAIN), None));
    h.event(egui::Event::Text("ing".into()));
    h.run_steps(3);
    key(&mut h, super::text_format::CMD, Key::Enter);
    assert_eq!((open(&h), depth(&h)), (None, 1));
    assert!(blocks(&h).iter().any(|block| block.editor_text == format!("{PLAIN}ing")));
    key(&mut h, Modifiers::NONE, Key::Tab);
    key(&mut h, Modifiers::NONE, Key::Enter);
    assert!(open(&h).is_some());
    key(&mut h, Modifiers::NONE, Key::Escape);
    assert!(walked(&h).is_some() && open(&h).is_none());
    assert_eq!(h.state().quick_tool, halopdf_ui_egui::QuickTool::EditText);
    key(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!((walked(&h), h.state().quick_tool), (None, halopdf_ui_egui::QuickTool::Select));
}

/// The paragraph Tab is on has a frame that tells it from the others, which are only outlined. Nothing drew it.
#[test]
fn the_paragraph_tab_is_on_is_framed() {
    let mut h = harness();
    h.hover_at(egui::pos2(5.0, 5.0));
    assert!(h.execute("view.select_tool") && h.execute("edit.edit_text"));
    h.run_steps(4);
    let page = h.state().views[0].page_screen_rect(0).unwrap();
    let k = page.width() / 400.0;
    let boxes: Vec<egui::Rect> = blocks(&h)
        .iter()
        .map(|block| {
            let [x0, y0, x1, y1] = block.rect.map(|v| v as f32 * k);
            egui::Rect::from_min_max(egui::pos2(x0, 300.0 * k - y1), egui::pos2(x1, 300.0 * k - y0)).translate(page.min.to_vec2()).expand(4.0)
        })
        .collect();
    let none = h.render().unwrap();
    for (at, own) in boxes.iter().enumerate() {
        key(&mut h, Modifiers::NONE, Key::Tab);
        h.run_steps(2);
        let now = h.render().unwrap();
        for (other, b) in boxes.iter().enumerate() {
            let pixels = (b.top() as u32..b.bottom() as u32).flat_map(|y| (b.left() as u32..b.right() as u32).map(move |x| (x, y)));
            let changed = pixels.filter(|(x, y)| now.get_pixel(*x, *y) != none.get_pixel(*x, *y)).count();
            assert_eq!(changed as f32 > own.width(), other == at, "{changed} pixels of paragraph {other} when Tab is on {at}");
        }
    }
}

/// Tab goes on to the next page that has text, which comes into view, and past the last paragraph it goes on to the rest of the
/// window.
#[test]
fn tab_goes_on_to_other_pages_and_out() {
    let mut h = harness();
    let ctx = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx, halopdf_engine::Edit::DuplicatePages { pages: vec![0], at: Some(2) }));
    assert!(h.execute("view.first_page") && h.execute("edit.edit_text"));
    h.run_steps(4);
    for _ in 0..3 {
        key(&mut h, Modifiers::NONE, Key::Tab);
    }
    let page = |h: &App| h.state().views[0].selected_objects().map(|(page, _)| page);
    assert_eq!(page(&h), Some(0));
    key(&mut h, Modifiers::NONE, Key::Tab);
    assert_eq!((page(&h), walked(&h).as_deref(), h.state().views[0].current()), (Some(2), Some(PLAIN), 2), "the page between has no text");
    for _ in 0..2 {
        key(&mut h, Modifiers::NONE, Key::Tab);
    }
    let last = walked(&h);
    let before = h.ctx.memory(|memory| memory.focused());
    key(&mut h, Modifiers::NONE, Key::Tab);
    assert_eq!(walked(&h), last);
    assert_ne!(h.ctx.memory(|memory| memory.focused()), before, "the keyboard isn't kept on the page");
}

/// Under Edit text a drag goes on from a paragraph into the next one, whether the first was open or not. What it went over is
/// selected as the Select tool selects it: a format is for all of it, in one step, and it can be copied.
#[test]
fn a_drag_over_several_paragraphs_selects_in_all_of_them() {
    for open_first in [false, true] {
        let mut h = harness();
        crate::support::wait_until(&mut h, "the page's text", |app| app.views[0].has_page_text(0));
        let (from, to) = (at(&h, PLAIN_AT, 2.8, 0.0), at(&h, ROWS_AT, 3.5, 0.0));
        if open_first {
            clicks(&mut h, from, 1);
            assert_eq!(open(&h).as_deref(), Some(PLAIN));
        }
        drag(&mut h, from, to);
        let taken = h.state().views[0].selected_text().unwrap_or_else(|| panic!("nothing, open first: {open_first}"));
        assert!(taken.starts_with("words") && taken.contains("heavy ones end") && taken.ends_with("first"), "{taken:?}");
        assert_eq!((h.state().quick_tool, open(&h), depth(&h)), (halopdf_ui_egui::QuickTool::Select, None, 0));
        super::text_format::press(&mut h, "Italic");
        let slanted: Vec<String> =
            h.state().session.docs()[0].text_lines(0).iter().filter(|line| line.italic).map(|line| line.text.trim().to_owned()).collect();
        assert!(slanted.concat().contains("words") && slanted.concat().ends_with("first"), "{slanted:?}");
        assert_eq!(depth(&h), 1);
    }
}

/// Back in its own paragraph the drag is that one's again, and text that was typed stays in it.
#[test]
fn a_drag_that_comes_back_selects_in_its_paragraph() {
    let mut h = harness();
    crate::support::wait_until(&mut h, "the page's text", |app| app.views[0].has_page_text(0));
    let (from, away, back) = (at(&h, PLAIN_AT, 2.8, 0.0), at(&h, ROWS_AT, 3.5, 0.0), at(&h, PLAIN_AT, 5.05, 0.0));
    press(&mut h, from);
    for to in [away, back] {
        h.hover_at(to);
        h.run_steps(2);
    }
    h.drop_at(back);
    h.run_steps(5);
    assert_eq!((selected(&h).as_str(), h.state().views[0].selected_text()), ("words", None));
    crate::support::input::type_text(&mut h, "letters");
    h.run_steps(2);
    drag(&mut h, from, away);
    assert!(open(&h).is_some_and(|text| text.starts_with("Plain letters")), "what was typed is still there");
    assert_eq!(depth(&h), 0);
}

/// On a page that lies on its side a drag selects the letters it goes along, in the paragraph it opens, as on an upright page.
#[test]
fn a_drag_along_the_rows_of_a_turned_page_selects_them() {
    let mut h = harness();
    let ctx = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx, halopdf_engine::Edit::RotatePages { pages: vec![0], degrees: 90 }));
    crate::support::wait_until(&mut h, "the page's text", |app| app.views[0].has_page_text(0));
    h.run_steps(4);
    let glyph = |h: &App, n: usize| h.state().views[0].glyph_screen_rect(0, n).unwrap().center();
    // Where the row's words begin among the letters of the page.
    let start = (0..200)
        .find(|n| {
            h.state_mut().views[0].select_text(0, *n, n + 8);
            h.state().views[0].selected_text().as_deref() == Some("first row")
        })
        .expect("the row is read");
    h.state_mut().views[0].session.text.selection = None;
    h.run_steps(3);
    let (from, to) = (glyph(&h, start), glyph(&h, start + 8));
    assert!((to.y - from.y).abs() > (to.x - from.x).abs() * 4.0, "the row runs down the screen: {from:?} {to:?}");
    // From the start of its first letter to the end of its last.
    let half = |n: usize| h.state().views[0].glyph_screen_rect(0, n).unwrap().height() / 2.0;
    let (from, to) = (from - vec2(0.0, half(start)), to + vec2(0.0, half(start + 8)));
    drag(&mut h, from, to);
    assert_eq!(selected(&h), "first row");
}

/// Text in grouped artwork is made editable by the first drag along it, with those letters selected.
#[test]
fn the_first_drag_along_grouped_text_selects_it() {
    let bytes = halopdf_testkit::Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 400 300] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /XObject << /Body 5 0 R >> >> >>")
        .stream("", b"q /Body Do Q")
        .stream(
            "/Type /XObject /Subtype /Form /BBox [0 0 280 300] /Resources << /Font << /F1 6 0 R >> >>",
            b"BT /F1 24 Tf 1 0 0 1 40 200 Tm (Grouped words here) Tj ET",
        )
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        .build();
    let mut h = harness_of(bytes);
    crate::support::wait_until(&mut h, "the page's text", |app| app.views[0].has_page_text(0));
    h.run_steps(4);
    let side = |h: &App, n: usize| h.state().views[0].glyph_screen_rect(0, n).unwrap();
    // "words" is the letters 8 to 12.
    let (first, last) = (side(&h, 8), side(&h, 12));
    drag(&mut h, first.left_center() + vec2(1.0, 0.0), last.right_center() - vec2(1.0, 0.0));
    h.run_steps(4);
    assert_eq!((open(&h).as_deref(), selected(&h).as_str()), (Some("Grouped words here"), "words"));
    assert_eq!(depth(&h), 1, "the group is text now");
}
