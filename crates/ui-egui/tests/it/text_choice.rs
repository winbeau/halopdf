//! Text selected on the page with the Select tool takes a format as it is, as in Word: nothing has to be opened first, one step
//! takes it back, and what can't be formatted says why.

use egui::accesskit::Toggled;
use egui::{Key, Modifiers, Pos2};
use egui_kittest::kittest::{NodeT, Queryable};
use halopdf_engine::{Edit, TextAlign};
use halopdf_ui_egui::QuickTool;

use super::text_format::{
    App, CMD, MIXED_AT, PLAIN, PLAIN_AT, ROWS, ROWS_AT, at, clicks, control, depth, document, font, harness, key, on, opened, press, run, selected,
};
use crate::support::{AppHarness as _, wait_until};

/// `h` with the Select tool in hand and its first page read.
pub(super) fn selecting(mut h: App) -> App {
    assert!(h.execute("view.select_tool"));
    h.run_steps(2);
    read(&mut h);
    h
}

pub(super) fn read(h: &mut App) {
    wait_until(h, "the page's text", |app| app.views[0].has_page_text(0));
    h.run_steps(4);
}

pub(super) fn drag(h: &mut App, from: Pos2, to: Pos2) {
    for _ in 0..12 {
        h.step();
    }
    h.hover_at(from);
    h.run_steps(2);
    h.drag_at(from);
    h.run_steps(2);
    h.hover_at(to);
    h.run_steps(3);
    h.drop_at(to);
    h.run_steps(4);
}

/// What is selected on the page.
pub(super) fn chosen(h: &App) -> Option<String> {
    h.state().views[0].selected_text()
}

fn enabled(h: &App, name: &str) -> bool {
    !control(h, name).accesskit_node().is_disabled()
}

/// Whether the tip of the button `name` says `why`.
fn says(h: &mut App, name: &str, why: &str) -> bool {
    let button = control(h, name).rect().center();
    h.hover_at(button);
    h.run_steps(20);
    h.query_by_label_contains(why).is_some()
}

/// A word selected with two clicks shows how it is set, and a press of a button gives it a format: the paragraph is open then
/// with the same word selected, and one step takes it back.
#[test]
fn selected_text_takes_a_format_without_edit_text() {
    let mut h = selecting(harness());
    for name in ["Bold", "Font size", "Center", "Format painter"] {
        assert!(!enabled(&h, name), "{name}: nothing is selected");
    }
    let heavy = at(&h, PLAIN_AT, 7.6, 0.0);
    clicks(&mut h, heavy, 2);
    assert_eq!(chosen(&h).as_deref(), Some("heavy"));
    for name in ["Bold", "Font size", "Center", "Format painter", "Line spacing"] {
        assert!(enabled(&h, name), "{name}");
    }
    assert_eq!((on(&h, "Bold"), on(&h, "Italic"), control(&h, "Font size").value()), (Toggled::True, Toggled::False, Some("16".into())));
    assert_eq!((font(&h).as_deref(), h.state().quick_tool), (Some("Helvetica"), QuickTool::Select));
    let before = h.state().session.docs()[0].text_lines(0);
    press(&mut h, "Italic");
    let slanted = |h: &App, word: &str| h.state().session.docs()[0].text_lines(0).iter().any(|line| line.italic && line.text.contains(word));
    assert!(slanted(&h, "heavy") && !slanted(&h, "ones") && !slanted(&h, "Plain"));
    assert_eq!((selected(&h).as_str(), depth(&h), h.state().quick_tool), ("heavy", 1, QuickTool::EditText));
    assert_eq!((on(&h, "Italic"), chosen(&h)), (Toggled::True, None));
    // The keys are the text's from then on.
    key(&mut h, CMD, Key::B);
    assert_eq!((on(&h, "Bold"), depth(&h)), (Toggled::False, 2));
    h.execute("edit.undo");
    h.execute("edit.undo");
    h.run_steps(4);
    assert_eq!((h.state().session.docs()[0].text_lines(0), depth(&h)), (before, 0));
}

