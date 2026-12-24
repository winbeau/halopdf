//! Format painter, Clear formatting, the font list and the pane beside them: what a user does to give text the look of other
//! text, one step each, and what the page shows before anything is picked.

use egui::accesskit::{Role, Toggled};
use egui::{Key, Modifiers, Pos2};
use egui_kittest::kittest::{NodeT, Queryable};
use halopdf_engine::{AddedText, Edit};
use halopdf_ui_egui::QuickTool;

use super::text_format::{
    App, CMD, MIXED, MIXED_AT, PLAIN_AT, ROWS, ROWS_AT, at, clicks, control, depth, font, harness, key, lines, on, press, run, select, selected,
};
use crate::support::{AppHarness as _, shown_notice, wait_until};

const PAINTER: &str = "Format painter";
const SHIFT_CMD: Modifiers = Modifiers { shift: true, ..CMD };

/// Drags the pointer from `from` to `to` with the button held.
fn drag(h: &mut App, from: Pos2, to: Pos2) {
    for _ in 0..12 {
        h.step();
    }
    h.hover_at(from);
    h.run_steps(2);
    h.drag_at(from);
    h.run_steps(2);
    for part in 1..=5 {
        h.hover_at(from + (to - from) * (part as f32 / 5.0));
        h.run_steps(1);
    }
    h.drop_at(to);
    h.run_steps(6);
}

/// Opens the paragraph at `place` and selects `word` in it.
fn open_and_select(h: &mut App, place: (f64, f64, f64), word: &str) {
    let p = at(h, place, 1.0, 0.0);
    clicks(h, p, 1);
    select(h, word);
}

fn painting(h: &App) -> bool {
    on(h, PAINTER) == Toggled::True
}

/// The text of all paragraphs of the first page, without the breaks of their rows.
fn all_text(h: &App) -> String {
    h.state().session.docs()[0].text_blocks(0).iter().map(|b| b.editor_text.replace('\n', " ") + "|").collect()
}

/// One press of the button paints once: the letters dragged over take the format, in one step, and the brush is down.
#[test]
fn a_press_paints_once() {
    let mut h = harness();
    let was = all_text(&h);
    assert!(control(&h, PAINTER).accesskit_node().is_disabled(), "there is no text to take a format from");
    open_and_select(&mut h, PLAIN_AT, "heavy");
    let steps = depth(&h);
    press(&mut h, PAINTER);
    assert!(painting(&h));
    assert_eq!((selected(&h).as_str(), depth(&h)), ("heavy", steps), "taking a format changes nothing");
    // Over the closed paragraph below, from its second row on: it isn't moved.
    let (from, to) = (at(&h, ROWS_AT, 0.0, 1.0), at(&h, ROWS_AT, 7.0, 1.0));
    drag(&mut h, from, to);
    let painted = selected(&h);
    assert!(painted.starts_with("so that") && !painted.contains('\n'), "{painted:?}");
    assert_eq!((depth(&h), painting(&h)), (steps + 1, false));
    assert_eq!((run(&h, "so that").0, run(&h, "The first").0, run(&h, "and the third").0), (true, false, false));
    assert_eq!(all_text(&h), was);
    h.execute("edit.undo");
    h.run_steps(4);
    assert!(!run(&h, "so that").0, "one step back");
}

