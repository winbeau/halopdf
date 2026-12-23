//! What is picked with nothing selected is for the letters typed next, as in Word, and the Font and Paragraph dialogs change
//! what is touched in them and nothing else, as one step.

use std::sync::Arc;

use egui::accesskit::{Role, Toggled};
use egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use halopdf_engine::{BlockStyle, Decor, Edit, FontSource, LetterFonts, RangeStyle};

use crate::support::{AppHarness as _, shown_notice, wait_until};
use crate::text_format::{
    App, CMD, MIXED_AT, PLAIN, PLAIN_AT, ROWS, ROWS_AT, at, clicks, control, depth, harness, key, lines, on, press, run, select, selected,
};

/// Opens the paragraph at `place` with the caret before `word` of it.
fn caret_before(h: &mut App, place: (f64, f64, f64), word: &str) {
    let p = at(h, place, 0.4, 0.0);
    clicks(h, p, 1);
    select(h, word);
    key(h, Modifiers::NONE, Key::ArrowLeft);
    assert_eq!(selected(h), "");
}

fn type_text(h: &mut App, text: &str) {
    h.event(egui::Event::Text(text.into()));
    h.run_steps(3);
}

/// The text of the page's paragraph `block`.
fn page_text(h: &App, block: usize) -> String {
    h.state().session.docs()[0].text_blocks(0).remove(block).editor_text
}

/// The runs of the page's paragraph `block` with whether each is bold, and its size.
fn runs(h: &App, block: usize) -> Vec<(String, bool, f64)> {
    let doc = &h.state().session.docs()[0];
    let lines = doc.text_lines(0);
    doc.text_blocks(0).remove(block).lines.iter().map(|i| (lines[*i].text.trim().to_owned(), lines[*i].bold, lines[*i].size)).collect()
}

/// Bold picked at a caret changes nothing on the page. The button stays on, and what is typed is bold, and only that.
#[test]
fn bold_at_a_caret_is_for_what_is_typed_next() {
    for by_key in [false, true] {
        let mut h = harness();
        caret_before(&mut h, PLAIN_AT, "and");
        let (steps, was) = (depth(&h), runs(&h, 0));
        if by_key {
            key(&mut h, CMD, Key::B)
        } else {
            press(&mut h, "Bold")
        }
        assert_eq!((on(&h, "Bold"), depth(&h)), (Toggled::True, steps));
        assert_eq!(runs(&h, 0), was, "the paragraph is as it was");
        type_text(&mut h, "n");
        type_text(&mut h, "ew ");
        assert_eq!(on(&h, "Bold"), Toggled::True, "still, while typing goes on");
        key(&mut h, CMD, Key::Enter);
        assert_eq!((page_text(&h, 0), depth(&h)), (PLAIN.replace("and", "new and"), steps + 1), "typed in one step");
        assert!(run(&h, "new").0 && !run(&h, "Plain").0 && !run(&h, "and").0, "{:?}", runs(&h, 0));
        assert!(h.execute("edit.undo"));
        h.run_steps(4);
        assert_eq!(runs(&h, 0), was, "and taken back in one");
    }
}

/// The font program of a page often has only the letters the page uses. One it lacks is seen while it is typed as well, and is
/// on the page afterwards. (The harness stops at a letter that nothing can draw.)
#[test]
fn letters_the_font_of_the_page_lacks_are_seen_while_typed() {
    for bold in [false, true] {
        let mut h = harness();
        let id = h.state().views[0].id;
        let inter = FontSource::File(Arc::new(halopdf_fonts::INTER_REGULAR.to_vec()));
        let range = RangeStyle { range: 0..PLAIN.len(), fonts: LetterFonts::all(inter), ..Default::default() };
        let style = BlockStyle { ranges: vec![range], size: None, ..Default::default() };
        h.state_mut().session.apply(id, Edit::EditTextBlock { page: 0, block: 0, text: PLAIN.into(), style }).unwrap();
        h.run_steps(4);
        caret_before(&mut h, PLAIN_AT, "words");
        if bold {
            press(&mut h, "Bold");
        }
        type_text(&mut h, "Zq快");
        h.run_steps(6);
        key(&mut h, CMD, Key::Enter);
        assert_eq!(page_text(&h, 0), PLAIN.replace("words", "Zq快words"), "bold: {bold}");
    }
}