/// Dragged over with the Select tool, a part of a row and the end of another are the letters that change, no more.
#[test]
fn the_letters_dragged_over_are_those_that_change() {
    let mut h = selecting(harness());
    let (from, to) = (at(&h, ROWS_AT, 2.1, 0.0), at(&h, ROWS_AT, 2.9, 1.0));
    drag(&mut h, from, to);
    let taken = chosen(&h).unwrap().replace('\n', " ");
    assert!(taken.starts_with("first row") && taken.ends_with("so that"), "{taken:?}");
    press(&mut h, "Bold");
    assert_eq!(selected(&h).replace('\n', " "), taken);
    let bold: String =
        h.state().session.docs()[0].text_lines(0).iter().filter(|line| line.bold).map(|line| line.text.trim().to_owned() + " ").collect();
    assert_eq!(bold.trim(), format!("heavy ones {taken}"));
}

/// Over several paragraphs each control shows what they share. A pick is for all of them in one step, and the selection stays
/// for the next one.
#[test]
fn a_selection_over_paragraphs_takes_a_format_in_one_step() {
    let mut h = selecting(harness());
    let text = |h: &App| h.state().session.docs()[0].text_blocks(0).iter().map(|b| b.editor_text.replace('\n', " ")).collect::<Vec<_>>();
    let was = text(&h);
    let (from, to) = (at(&h, PLAIN_AT, 2.8, 0.0), at(&h, ROWS_AT, 3.5, 0.0));
    drag(&mut h, from, to);
    let taken = chosen(&h).unwrap();
    assert!(taken.starts_with("words") && taken.contains("heavy") && taken.ends_with("first"), "{taken:?}");
    assert_eq!((on(&h, "Bold"), control(&h, "Font size").value()), (Toggled::Mixed, Some("16".into())));
    press(&mut h, "Bold");
    let bold = |h: &App| ["words", "ones", "first"].map(|word| run(h, word).0);
    assert_eq!((bold(&h), run(&h, "Plain").0, run(&h, "paragraph").0, depth(&h)), ([true; 3], false, false, 1));
    assert_eq!(on(&h, "Bold"), Toggled::True, "shown at once");
    read(&mut h);
    assert_eq!((chosen(&h).as_deref(), h.state().quick_tool), (Some(taken.as_str()), QuickTool::Select));
    assert_eq!(on(&h, "Bold"), Toggled::True);
    press(&mut h, "Increase font size");
    assert_eq!((["words", "ones", "first"].map(|word| run(&h, word).1), run(&h, "Plain").1, depth(&h)), ([18.0; 3], 16.0, 2));
    assert_eq!(text(&h).concat().replace(' ', ""), was.concat().replace(' ', ""), "every letter is there");
    h.execute("edit.undo");
    h.run_steps(3);
    assert_eq!((run(&h, "first"), depth(&h)), ((true, 16.0), 1));
    h.execute("edit.undo");
    h.run_steps(3);
    assert_eq!((text(&h), bold(&h)), (was, [false, true, false]));
}

/// The paragraph's own controls are for all of it, whatever is selected in it.
#[test]
fn a_selection_aligns_its_paragraph() {
    let mut h = selecting(harness());
    let second = at(&h, ROWS_AT, 2.4, 1.0);
    clicks(&mut h, second, 2);
    assert_eq!(chosen(&h).as_deref(), Some("that"));
    press(&mut h, "Center");
    let doc = &h.state().session.docs()[0];
    let block = doc.text_blocks(0).iter().position(|b| b.rows.len() == 3).unwrap();
    assert_eq!(doc.paragraph_form(0, block).unwrap().align, Some(TextAlign::Center));
    assert_eq!((selected(&h).as_str(), depth(&h)), ("that", 1));
}

/// Format painter takes the format of what is selected on the page, and the next drag gives it.
#[test]
fn the_painter_takes_the_format_of_a_selection() {
    let mut h = selecting(harness());
    let heavy = at(&h, PLAIN_AT, 7.6, 0.0);
    clicks(&mut h, heavy, 2);
    press(&mut h, "Format painter");
    assert_eq!((on(&h, "Format painter"), chosen(&h)), (Toggled::True, None));
    let (from, to) = (at(&h, ROWS_AT, 0.0, 1.0) + egui::vec2(4.0, 0.0), at(&h, ROWS_AT, 3.05, 1.0));
    drag(&mut h, from, to);
    assert_eq!((run(&h, "so that").0, run(&h, "first").0, depth(&h)), (true, false, 1));
}