/// Two quick presses keep the brush in hand: over the same paragraph, over another one, on a word that is clicked. Escape
/// puts it down and leaves the text open, and so does another press.
#[test]
fn two_presses_keep_the_brush_until_it_is_put_down() {
    let mut h = harness();
    open_and_select(&mut h, PLAIN_AT, "heavy");
    let steps = depth(&h);
    let brush = control(&h, PAINTER).rect().center();
    clicks(&mut h, brush, 2);
    assert!(painting(&h));
    // In the text the format is from.
    let (from, to) = (at(&h, PLAIN_AT, 0.0, 0.0), at(&h, PLAIN_AT, 2.4, 0.0));
    drag(&mut h, from, to);
    assert!(run(&h, "Plain").0 && painting(&h), "{:?}", selected(&h));
    // A word that is clicked.
    let p = at(&h, MIXED_AT, 2.0, 0.0);
    clicks(&mut h, p, 1);
    assert_eq!(selected(&h), "Word");
    let p = at(&h, ROWS_AT, 1.0, 0.0);
    clicks(&mut h, p, 1);
    assert_eq!((selected(&h).as_str(), depth(&h), painting(&h)), ("The", steps + 3, true));
    key(&mut h, Modifiers::NONE, Key::Escape);
    assert!(!painting(&h) && h.state().views[0].session.line_editor.is_some(), "Escape puts the brush down and no more");
    let p = at(&h, ROWS_AT, 1.0, 2.0);
    clicks(&mut h, p, 1);
    assert_eq!(depth(&h), steps + 3, "a click is a click again");

    // Slower presses turn it on and off.
    select(&mut h, "third");
    press(&mut h, PAINTER);
    for _ in 0..20 {
        h.step();
    }
    press(&mut h, PAINTER);
    assert!(!painting(&h));
    // Typing isn't painting.
    press(&mut h, PAINTER);
    h.event(egui::Event::Text("x".into()));
    h.run_steps(4);
    assert!(!painting(&h));
}

/// All of a paragraph is taken with its size, and a click then paints all of another one.
#[test]
fn all_of_a_paragraph_paints_all_of_another() {
    let mut h = harness();
    let p = at(&h, MIXED_AT, 0.4, 0.0);
    clicks(&mut h, p, 1);
    clicks(&mut h, p, 3);
    assert_eq!(selected(&h), MIXED);
    press(&mut h, PAINTER);
    let steps = depth(&h);
    let p = at(&h, ROWS_AT, 3.0, 1.0);
    clicks(&mut h, p, 1);
    assert_eq!(depth(&h), steps + 1);
    let words = selected(&h).replace('\n', " ");
    assert_eq!(words.split_whitespace().collect::<Vec<_>>(), ROWS.join(" ").split_whitespace().collect::<Vec<_>>());
    assert_eq!(control(&h, "Font size").value().as_deref(), Some("20"));
}

/// The keys copy a format and paste it, only in the text being edited, and a paste of what is there already is no step.
#[test]
fn keys_copy_and_paste_the_format() {
    let mut h = harness();
    open_and_select(&mut h, PLAIN_AT, "words");
    key(&mut h, SHIFT_CMD, Key::V);
    assert_eq!(shown_notice(&h).as_deref(), Some("Copy the format of some text first."));
    press(&mut h, "Underline");
    select(&mut h, "words");
    press(&mut h, "Increase font size");
    key(&mut h, SHIFT_CMD, Key::C);
    let steps = depth(&h);
    let p = at(&h, ROWS_AT, 1.0, 0.0);
    clicks(&mut h, p, 1);
    select(&mut h, "second row");
    key(&mut h, SHIFT_CMD, Key::V);
    assert_eq!((depth(&h), run(&h, "second row").1, selected(&h).as_str()), (steps + 1, 18.0, "second row"));
    let block = h.state().session.docs()[0].text_blocks(0).iter().position(|b| b.text.contains("second")).unwrap();
    assert_eq!(lines(&h, block).iter().map(|(text, _)| text.as_str()).collect::<Vec<_>>(), ["second row"]);
    key(&mut h, SHIFT_CMD, Key::V);
    assert_eq!(depth(&h), steps + 1, "it has the format already");
}

/// Added text takes what it can of a format and gives its own.
#[test]
fn added_text_is_painted_too() {
    let mut h = harness();
    let id = h.state().views[0].id;
    let text = AddedText { rect: [200.0, 125.0, 380.0, 145.0], text: "Added".into(), size: 12.0, ..Default::default() };
    h.state_mut().session.apply(id, Edit::AddText { page: 0, text }).unwrap();
    h.run_steps(6);
    let added = |h: &App| match &h.state().session.docs()[0].added()[0].content {
        halopdf_engine::AddedContent::Text(text) => text.clone(),
        other => panic!("{other:?}"),
    };
    open_and_select(&mut h, PLAIN_AT, "heavy");
    let steps = depth(&h);
    press(&mut h, PAINTER);
    let p = at(&h, (200.0, 130.0, 12.0), 0.8, 0.0);
    clicks(&mut h, p, 1);
    // In the very font of the page the format is from, which is bold by itself.
    let bold = h.state().session.docs()[0].text_lines(0).iter().find(|line| line.text.contains("heavy")).unwrap().font.clone();
    assert_eq!((added(&h).size, added(&h).font_resource, depth(&h), painting(&h)), (16.0, Some(bold), steps + 1, false));
    assert!(h.state().views[0].session.content.draft.is_none(), "it doesn't open for typing");
}