/// The caret elsewhere is among other letters: what was picked is forgotten.
#[test]
fn what_was_picked_goes_when_the_caret_moves() {
    let mut h = harness();
    caret_before(&mut h, PLAIN_AT, "words");
    press(&mut h, "Bold");
    key(&mut h, Modifiers::NONE, Key::ArrowRight);
    assert_eq!(on(&h, "Bold"), Toggled::False);
    type_text(&mut h, "x");
    key(&mut h, CMD, Key::Enter);
    assert_eq!(page_text(&h, 0), PLAIN.replace("words", "wxords"));
    assert!(!run(&h, "wxords").0, "{:?}", runs(&h, 0));

    // Off among bold letters, and what follows letters typed in a look of their own is like them.
    let mut h = harness();
    caret_before(&mut h, PLAIN_AT, "ones");
    assert_eq!(on(&h, "Bold"), Toggled::True);
    press(&mut h, "Bold");
    type_text(&mut h, "thin");
    key(&mut h, Modifiers::NONE, Key::ArrowLeft);
    assert_eq!(on(&h, "Bold"), Toggled::False, "among the letters typed");
    type_text(&mut h, "k");
    key(&mut h, CMD, Key::Enter);
    assert_eq!(page_text(&h, 0), PLAIN.replace("ones", "thiknones"));
    assert!(!run(&h, "thikn").0 && run(&h, "heavy").0 && run(&h, "ones").0, "{:?}", runs(&h, 0));
}

/// Size, underline, superscript and font go the same way, one beside the other.
#[test]
fn every_format_of_letters_can_be_typed() {
    let mut h = harness();
    caret_before(&mut h, PLAIN_AT, "words");
    for name in ["Increase font size", "Underline", "Italic"] {
        press(&mut h, name);
    }
    assert_eq!((control(&h, "Font size").value().as_deref(), on(&h, "Italic")), (Some("18"), Toggled::True));
    type_text(&mut h, "big");
    key(&mut h, CMD, Key::Enter);
    assert_eq!(page_text(&h, 0), PLAIN.replace("words", "bigwords"));
    assert_eq!((run(&h, "big").1, run(&h, "words").1), (18.0, 16.0));
    assert_eq!(lines(&h, 0), [("big".to_owned(), Decor { underline: true, strike: false })]);

    let mut h = harness();
    caret_before(&mut h, PLAIN_AT, "words");
    press(&mut h, "Superscript");
    assert_eq!(on(&h, "Superscript"), Toggled::True);
    type_text(&mut h, "12");
    press(&mut h, "Superscript");
    type_text(&mut h, "3");
    key(&mut h, CMD, Key::Enter);
    assert_eq!(page_text(&h, 0), PLAIN.replace("words", "¹²3words"));
}

/// The box's own Undo and Redo take the look of the typed letters along.
#[test]
fn undo_while_typing_keeps_the_looks() {
    let mut h = harness();
    caret_before(&mut h, PLAIN_AT, "words");
    press(&mut h, "Bold");
    type_text(&mut h, "bold");
    key(&mut h, CMD, Key::Z);
    assert_eq!(h.state().views[0].session.line_editor.as_ref().unwrap().text, PLAIN);
    key(&mut h, CMD | Modifiers::SHIFT, Key::Z);
    key(&mut h, CMD, Key::Enter);
    assert_eq!(page_text(&h, 0), PLAIN.replace("words", "boldwords"));
    assert!(run(&h, "bold").0 && !run(&h, "words").0, "{:?}", runs(&h, 0));
}