/// What can't be formatted leaves the controls off, and they say why.
#[test]
fn what_cannot_be_formatted_says_why() {
    // Over two pages.
    let mut h = harness();
    let ctx = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx, Edit::DuplicatePages { pages: vec![0], at: Some(1) }));
    let mut h = selecting(h);
    let two = halopdf_pages::ui::TextSelection::new(0, halopdf_pages::ui::TextSpan::run(3, 1, 4));
    h.state_mut().views[0].session.text.selection = Some(two);
    wait_until(&mut h, "both pages", |app| app.views[0].has_page_text(1));
    h.run_steps(4);
    assert!(!enabled(&h, "Bold") && !enabled(&h, "Format painter"));
    assert!(says(&mut h, "Bold", "several pages") && says(&mut h, "Format painter", "several pages"));
    // Select All takes them all, too: the reason was that nothing is selected.
    assert!(h.state_mut().views[0].select_all());
    h.run_steps(4);
    assert!(h.state().views[0].all_text_active() && says(&mut h, "Bold", "several pages"));

    // Recognized words.
    let words = "BT 3 Tr /F1 16 Tf 30 250 Td (Recognized words) Tj ET";
    let bytes = halopdf_testkit::Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 400 300] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>")
        .stream("", words.as_bytes())
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        .build();
    let mut h = selecting(opened(bytes));
    h.state_mut().views[0].select_text(0, 0, 9);
    h.run_steps(4);
    assert_eq!(chosen(&h).as_deref(), Some("Recognized"));
    assert!(!enabled(&h, "Bold") && says(&mut h, "Bold", "recognized in a picture"));

    // A file that may not be changed.
    let mut session = halopdf_engine::Session::new();
    let id = session.open("locked.pdf", None, std::sync::Arc::new(document()), None).unwrap();
    let no_changes = halopdf_engine::Protection {
        permissions_password: Some("owner".into()),
        changes: halopdf_engine::Changes::None,
        ..halopdf_engine::Protection::default()
    };
    session.apply(id, Edit::Protect(no_changes)).unwrap();
    let mut h = selecting(opened(session.save_bytes(id).unwrap().as_ref().clone()));
    assert!(!h.state().session.docs()[0].allows_modification());
    h.state_mut().views[0].select_text(0, 0, 4);
    h.run_steps(4);
    assert!(!enabled(&h, "Bold") && says(&mut h, "Bold", "protected against changes"));

    // Without a selection, as before.
    key(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!(chosen(&h), None);
    assert!(!enabled(&h, "Bold") && says(&mut h, "Bold", "Select the text to format first"));
}

/// Three clicks on a page select the paragraph, over its rows, and two a word: Chinese is parted at its words and from the Latin
/// letters in it.
#[test]
fn clicks_with_the_select_tool_take_words_and_paragraphs() {
    let mut h = selecting(harness());
    let second = at(&h, ROWS_AT, 2.4, 1.0);
    clicks(&mut h, second, 3);
    assert_eq!(chosen(&h).unwrap().replace('\n', " "), ROWS.join(" "));
    let plain = at(&h, PLAIN_AT, 1.0, 0.0);
    clicks(&mut h, plain, 3);
    assert_eq!(chosen(&h).as_deref(), Some(PLAIN));
    // 用Word编辑文档，很快。
    for (x, word) in [(1.5, "Word"), (3.8, "编辑"), (5.8, "文档"), (7.8, "，"), (9.0, "很快")] {
        let p = at(&h, MIXED_AT, x, 0.0);
        clicks(&mut h, p, 2);
        assert_eq!(chosen(&h).as_deref(), Some(word));
    }
}

/// The titles of the document's bookmarks.
fn bookmarks(h: &App) -> usize {
    h.state().session.docs()[0].info.outline.len()
}