/// Clear formatting takes everything off the selected letters in one step, and says so when there is nothing.
#[test]
fn clear_formatting_leaves_the_letters_as_the_rest() {
    let mut h = harness();
    let p = at(&h, ROWS_AT, 1.0, 0.0);
    clicks(&mut h, p, 1);
    let was = all_text(&h);
    select(&mut h, "second row");
    for name in ["Bold", "Italic", "Underline", "Strikethrough", "Increase font size"] {
        press(&mut h, name);
    }
    let steps = depth(&h);
    press(&mut h, "Clear formatting");
    assert_eq!((depth(&h), selected(&h).as_str()), (steps + 1, "second row"));
    for name in ["Bold", "Italic", "Underline", "Strikethrough"] {
        assert_eq!(on(&h, name), Toggled::False, "{name}");
    }
    assert_eq!((control(&h, "Font size").value().as_deref(), font(&h).as_deref()), (Some("16"), Some("Helvetica")));
    assert_eq!(all_text(&h), was);
    press(&mut h, "Clear formatting");
    assert_eq!(depth(&h), steps + 1);
    assert_eq!(shown_notice(&h).as_deref(), Some("This text has no formatting to clear."));

    // With a caret, all of the paragraph: the bold words of the first one take the font of the others.
    let p = at(&h, PLAIN_AT, 1.0, 0.0);
    clicks(&mut h, p, 1);
    press(&mut h, "Clear formatting");
    assert!(!run(&h, "heavy").0);
    // Superscripts are letters again.
    select(&mut h, "words");
    press(&mut h, "Superscript");
    assert!(!all_text(&h).contains("words"));
    press(&mut h, "Clear formatting");
    assert!(all_text(&h).contains("words"), "{}", all_text(&h));
}

/// Opens the list of the font box once the installed fonts are known. `false` on a machine without any; a Mac has some.
fn open_fonts(h: &mut App) -> bool {
    wait_until(h, "the installed fonts", |app| !app.installed_fonts_pending());
    h.run_steps(4);
    let field = control(h, "Font").rect();
    clicks(h, field.right_center() - egui::vec2(8.0, 0.0), 1);
    let listed = options(h);
    assert!(listed.len() > 4, "the list is open: {listed:?}");
    assert!(listed.len() > 8 || !cfg!(target_os = "macos"), "{listed:?}");
    listed.len() > 8
}

fn options(h: &App) -> Vec<(String, egui::Rect)> {
    h.query_all_by_role(Role::TreeItem).filter_map(|n| Some((n.accesskit_node().label()?, n.rect()))).collect()
}

/// What a preview has to leave alone: the document, and the text being typed.
fn state(h: &App) -> (usize, u64, bool, String, Option<String>) {
    let doc = &h.state().session.docs()[0];
    let typed = h.state().views[0].session.line_editor.as_ref().map(|ed| ed.text.clone());
    (doc.undo_depth(), doc.edit_generation(), doc.dirty, all_text(h), typed)
}

fn type_in(h: &mut App, text: &str) {
    for letter in text.chars() {
        h.event(egui::Event::Text(letter.into()));
        h.run_steps(3);
    }
}