/// The alignment and the line spacing are the paragraph's with a caret and with a part of it selected. All of it is selected
/// with three clicks, and is then changed as a whole.
#[test]
fn the_paragraph_is_changed_as_a_whole() {
    let mut h = harness();
    caret_before(&mut h, ROWS_AT, "first");
    let steps = depth(&h);
    press(&mut h, "Bold");
    type_text(&mut h, "very ");
    key(&mut h, CMD, Key::Num2);
    assert_eq!(depth(&h), steps + 2, "what was typed is a step of its own");
    assert!(run(&h, "very").0 && !run(&h, "first").0, "{:?}", runs(&h, 1));
    key(&mut h, CMD, Key::E);
    assert_eq!((on(&h, "Center"), depth(&h)), (Toggled::True, steps + 3));
    select(&mut h, "second");
    key(&mut h, CMD, Key::R);
    assert_eq!((on(&h, "Align right"), depth(&h), selected(&h).as_str()), (Toggled::True, steps + 4, "second"));

    let mut h = harness();
    let p = at(&h, ROWS_AT, 1.0, 1.0);
    clicks(&mut h, p, 3);
    assert_eq!(selected(&h), ROWS.join("\n"));
    let steps = depth(&h);
    press(&mut h, "Bold");
    assert_eq!(depth(&h), steps + 1);
    assert!(runs(&h, 1).iter().all(|(_, bold, _)| *bold), "{:?}", runs(&h, 1));
}

/// The dialog called `name`.
fn dialog<'h>(h: &'h App, name: &'h str) -> egui_kittest::Node<'h> {
    h.get_by_role_and_label(Role::Dialog, name)
}

fn open(h: &App) -> bool {
    h.query_by_role(Role::Dialog).is_some()
}

/// What the control `label` of the dialog `name` says it has.
fn value(h: &App, name: &str, label: &str) -> String {
    field(h, name, label).value().unwrap_or_default()
}

/// The control `label` of the dialog `name`; the row it is in has the same name.
fn field<'h>(h: &'h App, name: &'h str, label: &str) -> egui_kittest::Node<'h> {
    let wanted = label.to_owned();
    let rows = [Role::Group, Role::Label];
    let node = dialog(h, name).query_all_by(move |n| n.label().as_deref() == Some(wanted.as_str()) && !rows.contains(&n.role())).next();
    node.unwrap_or_else(|| panic!("{name} has no {label:?}"))
}

/// Types `text` over what the box `label` of the dialog `name` has.
fn fill(h: &mut App, name: &str, label: &str, text: &str) {
    let field = field(h, name, label).rect();
    clicks(h, field.left_center() + egui::vec2(24.0, 0.0), 1);
    key(h, CMD, Key::A);
    type_text(h, text);
    key(h, Modifiers::NONE, Key::Tab);
}

fn choose(h: &mut App, name: &str, label: &str, option: &str) {
    field(h, name, label).click();
    h.run_steps(4);
    let wanted = option.to_owned();
    let listed = |n: &egui_kittest::Node<'_>| matches!(n.accesskit_node().role(), Role::ListBoxOption | Role::MenuItem | Role::TreeItem);
    h.query_all_by(move |n| n.label().as_deref() == Some(wanted.as_str())).find(listed).unwrap_or_else(|| panic!("no {option:?}")).click();
    h.run_steps(4);
}

fn answer(h: &mut App, name: &str, button: &str) {
    dialog(h, name).get_by_role_and_label(Role::Button, button).click();
    h.run_steps(6);
}

/// The Font dialog shows what the letters share, leaves the rest empty, and changes what was touched in it as one step.
#[test]
fn the_font_dialog_changes_what_is_touched() {
    let mut h = harness();
    let p = at(&h, PLAIN_AT, 0.4, 0.0);
    clicks(&mut h, p, 1);
    select(&mut h, "words and heavy");
    key(&mut h, CMD, Key::D);
    assert_eq!(value(&h, "Font", "Font size"), "16");
    assert!(["", "Mixed"].contains(&value(&h, "Font", "Font style").as_str()), "bold and not: {:?}", value(&h, "Font", "Font style"));
    let steps = depth(&h);
    fill(&mut h, "Font", "Font size", "20");
    field(&h, "Font", "Underline").click();
    h.run_steps(3);
    fill(&mut h, "Font", "Character spacing", "1.5");
    assert_eq!(depth(&h), steps, "nothing yet");
    answer(&mut h, "Font", "OK");
    assert_eq!((depth(&h), open(&h), selected(&h).as_str()), (steps + 1, false, "words and heavy"));
    assert_eq!((run(&h, "words"), run(&h, "heavy")), ((false, 20.0), (true, 20.0)), "bold letters stay bold, the others not");
    assert_eq!(run(&h, "Plain"), (false, 16.0));
    assert!(lines(&h, 0).iter().all(|(_, decor)| decor.underline));
    assert_eq!(page_text(&h, 0), PLAIN);
    assert!(h.execute("edit.undo"));
    h.run_steps(4);
    assert_eq!((run(&h, "words").1, lines(&h, 0)), (16.0, vec![]), "one step back");
}