/// The keys of Format text are for what is selected on the page, without opening it first: ⌘B is Bold then, and a new bookmark
/// only without a selection.
#[test]
fn the_format_keys_are_for_the_text_selected_on_the_page() {
    let slanted = |h: &App, word: &str| h.state().session.docs()[0].text_lines(0).iter().any(|line| line.italic && line.text.contains(word));
    let mut h = selecting(harness());
    let words = at(&h, PLAIN_AT, 3.5, 0.0);
    clicks(&mut h, words, 2);
    assert_eq!(chosen(&h).as_deref(), Some("words"));
    key(&mut h, CMD, Key::B);
    assert_eq!((run(&h, "words").0, run(&h, "Plain").0, bookmarks(&h), depth(&h)), (true, false, 0, 1));
    assert_eq!((selected(&h).as_str(), h.state().quick_tool), ("words", QuickTool::EditText));

    // Each of the others on a page of its own.
    let on_row = |pressed: (Modifiers, Key)| {
        let mut h = selecting(harness());
        let word = at(&h, ROWS_AT, 2.4, 1.0);
        clicks(&mut h, word, 2);
        assert_eq!(chosen(&h).as_deref(), Some("that"));
        key(&mut h, pressed.0, pressed.1);
        assert_eq!((depth(&h), bookmarks(&h)), (1, 0), "{pressed:?}");
        h
    };
    let shift = Modifiers { shift: true, ..CMD };
    let h = on_row((CMD, Key::I));
    assert!(slanted(&h, "that") && !slanted(&h, "first"));
    let h = on_row((CMD, Key::U));
    assert_eq!(super::text_format::lines(&h, 1).iter().map(|(text, _)| text.as_str()).collect::<Vec<_>>(), ["that"]);
    let h = on_row((shift, Key::Period));
    assert_eq!((run(&h, "that").1, run(&h, "first").1), (18.0, 16.0));
    let h = on_row((CMD, Key::E));
    assert_eq!(h.state().session.docs()[0].paragraph_form(0, 1).unwrap().align, Some(TextAlign::Center));

    // Several paragraphs in one step.
    let mut h = selecting(harness());
    let (from, to) = (at(&h, PLAIN_AT, 2.8, 0.0), at(&h, ROWS_AT, 3.5, 0.0));
    drag(&mut h, from, to);
    key(&mut h, CMD, Key::B);
    assert_eq!((["words", "ones", "first"].map(|word| run(&h, word).0), depth(&h), bookmarks(&h)), ([true; 3], 1, 0));

    // Nothing is selected.
    let mut h = selecting(harness());
    key(&mut h, CMD, Key::B);
    assert_eq!(bookmarks(&h), 1);
}

/// The Mac's menu bar takes ⌘B before the window does and hands it back as a press: it means the same then.
#[test]
fn a_format_key_the_menu_took_is_for_the_selected_text_too() {
    use halopdf_keymap::{Chord, Key, Mods};
    use halopdf_ui::runtime::windows::{KeyEquivalent, WindowHost};
    let mut h = selecting(harness());
    let words = at(&h, PLAIN_AT, 3.5, 0.0);
    clicks(&mut h, words, 2);
    WindowHost::of(&h.ctx).key_equivalent(egui::ViewportId::ROOT, KeyEquivalent::Press(Chord::new(Mods::CMD, Key::B)));
    h.run_steps(5);
    assert_eq!((run(&h, "words").0, bookmarks(&h), depth(&h)), (true, 0, 1));
}