/// The font list, opened by its arrow, filters by what is typed, which goes nowhere else. It shows on the page what it is on,
/// by pointer and by arrow key, and takes it back with Escape. The document knows nothing of it until a font is picked, which
/// is one step and puts the family above the others the next time.
#[test]
fn the_font_list_previews_on_the_page_and_a_pick_is_one_step() {
    let mut h = harness();
    open_and_select(&mut h, PLAIN_AT, "words");
    let before = state(&h);
    if !open_fonts(&mut h) {
        eprintln!("skipping: no fonts are installed here");
        return;
    }
    let previewed = |h: &App| h.state().views[0].font_previewed();
    let names = |h: &App| options(h).into_iter().map(|(name, _)| name).collect::<Vec<_>>();
    assert!(!previewed(&h));
    // Typed right after the arrow was pressed. A Mac has these families.
    let (typed, family) = ("Georg", "Georgia");
    type_in(&mut h, typed);
    assert_eq!(state(&h), before, "what is typed filters the list, and is not typed in the text");
    let Some((_, rect)) = options(&h).into_iter().find(|(name, _)| name == family) else {
        assert_ne!(std::env::consts::OS, "macos", "{:?}", names(&h));
        eprintln!("skipping: {family} is not installed here");
        return;
    };
    assert!(names(&h).iter().all(|name| name.contains("Georg")), "the others are gone: {:?}", names(&h));

    h.hover_at(rect.center());
    wait_until(&mut h, "the preview", |app| app.views[0].font_previewed());
    assert_eq!(state(&h), before, "nothing is changed, and nothing is to be saved or undone");
    key(&mut h, Modifiers::NONE, Key::Escape);
    h.hover_at(egui::pos2(1500.0, 900.0));
    h.run_steps(6);
    assert!(!previewed(&h), "Escape shows the page as it is");
    assert_eq!(state(&h), before);

    // With the list the query goes: the box has the name of the font again, and the list all families. What is typed then
    // takes the place of the name.
    assert!(options(&h).is_empty(), "Escape closes the list: {:?}", names(&h));
    assert_eq!(font(&h).as_deref(), Some("Helvetica"));
    assert!(open_fonts(&mut h), "{:?}", names(&h));
    assert!(names(&h).iter().any(|name| !name.contains(typed)), "{:?}", names(&h));
    h.hover_at(egui::pos2(1500.0, 900.0));
    type_in(&mut h, typed);
    assert!(names(&h).iter().all(|name| name.contains(typed)), "{:?}", names(&h));

    // By the keys alone from here on: the page shows the match they are on, which Enter takes.
    wait_until(&mut h, "the preview by key", |app| app.views[0].font_previewed());
    key(&mut h, Modifiers::NONE, Key::ArrowDown);
    assert!(previewed(&h));
    assert_eq!(state(&h), before);
    key(&mut h, Modifiers::NONE, Key::Enter);
    h.run_steps(6);
    let after = state(&h);
    assert_eq!((after.0, &after.3, &after.4), (before.0 + 1, &before.3, &before.4), "one step, the same text");
    assert!(font(&h).is_some_and(|name| name.starts_with(family)), "{:?}", font(&h));
    assert_eq!(selected(&h), "words", "and the letters are still selected");
    wait_until(&mut h, "the page itself", |app| !app.views[0].font_previewed());
    assert_eq!(h.state().settings_snapshot().recent.recent_fonts.unwrap(), [family]);

    // Above the others now.
    assert!(open_fonts(&mut h));
    assert!(h.query_by_label("Recently Used Fonts").is_some());
    assert_eq!(options(&h)[0].0, family);
    key(&mut h, Modifiers::NONE, Key::Escape);
    h.execute("edit.undo");
    h.run_steps(4);
    assert_eq!((state(&h).0, &state(&h).3), (before.0, &before.3));
}

/// A name typed in part and left there changes nothing, and is no font that was used.
#[test]
fn a_font_name_typed_in_part_is_not_a_recent_one() {
    let mut h = harness();
    open_and_select(&mut h, PLAIN_AT, "words");
    let before = state(&h);
    open_fonts(&mut h);
    type_in(&mut h, "Georg");
    let p = at(&h, PLAIN_AT, 1.0, 0.0);
    clicks(&mut h, p, 1);
    assert!(options(&h).is_empty(), "a press in the text closes the list");
    assert_eq!(state(&h), before);
    assert_eq!(h.state().settings_snapshot().recent.recent_fonts.unwrap(), Vec::<String>::new());
    assert_eq!(font(&h).as_deref(), Some("Helvetica"));
}