/// Cancel and Escape change nothing, and OK without a change is no step.
#[test]
fn the_dialogs_change_nothing_when_nothing_is_picked() {
    for name in ["Font", "Paragraph"] {
        for how in ["Cancel", "Escape", "OK"] {
            let mut h = harness();
            let p = at(&h, ROWS_AT, 0.4, 0.0);
            clicks(&mut h, p, 1);
            select(&mut h, "second row");
            let (steps, was) = (depth(&h), runs(&h, 1));
            assert!(h.execute(if name == "Font" { "text.font" } else { "text.paragraph" }));
            h.run_steps(4);
            if how != "OK" {
                fill(&mut h, name, "Character spacing", "4");
            }
            if how == "Escape" {
                key(&mut h, Modifiers::NONE, Key::Escape)
            } else {
                answer(&mut h, name, how)
            }
            assert!(!open(&h), "{name}, {how}");
            assert_eq!((depth(&h), runs(&h, 1), selected(&h).as_str()), (steps, was, "second row"), "{name}, {how}");
        }
    }
}

/// At a caret the Font dialog is for what is typed next.
#[test]
fn the_font_dialog_at_a_caret_is_for_what_is_typed() {
    let mut h = harness();
    caret_before(&mut h, PLAIN_AT, "words");
    let steps = depth(&h);
    control(&h, "Bold").focus();
    h.run_steps(1);
    assert!(h.execute("text.font"));
    h.run_steps(4);
    choose(&mut h, "Font", "Font style", "Bold italic");
    fill(&mut h, "Font", "Font size", "22");
    answer(&mut h, "Font", "OK");
    assert_eq!((depth(&h), on(&h, "Bold"), control(&h, "Font size").value().as_deref()), (steps, Toggled::True, Some("22")));
    type_text(&mut h, "big ");
    key(&mut h, CMD, Key::Enter);
    assert_eq!((run(&h, "big"), run(&h, "words").1, depth(&h)), ((true, 22.0), 16.0, steps + 1));
}

/// ⌘D is the Font dialog in a text, and the document's properties anywhere else.
#[test]
fn command_d_is_the_font_dialog_only_in_a_text() {
    let mut h = harness();
    key(&mut h, CMD, Key::D);
    assert!(open(&h) && h.query_by_role_and_label(Role::Dialog, "Font").is_none());
    key(&mut h, Modifiers::NONE, Key::Escape);
    let p = at(&h, PLAIN_AT, 0.4, 0.0);
    clicks(&mut h, p, 1);
    key(&mut h, CMD, Key::D);
    dialog(&h, "Font");
}

/// The Paragraph dialog is for all of the paragraph, whatever is selected: its values, and its change.
#[test]
fn the_paragraph_dialog_is_for_the_whole_paragraph() {
    let mut h = harness();
    let p = at(&h, ROWS_AT, 0.4, 0.0);
    clicks(&mut h, p, 1);
    select(&mut h, "second");
    assert!(h.execute("text.font"));
    h.run_steps(4);
    fill(&mut h, "Font", "Character spacing", "2");
    answer(&mut h, "Font", "OK");
    assert!(h.execute("text.paragraph"));
    h.run_steps(4);
    assert_eq!(value(&h, "Paragraph", "Alignment"), "Align left");
    assert!(["", "Mixed"].contains(&value(&h, "Paragraph", "Character spacing").as_str()), "2 and 0");
    assert_eq!(value(&h, "Paragraph", "Line spacing"), "1.13", "18 points for letters of 16");
    let off = field(&h, "Paragraph", "Paragraph spacing").accesskit_node().is_disabled();
    assert!(off, "{:?} {:?}", h.state().session.docs()[0].paragraph_form(0, 1), h.state().session.docs()[0].text_blocks(0)[1]);
    assert!(dialog(&h, "Paragraph").query_by_label("Paragraph spacing is for text boxes with several paragraphs.").is_some());
    let steps = depth(&h);
    choose(&mut h, "Paragraph", "Alignment", "Justify");
    fill(&mut h, "Paragraph", "Line spacing", "1.5");
    answer(&mut h, "Paragraph", "OK");
    assert_eq!((depth(&h), selected(&h).as_str(), on(&h, "Justify")), (steps + 1, "second", Toggled::True));
    let doc = &h.state().session.docs()[0];
    let form = doc.paragraph_form(0, 1).unwrap();
    assert_eq!((form.align, form.line_spacing.map(|times| (times * 100.0).round())), (Some(halopdf_engine::TextAlign::Justify), Some(150.0)));
    let (block, all) = (doc.text_blocks(0).remove(1), doc.text_lines(0));
    let second = block.editor_text.find("second").unwrap();
    let spacing = |range| block.format_of(&all, &block.editor_text, range).char_spacing;
    assert_eq!((spacing(second..second + 6), spacing(0..3)), (Some(2.0), Some(0.0)), "what wasn't touched stays");
    assert!(h.execute("edit.undo"));
    h.run_steps(4);
    assert_eq!(h.state().session.docs()[0].paragraph_form(0, 1).unwrap().line_spacing, Some(1.125));
}