/// Text that can't be formatted keeps its look, and the reason is given: no bookmark appears instead.
#[test]
fn a_format_key_on_text_that_cannot_change_says_why() {
    let said = |h: &App| crate::support::shown_notice(h).unwrap_or_default();
    let mut h = harness();
    let ctx = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx, Edit::DuplicatePages { pages: vec![0], at: Some(1) }));
    let mut h = selecting(h);
    let two = halopdf_pages::ui::TextSelection::new(0, halopdf_pages::ui::TextSpan::run(3, 1, 4));
    h.state_mut().views[0].session.text.selection = Some(two);
    wait_until(&mut h, "both pages", |app| app.views[0].has_page_text(1));
    h.run_steps(4);
    key(&mut h, CMD, Key::B);
    assert!(said(&h).contains("several pages"), "{:?}", said(&h));
    assert_eq!((bookmarks(&h), depth(&h)), (0, 1));
    // A key that only shows the page another way still does.
    let zoom = h.state().views[0].zoom();
    key(&mut h, CMD, Key::Num1);
    assert_ne!(h.state().views[0].zoom(), zoom);

    let mut session = halopdf_engine::Session::new();
    let id = session.open("locked.pdf", None, std::sync::Arc::new(document()), None).unwrap();
    let no_changes = halopdf_engine::Protection {
        permissions_password: Some("owner".into()),
        changes: halopdf_engine::Changes::None,
        ..halopdf_engine::Protection::default()
    };
    session.apply(id, Edit::Protect(no_changes)).unwrap();
    let mut h = selecting(opened(session.save_bytes(id).unwrap().as_ref().clone()));
    h.state_mut().views[0].select_text(0, 0, 4);
    h.run_steps(4);
    key(&mut h, CMD, Key::I);
    assert!(said(&h).contains("protected against changes"), "{:?}", said(&h));
    assert_eq!(depth(&h), 0);
}

/// Paragraphs that stand close are edited together. One of them is aligned alone when the selection is in it, and the others
/// stay where they are; two of them when it reaches over both.
#[test]
fn one_of_several_paragraphs_edited_together_is_aligned_alone() {
    let rows =
        ["The first paragraph fills its first row", "and ends here.", "The second one stands right below, too", "long for one row.", "A third."];
    let content = format!("BT /F1 12 Tf 14 TL 30 250 Td {}ET", rows.map(|row| format!("({row}) Tj T* ")).concat());
    let bytes = halopdf_testkit::Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 400 300] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>")
        .stream("", content.as_bytes())
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        .build();
    let mut h = selecting(opened(bytes));
    assert_eq!(h.state().session.docs()[0].text_blocks(0).len(), 1, "one box");
    // Where each row starts and ends.
    let sides = |h: &App| {
        let lines = h.state().session.docs()[0].text_lines(0);
        rows.map(|row| lines.iter().find(|l| l.text.trim() == row).map(|l| [l.rect[0], l.rect[2]]).unwrap_or_else(|| panic!("{row:?} in {lines:?}")))
    };
    let before = sides(&h);
    let near = |a: f64, b: f64| (a - b).abs() < 0.6;
    let right = before.iter().map(|row| row[1]).fold(0.0, f64::max);
    let centred = |row: [f64; 2]| near(row[0] - 30.0, right - row[1]);
    let place = (30.0, 250.0 - 42.0, 12.0);
    let word = at(&h, place, 1.0, 0.0);
    clicks(&mut h, word, 2);
    assert_eq!(chosen(&h).as_deref(), Some("long"));
    assert!(enabled(&h, "Center"));
    press(&mut h, "Center");
    let now = sides(&h);
    assert!(centred(now[2]) && centred(now[3]) && now[3][0] > 60.0, "{now:?}");
    assert!([0, 1, 4].into_iter().all(|row| near(now[row][0], before[row][0]) && near(now[row][1], before[row][1])), "{now:?}");
    assert_eq!((selected(&h).as_str(), depth(&h), on(&h, "Center")), ("long", 1, Toggled::True));
    h.execute("edit.undo");
    h.run_steps(4);
    assert_eq!(sides(&h), before);

    // From the end of the second one into the third.
    assert!(h.execute("view.select_tool"));
    read(&mut h);
    let (from, to) = (at(&h, place, 1.0, 0.0), at(&h, (30.0, 250.0 - 56.0, 12.0), 2.0, 0.0));
    drag(&mut h, from, to);
    press(&mut h, "Align right");
    let now = sides(&h);
    assert!([2, 3, 4].into_iter().all(|row| near(now[row][1], right)), "{now:?}");
    assert!([0, 1].into_iter().all(|row| near(now[row][0], 30.0)), "{now:?}");
}