/// A family with a Chinese name is found by that and by its English one, whatever the interface speaks.
#[test]
fn a_chinese_family_is_found_by_both_its_names() {
    let mut h = harness();
    open_and_select(&mut h, PLAIN_AT, "words");
    if !open_fonts(&mut h) {
        eprintln!("skipping: no fonts are installed here");
        return;
    }
    let mut found = Vec::new();
    for typed in ["Songti", "宋体"] {
        if typed != "Songti" {
            key(&mut h, CMD, Key::A);
        }
        type_in(&mut h, typed);
        found.push(options(&h).into_iter().map(|(name, _)| name).collect::<Vec<_>>());
    }
    if cfg!(target_os = "macos") {
        assert!(!found[0].is_empty() && found[1].iter().any(|name| found[0].contains(name)), "{found:?}");
    }
}

/// Eight families are kept, the last one first, through a restart.
#[test]
fn eight_recent_families_are_kept() {
    let mut h = harness();
    let mut settings = halopdf_ui_egui::settings::HaloPdfSettings::default();
    settings.recent.recent_fonts = Some((0..12).map(|i| format!("Family {i}")).collect());
    h.state_mut().apply_settings(&settings);
    let kept = h.state().settings_snapshot().recent.recent_fonts.unwrap();
    assert_eq!(kept, (0..8).map(|i| format!("Family {i}")).collect::<Vec<_>>());
}

/// The pane beside the page has the numbers the ribbon has no room for, each typed in one step, and nothing the ribbon has.
/// The buttons at the corners of the Font and Paragraph groups open it.
#[test]
fn the_pane_has_what_the_ribbon_has_not() {
    let mut h = harness();
    let p = at(&h, ROWS_AT, 1.0, 0.0);
    clicks(&mut h, p, 1);
    h.state_mut().set_option(&egui::Context::default(), "left", "closed").unwrap();
    h.run_steps(4);
    assert!(h.query_all_by_label("Spacing and scale").next().is_none());
    for group in ["Font settings", "Paragraph settings"] {
        press(&mut h, group);
        assert!(h.query_all_by_label("Spacing and scale").next().is_some(), "{group}");
        assert!(h.state().views[0].session.line_editor.is_some(), "{group}: the text stays open");
    }
    // The pane is at the right edge of the window, below the ribbon.
    let pane = h.query_all_by_label("Spacing and scale").next().unwrap().rect().left() - 4.0;
    let numbers: Vec<(String, egui::Rect)> =
        h.query_all_by_role(Role::SpinButton).filter_map(|n| Some((n.accesskit_node().label()?, n.rect()))).collect();
    let own: Vec<&str> = numbers.iter().filter(|(_, r)| r.left() > pane && r.top() > 160.0).map(|(name, _)| name.as_str()).collect();
    assert_eq!(own, ["Line spacing", "Paragraph spacing", "Horizontal scale", "Character spacing"]);
    for (name, typed, wide) in
        [("Character spacing", "1.5", true), ("Horizontal scale", "120", true), ("Paragraph spacing", "7", false), ("Line spacing", "1.7", false)]
    {
        let before = (depth(&h), h.state().session.docs()[0].text_blocks(0));
        let field = h.query_all_by_role_and_label(Role::SpinButton, name).last().unwrap().rect().center();
        clicks(&mut h, field, 1);
        key(&mut h, CMD, Key::A);
        h.event(egui::Event::Text(typed.into()));
        h.run_steps(2);
        key(&mut h, Modifiers::NONE, Key::Enter);
        h.run_steps(4);
        assert_eq!(depth(&h), before.0 + 1, "{name}");
        let is = h.state().session.docs()[0].text_blocks(0);
        assert!(!wide || is != before.1, "{name} changes the page");
    }
}