/// The dialogs are on the corners of their groups in the ribbon and in the menu of the text. Without a text they are off.
#[test]
fn the_dialogs_are_found_in_the_ribbon_and_the_menu() {
    let mut h = harness();
    for name in ["Font settings", "Paragraph settings"] {
        assert!(control(&h, name).accesskit_node().is_disabled(), "{name}");
    }
    let p = at(&h, ROWS_AT, 2.0, 0.0);
    clicks(&mut h, p, 1);
    for (corner, row, name) in [("Font settings", "Font…", "Font"), ("Paragraph settings", "Paragraph…", "Paragraph")] {
        press(&mut h, corner);
        dialog(&h, name);
        answer(&mut h, name, "Cancel");
        h.hover_at(p);
        h.step();
        h.event(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Secondary, pressed: true, modifiers: Modifiers::NONE });
        h.step();
        h.event(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Secondary, pressed: false, modifiers: Modifiers::NONE });
        h.run_steps(4);
        let row = h.query_all_by_label(row).find(|n| n.accesskit_node().role() == Role::MenuItem).map(|n| n.rect().center());
        let row = row.expect("a row of the menu");
        clicks(&mut h, row, 1);
        dialog(&h, name);
        answer(&mut h, name, "Cancel");
        assert!(h.state().views[0].session.line_editor.is_some(), "the text is still open");
    }
}

/// Added text has one format for all of it. What it can't have is off and says so; the rest is one step.
#[test]
fn added_text_takes_what_it_can() {
    let mut h = harness();
    h.state_mut().quick_tool = halopdf_ui_egui::QuickTool::AddText;
    h.run_steps(2);
    let p = at(&h, (200.0, 60.0, 16.0), 0.0, 0.0);
    clicks(&mut h, p, 1);
    type_text(&mut h, "New");
    assert!(h.execute("text.font"));
    h.run_steps(4);
    assert!(field(&h, "Font", "Underline").accesskit_node().is_disabled());
    assert!(dialog(&h, "Font").query_by_label("Added text can't be underlined or struck through yet").is_some(), "it says why");
    choose(&mut h, "Font", "Font style", "Bold");
    fill(&mut h, "Font", "Font size", "30");
    answer(&mut h, "Font", "OK");
    let style = &h.state().views[0].session.content.draft.as_ref().expect("still open").style;
    assert_eq!((style.bold, style.size), (true, 30.0));
    assert_eq!(shown_notice(&h), None);
}

/// The picture at the foot of a dialog comes without a change of the document.
#[test]
fn the_dialogs_show_what_they_do() {
    let mut h = harness();
    let p = at(&h, MIXED_AT, 0.4, 0.0);
    clicks(&mut h, p, 1);
    select(&mut h, "编辑");
    let generation = h.state().session.docs()[0].edit_generation();
    for (command, name) in [("text.font", "Font"), ("text.paragraph", "Paragraph")] {
        assert!(h.execute(command));
        wait_until(&mut h, "the picture", halopdf_ui_egui::HaloPdfApp::format_sample_shown);
        fill(&mut h, name, "Character spacing", "5");
        answer(&mut h, name, "Cancel");
    }
    let doc = &h.state().session.docs()[0];
    assert_eq!((doc.edit_generation(), doc.dirty), (generation, false));
}