/// Everything the pane had twice is in the ribbon and works from there.
#[test]
fn what_left_the_pane_works_from_the_ribbon() {
    let format = |h: &App, word: &str| {
        let doc = &h.state().session.docs()[0];
        let blocks = doc.text_blocks(0);
        let block = blocks.iter().find(|b| b.editor_text.contains(word)).unwrap_or_else(|| panic!("no {word}"));
        let at = block.editor_text.find(word).unwrap();
        block.format_of(&doc.text_lines(0), &block.editor_text, at..at + word.len())
    };
    let mut h = harness();
    open_and_select(&mut h, ROWS_AT, "second row");
    for name in ["Bold", "Italic", "Underline"] {
        press(&mut h, name);
        assert_eq!(on(&h, name), Toggled::True, "{name}");
    }
    let is = format(&h, "second row");
    assert_eq!((is.bold, is.italic, is.underline), (Some(true), Some(true), Some(true)));
    press(&mut h, "Increase font size");
    assert_eq!(format(&h, "second row").size, Some(18.0));
    // The colour opens the picker; its answer is what `recolour` has tests for.
    press(&mut h, "Text color");
    assert!(h.query_all_by_role(Role::Dialog).next().is_some(), "the colour picker");
    key(&mut h, Modifiers::NONE, Key::Escape);
    for (name, plain) in [("Superscript", "third"), ("Subscript", "first")] {
        select(&mut h, plain);
        press(&mut h, name);
        assert!(!all_text(&h).contains(plain), "{name}");
    }
    let mut h = harness();
    let p = at(&h, ROWS_AT, 1.0, 0.0);
    clicks(&mut h, p, 1);
    for name in ["Align right", "Center", "Align left"] {
        press(&mut h, name);
        assert_eq!(on(&h, name), Toggled::True, "{name}");
    }
    // A standard font from the list.
    let field = control(&h, "Font").rect();
    wait_until(&mut h, "the installed fonts", |app| !app.installed_fonts_pending());
    h.run_steps(4);
    clicks(&mut h, field.right_center() - egui::vec2(8.0, 0.0), 1);
    let listed = options(&h);
    let times = listed.iter().find(|(name, _)| name == "Times").unwrap_or_else(|| panic!("a standard font: {listed:?}")).clone();
    clicks(&mut h, times.1.center(), 1);
    assert_eq!(font(&h).as_deref(), Some("Times"));
}

/// Nothing the app can't do yet has a place among the controls for text.
#[test]
fn lists_that_do_not_work_yet_are_not_offered() {
    let mut h = harness();
    let p = at(&h, ROWS_AT, 1.0, 0.0);
    clicks(&mut h, p, 1);
    press(&mut h, "Font settings");
    for name in ["Bulleted list", "Numbered list", "Planned"] {
        assert!(h.query_by_label(name).is_none(), "{name}");
    }
    let mut h = harness();
    assert!(h.execute("edit.text"));
    h.run_steps(4);
    assert_eq!(h.state().quick_tool, QuickTool::AddText);
    let numbers = h.query_all_by_role(Role::SpinButton).filter_map(|n| n.accesskit_node().label()).filter(|name| name.contains("spacing"));
    assert_eq!(numbers.collect::<Vec<_>>(), ["Character spacing"], "added text has the space between its letters alone");
}

/// What the tooltip of `name` in the ribbon says.
fn tooltip(h: &mut App, name: &str) -> String {
    let at = control(h, name).rect().center();
    h.hover_at(at);
    h.run_steps(30);
    let said: Vec<String> = h.query_all_by(|n| matches!(n.role(), Role::Tooltip | Role::Label)).filter_map(|n| n.accesskit_node().label()).collect();
    h.hover_at(egui::pos2(800.0, 900.0));
    h.run_steps(10);
    said.join("|")
}

/// A button for the text that a key does the same as says so after its name, as in Word: "Strikethrough (⇧⌘X)". What the
/// buttons that run a command say is walked through where their commands are known (`chrome/reach_tests.rs`).
#[test]
fn the_buttons_for_the_text_say_their_keys() {
    let mut h = harness();
    open_and_select(&mut h, PLAIN_AT, "words");
    for (name, keys) in [
        (PAINTER, "⇧⌘C"),
        ("Bold", "⌘B"),
        ("Italic", "⌘I"),
        ("Underline", "⌘U"),
        ("Strikethrough", "⇧⌘X"),
        ("Increase font size", "⇧⌘."),
        ("Decrease font size", "⇧⌘,"),
        ("Align left", "⌘L"),
        ("Center", "⌘E"),
        ("Align right", "⌘R"),
        ("Justify", "⌘J"),
    ] {
        let said = tooltip(&mut h, name);
        assert!(said.contains(&format!("{name} ({keys})")), "{name}: {said}");
    }
}
