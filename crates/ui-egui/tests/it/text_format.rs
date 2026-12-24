//! Formatting the text of a page as in Word: the ribbon shows what the selected letters have, keys and buttons change it
//! in one step each, and clicks and arrows take words and paragraphs.

use egui::accesskit::{Role, Toggled};
use egui::{Key, Modifiers, Pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use halopdf_engine::Decor;
use halopdf_ui_egui::{HaloPdfApp, QuickTool};

use crate::support::apps::new_app;
use crate::support::{AppHarness as _, drive, shown_notice};

pub(super) type App = Harness<'static, HaloPdfApp>;

pub(super) const PLAIN: &str = "Plain words and heavy ones end";
pub(super) const ROWS: [&str; 3] = ["The first row of this paragraph is long", "so that its second row goes on down here", "and the third one ends."];
pub(super) const MIXED: &str = "用Word编辑文档，很快。";
/// Where each paragraph starts, and its size.
pub(super) const PLAIN_AT: (f64, f64, f64) = (30.0, 250.0, 16.0);
pub(super) const ROWS_AT: (f64, f64, f64) = (30.0, 200.0, 16.0);
pub(super) const MIXED_AT: (f64, f64, f64) = (30.0, 100.0, 20.0);

/// Three pages of 400 × 300 points; the first has a row with a bold part, a paragraph of three rows, and a row of Chinese
/// and Latin letters in a font whose Chinese letters are as wide as they are high.
pub(super) fn document() -> Vec<u8> {
    let codes: String = (1..=MIXED.chars().count()).map(|i| format!("{i:04X}")).collect();
    let unicode: String = MIXED.chars().enumerate().map(|(i, c)| format!("<{:04X}> <{:04X}>\n", i + 1, u32::from(c))).collect();
    let cmap = format!(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n{} beginbfchar\n{unicode}endbfchar\nendcmap\nend\nend",
        MIXED.chars().count()
    );
    let (plain, rows, mixed) = (PLAIN_AT, ROWS_AT, MIXED_AT);
    let body = format!(
        "BT /F1 {} Tf {} {} Td (Plain words and ) Tj /F2 {} Tf (heavy ones) Tj /F1 {} Tf ( end) Tj ET\n\
         BT /F1 {} Tf 18 TL {} {} Td ({}) Tj T* ({}) Tj T* ({}) Tj ET\n\
         BT /F3 {} Tf {} {} Td <{codes}> Tj ET",
        plain.2, plain.0, plain.1, plain.2, plain.2, rows.2, rows.0, rows.1, ROWS[0], ROWS[1], ROWS[2], mixed.2, mixed.0, mixed.1
    );
    let page = |contents: &str| format!("<< /Type /Page /Parent 2 0 R {contents} /Resources << /Font << /F1 6 0 R /F2 7 0 R /F3 8 0 R >> >> >>");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 /MediaBox [0 0 400 300] >>".to_owned(),
        page("/Contents 9 0 R"),
        page(""),
        page(""),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".to_owned(),
        "<< /Type /Font /Subtype /Type0 /BaseFont /Song /Encoding /Identity-H /DescendantFonts [10 0 R] /ToUnicode 11 0 R >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{body}\nendstream", body.len()),
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Song /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /DW 1000 /W [2 [560 560 560 560]] >>"
            .to_owned(),
        format!("<< /Length {} >>\nstream\n{cmap}\nendstream", cmap.len()),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{object}\nendobj\n", i + 1).bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    offsets.iter().for_each(|at| out.extend(format!("{at:010} 00000 n \n").bytes()));
    out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).bytes());
    out
}

/// The document with Edit text on; the keys are a Mac's.
pub(super) fn harness() -> App {
    harness_of(document())
}

/// The file `bytes` with Edit text on.
pub(super) fn harness_of(bytes: Vec<u8>) -> App {
    let mut h = opened(bytes);
    assert!(h.execute("edit.edit_text"));
    crate::support::open_tools(h.state_mut());
    h.run_steps(4);
    h
}

/// The file `bytes` as it opens.
pub(super) fn opened(bytes: Vec<u8>) -> App {
    let mut h = Harness::builder().with_size(egui::vec2(1600.0, 1000.0)).with_step_dt(0.05).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "text.pdf", None, bytes).unwrap();
        app
    });
    craft::ui::testing::windows::set_os(&h.ctx, craft::host::target::Os::Mac);
    h.run_steps(4);
    h
}

/// The screen point `x` letters' heights to the right of where a paragraph starts, on its row `row`.
pub(super) fn at(h: &App, (left, base, size): (f64, f64, f64), x: f64, row: f64) -> Pos2 {
    let r = h.state().views[0].page_screen_rect(0).expect("on screen");
    let scale = f64::from(r.width()) / 400.0;
    let (px, py) = (left + x * size, 300.0 - (base - row * 18.0 + 0.3 * size));
    r.min + egui::vec2((px * scale) as f32, (py * scale) as f32)
}

pub(super) fn clicks(h: &mut App, at: Pos2, count: usize) {
    // Apart from the clicks before.
    for _ in 0..20 {
        h.step();
    }
    h.hover_at(at);
    h.step();
    for _ in 0..count {
        h.drag_at(at);
        h.step();
        h.drop_at(at);
        h.step();
    }
    h.run_steps(4);
}

/// The text the open paragraph has selected.
pub(super) fn selected(h: &App) -> String {
    let ed = h.state().views[0].session.line_editor.as_ref().expect("a paragraph is open");
    let range = ed.selection.expect("the editor has shown").range();
    ed.text.chars().skip(range.start).take(range.len()).collect()
}

fn caret(h: &App) -> usize {
    h.state().views[0].session.line_editor.as_ref().and_then(|ed| ed.selection).expect("a caret").caret
}

/// Selects `word` in the open paragraph.
pub(super) fn select(h: &mut App, word: &str) {
    let ed = h.state_mut().views[0].session.line_editor.as_mut().expect("a paragraph is open");
    let at = ed.text.find(word).unwrap_or_else(|| panic!("{word:?} in {:?}", ed.text));
    let start = ed.text[..at].chars().count();
    ed.selection = Some(craft::text::ui::editor::TextSelection::new(start, start + word.chars().count()));
    ed.focus = true;
    h.run_steps(3);
}

pub(super) const CMD: Modifiers = Modifiers { mac_cmd: true, command: true, ..Modifiers::NONE };

pub(super) fn key(h: &mut App, modifiers: Modifiers, key: Key) {
    h.key_press_modifiers(modifiers, key);
    h.run_steps(4);
}

/// The control of the ribbon called `name`: the one under the tabs.
pub(super) fn control<'h>(h: &'h App, name: &str) -> egui_kittest::Node<'h> {
    let bottom = h.get_by_role_and_label(Role::TabList, "Tools").rect().bottom();
    let wanted = name.to_owned();
    // A group can be called as a control in it.
    h.query_all_by(move |n| n.label().as_deref() == Some(wanted.as_str()) && n.role() != Role::Group)
        .find(|n| n.rect().top() > bottom - 1.0 && n.rect().bottom() < bottom + 80.0)
        .unwrap_or_else(|| panic!("the ribbon has no {name:?}"))
}

/// What the ribbon's font box shows.
pub(super) fn font(h: &App) -> Option<String> {
    let boxes = [Role::ComboBox, Role::EditableComboBox];
    h.query_all_by(|n| n.label().as_deref() == Some("Font") && boxes.contains(&n.role())).next().expect("a font box").value()
}

/// What a screen reader hears of the button `name`; one that is off may not say so.
pub(super) fn on(h: &App, name: &str) -> Toggled {
    control(h, name).accesskit_node().toggled().unwrap_or(Toggled::False)
}

pub(super) fn press(h: &mut App, name: &str) {
    control(h, name).click();
    h.run_steps(5);
}

pub(super) fn depth(h: &App) -> usize {
    h.state().session.docs()[0].undo_depth()
}

/// What of the page's paragraph `block` has lines along it.
pub(super) fn lines(h: &App, block: usize) -> Vec<(String, Decor)> {
    let block = h.state().session.docs()[0].text_blocks(0).remove(block);
    block.decor.iter().map(|(range, decor)| (block.editor_text[range.clone()].to_owned(), *decor)).collect()
}

/// Whether the run that holds `word` is bold, and its size.
pub(super) fn run(h: &App, word: &str) -> (bool, f64) {
    let lines = h.state().session.docs()[0].text_lines(0);
    let line = lines.iter().find(|l| l.text.contains(word)).unwrap_or_else(|| panic!("no run has {word:?}: {lines:?}"));
    (line.bold, line.size)
}

/// The buttons and boxes of the ribbon show what the selected letters have: at a caret, what is typed there gets; where
/// they differ the boxes are empty and the buttons are neither on nor off.
#[test]
fn the_ribbon_shows_what_the_selected_letters_have() {
    let mut h = harness();
    let p = at(&h, PLAIN_AT, 1.0, 0.0);
    clicks(&mut h, p, 1);
    assert_eq!(selected(&h), "");
    assert_eq!((on(&h, "Bold"), on(&h, "Underline")), (Toggled::False, Toggled::False), "a caret among plain letters");
    assert_eq!(control(&h, "Font size").value().as_deref(), Some("16"));
    select(&mut h, "heavy");
    assert_eq!(on(&h, "Bold"), Toggled::True);
    select(&mut h, "and heavy");
    assert_eq!(on(&h, "Bold"), Toggled::Mixed, "neither: a screen reader says so");
    assert_eq!(font(&h).as_deref(), Some("Helvetica"), "the bold letters are in the same font");
    assert_eq!(on(&h, "Italic"), Toggled::False, "what they share still shows");
    // Bold for all of them, and then for none.
    press(&mut h, "Bold");
    assert_eq!((on(&h, "Bold"), selected(&h).as_str()), (Toggled::True, "and heavy"));
    assert!(run(&h, "and").0 && !run(&h, "Plain").0);
    press(&mut h, "Bold");
    assert_eq!(on(&h, "Bold"), Toggled::False);

    // Two sizes and two fonts.
    select(&mut h, "words");
    press(&mut h, "Increase font size");
    assert_eq!(control(&h, "Font size").value().as_deref(), Some("18"));
    select(&mut h, "Plain words");
    assert_eq!(control(&h, "Font size").value().unwrap_or_default(), "", "two sizes");
    // A step up is one for each of them.
    let before = depth(&h);
    press(&mut h, "Increase font size");
    assert_eq!((run(&h, "Plain").1, run(&h, "words").1, depth(&h)), (18.0, 20.0, before + 1));
    assert_eq!(selected(&h), "Plain words");
}

/// Chinese letters in a font with no bold or italic become so in that font, at a press of the button for the selected letters
/// and, with all of them selected, for the paragraph. The button shows it, also in the saved file, and another press takes it off.
#[test]
fn chinese_letters_become_bold_and_italic_in_their_font() {
    let fonts = |h: &App| {
        let doc = &h.state().session.docs()[0];
        let lines = doc.text_blocks(0).pop().unwrap().lines;
        lines.iter().map(|i| doc.text_lines(0)[*i].base_font.clone()).collect::<std::collections::BTreeSet<_>>()
    };
    let text = |h: &App| h.state().session.docs()[0].text_blocks(0).pop().unwrap().editor_text;
    for (name, bold) in [("Bold", true), ("Italic", false)] {
        for word in ["编辑文档", ""] {
            let mut h = harness();
            let p = at(&h, MIXED_AT, 0.4, 0.0);
            clicks(&mut h, p, 1);
            // Three clicks select all of it.
            if word.is_empty() {
                clicks(&mut h, p, 3)
            } else {
                select(&mut h, word)
            }
            let before = depth(&h);
            press(&mut h, name);
            let case = format!("{name} {word:?}");
            assert_eq!((on(&h, name), depth(&h)), (Toggled::True, before + 1), "{case}");
            assert_eq!((fonts(&h).into_iter().collect::<Vec<_>>(), text(&h)), (vec!["Song".to_owned()], MIXED.to_owned()), "{case}");

            let bytes = h.state().session.save_bytes(h.state().views[0].id).unwrap();
            let ctx = h.ctx.clone();
            h.state_mut().open_bytes(&ctx, "again.pdf", None, bytes.as_ref().clone()).unwrap();
            h.run_steps(4);
            let doc = &h.state().session.docs()[1];
            let (block, lines) = (doc.text_blocks(0).pop().unwrap(), doc.text_lines(0));
            let at = block.editor_text.find("编辑文档").unwrap();
            let format = |range| {
                let format = block.format_of(&lines, &block.editor_text, range);
                if bold { format.bold } else { format.italic }
            };
            assert_eq!((format(at..at + "编辑文档".len()), format(0.."用".len())), (Some(true), Some(word.is_empty())), "{case}: in the saved file");

            let mut h = harness();
            clicks(&mut h, p, 1);
            // Three clicks select all of it.
            if word.is_empty() {
                clicks(&mut h, p, 3)
            } else {
                select(&mut h, word)
            }
            press(&mut h, name);
            press(&mut h, name);
            assert_eq!((on(&h, name), text(&h)), (Toggled::False, MIXED.to_owned()), "{case}: taken off");
        }
    }
}

/// As many presses of "Decrease font size" as of "Increase font size" bring the rows of a paragraph back.
#[test]
fn as_many_presses_smaller_as_larger_bring_the_rows_back() {
    let mut h = harness();
    let rows = |h: &App| {
        let doc = &h.state().session.docs()[0];
        let block = doc.text_blocks(0).into_iter().find(|b| b.text.contains("paragraph")).unwrap();
        (block.editor_text.split('\n').map(|row| row.trim().to_owned()).collect::<Vec<_>>(), block.rect.map(|v| (v * 10.0).round() as i64))
    };
    let was = rows(&h);
    assert_eq!(was.0, ROWS);
    let p = at(&h, ROWS_AT, 1.0, 1.0);
    clicks(&mut h, p, 1);
    select(&mut h, "second row");
    for _ in 0..3 {
        press(&mut h, "Increase font size");
        assert!(rows(&h).0.iter().all(|row| row.split(' ').count() > 2), "no word is left on a row of its own: {:?}", rows(&h).0);
    }
    assert_ne!(rows(&h).0, ROWS);
    for _ in 0..3 {
        press(&mut h, "Decrease font size");
    }
    assert_eq!(rows(&h), was);
    assert_eq!(selected(&h), "second row");
}

/// A paragraph that larger letters make run into the text below it says so, although each press changes the page at once and
/// the paragraph on the page is over that text then. It doesn't once the letters are small enough again.
#[test]
fn a_paragraph_made_to_run_over_the_text_below_says_so() {
    const NOTE: &str = "This text runs over the text below or beside it.";
    let mut h = harness();
    let p = at(&h, ROWS_AT, 1.0, 0.0);
    clicks(&mut h, p, 3);
    let lowest = |h: &App| {
        let blocks = h.state().session.docs()[0].text_blocks(0);
        blocks.into_iter().find(|b| b.text.contains("paragraph")).unwrap().rect[1]
    };
    // The top of the row of Chinese and Latin letters below.
    let below = MIXED_AT.1 + MIXED_AT.2;
    assert!(h.query_by_label(NOTE).is_none() && lowest(&h) > below);
    for _ in 0..4 {
        press(&mut h, "Increase font size");
    }
    assert!(lowest(&h) < MIXED_AT.1, "{} is over the row at {}", lowest(&h), MIXED_AT.1);
    assert!(h.query_by_label(NOTE).is_some(), "the change is on the page, and the text is over other text");
    for _ in 0..4 {
        press(&mut h, "Decrease font size");
    }
    assert!(lowest(&h) > below);
    assert!(h.query_by_label(NOTE).is_none(), "it fits again");
}

/// Strikethrough and underline are on and off with a press each, one step each, and are known again in the saved file.
#[test]
fn lines_along_the_text_come_and_go_and_are_known_again() {
    for (name, own) in [("Strikethrough", Decor { strike: true, underline: false }), ("Underline", Decor { strike: false, underline: true })] {
        let mut h = harness();
        let p = at(&h, PLAIN_AT, 1.0, 0.0);
        clicks(&mut h, p, 1);
        select(&mut h, "words");
        let before = depth(&h);
        press(&mut h, name);
        assert_eq!((lines(&h, 0), depth(&h)), (vec![("words".to_owned(), own)], before + 1), "{name}");
        assert_eq!((on(&h, name), selected(&h).as_str()), (Toggled::True, "words"));
        // The keyboard is the text's again: what is typed takes the place of the word, with its line.
        h.event(egui::Event::Text("things".into()));
        h.run_steps(3);
        assert_eq!(h.state().views[0].session.line_editor.as_ref().unwrap().text, PLAIN.replace("words", "things"));
        key(&mut h, CMD, Key::Enter);
        assert_eq!(lines(&h, 0), [("things".to_owned(), own)], "{name}");

        let bytes = h.state().session.save_bytes(h.state().views[0].id).unwrap();
        let ctx = h.ctx.clone();
        h.state_mut().open_bytes(&ctx, "again.pdf", None, bytes.as_ref().clone()).unwrap();
        h.run_steps(4);
        let block = h.state().session.docs()[1].text_blocks(0).remove(0);
        assert_eq!(block.decor.iter().map(|(range, decor)| (&block.editor_text[range.clone()], *decor)).collect::<Vec<_>>(), [("things", own)]);

        // Off again, and back with one step.
        let mut h = harness();
        clicks(&mut h, p, 1);
        select(&mut h, "words");
        press(&mut h, name);
        press(&mut h, name);
        assert_eq!((lines(&h, 0), on(&h, name)), (vec![], Toggled::False), "{name}: taken off");
        h.execute("edit.undo");
        h.run_steps(4);
        assert_eq!(lines(&h, 0), [("words".to_owned(), own)], "{name}: one step back");
        h.execute("edit.undo");
        h.run_steps(4);
        assert_eq!(lines(&h, 0), [], "{name}");
    }
}

/// Word's keys format the text while it is being edited, a step each; anywhere else they do what they did.
#[test]
fn keys_format_the_text_while_it_is_edited_and_only_then() {
    let mut h = harness();
    let bookmarks = |h: &App| h.state().session.docs()[0].info.outline.len();
    let p = at(&h, PLAIN_AT, 1.0, 0.0);
    clicks(&mut h, p, 1);
    select(&mut h, "words");
    let zoom = h.state().views[0].view.zoom;
    let shift = CMD | Modifiers::SHIFT;
    let steps = depth(&h);
    key(&mut h, CMD, Key::B);
    assert!(run(&h, "words").0, "⌘B is bold");
    key(&mut h, CMD, Key::I);
    assert_eq!(on(&h, "Italic"), Toggled::True);
    key(&mut h, CMD, Key::U);
    key(&mut h, shift, Key::X);
    assert_eq!(lines(&h, 0), [("words".to_owned(), Decor { underline: true, strike: true })]);
    key(&mut h, shift, Key::Period);
    assert_eq!(run(&h, "words").1, 18.0, "⇧⌘> is a size larger");
    key(&mut h, shift, Key::Comma);
    assert_eq!(run(&h, "words").1, 16.0, "⇧⌘< is a size smaller");
    assert_eq!((depth(&h), selected(&h).as_str(), bookmarks(&h)), (steps + 6, "words", 0), "a step each, and the word stays selected");
    key(&mut h, CMD, Key::B);
    assert!(!run(&h, "words").0, "and off again");

    // The spacing of the rows, and where they stand.
    let p = at(&h, ROWS_AT, 1.0, 0.0);
    clicks(&mut h, p, 1);
    let spacing = |h: &App| h.state().views[0].session.line_editor.as_ref().unwrap().extras.line_spacing;
    for (k, times) in [(Key::Num2, 2.0), (Key::Num5, 1.5), (Key::Num1, 1.0)] {
        key(&mut h, CMD, k);
        assert_eq!(spacing(&h), times);
    }
    for (k, name) in [(Key::E, "Center"), (Key::R, "Align right"), (Key::J, "Justify"), (Key::L, "Align left")] {
        key(&mut h, CMD, k);
        eprintln!(
            "DBG {name} {:?} {:?} {:?}",
            h.state().session.docs()[0].paragraph_form(0, 1),
            h.state().views[0].session.line_editor.as_ref().map(|e| (e.selection, e.block, e.look.align)),
            shown_notice(&h)
        );
        assert_eq!(on(&h, name), Toggled::True, "{name}");
    }
    assert_eq!(h.state().views[0].view.zoom, zoom, "⌘1 and ⌘2 left the zoom alone");
    // Closed, the keys are the app's.
    key(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.state().views[0].session.line_editor.is_none());
    let steps = depth(&h);
    key(&mut h, CMD, Key::B);
    assert_eq!((bookmarks(&h), depth(&h)), (1, steps + 1), "⌘B is a bookmark again");
    key(&mut h, CMD, Key::Num1);
    assert_eq!(h.state().views[0].view.zoom, 1.0, "⌘1 is the actual size");

    // A bookmark can be made while text is edited too, with a key of its own.
    let mut h = harness();
    clicks(&mut h, p, 1);
    key(&mut h, CMD | Modifiers::ALT, Key::B);
    assert_eq!((bookmarks(&h), run(&h, "first").0), (1, false), "⌥⌘B");
}

/// A key for something the text can't have says why, and does nothing else.
#[test]
fn a_key_the_text_has_no_use_for_says_why() {
    // Added text has no lines yet, and its buttons say so too.
    let mut h = harness();
    h.state_mut().quick_tool = QuickTool::AddText;
    h.run_steps(2);
    let p = at(&h, (200.0, 60.0, 16.0), 0.0, 0.0);
    clicks(&mut h, p, 1);
    h.event(egui::Event::Text("New".into()));
    h.run_steps(4);
    for name in ["Underline", "Strikethrough"] {
        assert!(control(&h, name).accesskit_node().is_disabled(), "{name}");
    }
    key(&mut h, CMD, Key::U);
    assert_eq!(shown_notice(&h).as_deref(), Some("Added text can't be underlined or struck through yet"));
    key(&mut h, CMD, Key::Num2);
    assert_eq!(shown_notice(&h).as_deref(), Some("This isn't available for the selected text yet"));
    key(&mut h, CMD, Key::B);
    assert!(h.state().views[0].session.content.draft.as_ref().unwrap().style.bold, "⌘B is bold here too");
    assert!(h.state().session.docs()[0].info.outline.is_empty());
}

/// Help ▸ Keyboard shortcuts lists the text's own keys among the fixed ones, apart from the commands on the same keys.
#[test]
fn the_shortcuts_window_lists_the_keys_of_the_text() {
    let mut h = harness();
    assert!(h.execute("help.shortcuts"));
    h.run_steps(6);
    let show = drive::combo_showing(&h, "All Commands");
    drive::click_rect(&mut h, show);
    h.run_steps(4);
    drive::click_option(&mut h, "Fixed Keys");
    drive::scroll_table_to(&mut h, "Double line spacing");
    let dialog = h.get_by_role(Role::Dialog).rect();
    for name in ["Single line spacing", "1.5 line spacing", "Double line spacing"] {
        assert!(h.query_all_by_label_contains(name).any(|node| dialog.contains(node.rect().center())), "{name} isn't listed");
    }
}

/// Two clicks take a word, also in Chinese, where the script says where it ends; three take the paragraph with all its
/// rows, and one more the whole text.
#[test]
fn clicks_take_words_and_paragraphs() {
    let mut h = harness();
    // The paragraph opens with the first click; the next ones are in its text.
    let p = at(&h, MIXED_AT, 0.5, 0.0);
    clicks(&mut h, p, 1);
    for (x, word) in [(0.5, "用"), (2.0, "Word"), (3.2, "Word"), (3.7, "编辑"), (6.9, "文档"), (9.0, "很快")] {
        let p = at(&h, MIXED_AT, x, 0.0);
        clicks(&mut h, p, 2);
        assert_eq!(selected(&h), word, "at {x}");
    }
    let p = at(&h, ROWS_AT, 2.0, 1.0);
    clicks(&mut h, p, 1);
    clicks(&mut h, p, 2);
    assert_eq!(selected(&h), "that");
    clicks(&mut h, p, 3);
    assert_eq!(selected(&h), ROWS.join("\n"), "the three rows are one paragraph");
}

/// ⌥ with the arrows goes by words and paragraphs, ⌘ to the ends of the row and the text, ⇧ selects on the way; ⌥⌫ takes a
/// word and ⌘⌫ the row up to the caret. None of it turns the page.
#[test]
fn arrows_and_deletes_go_by_words_rows_and_paragraphs() {
    use Key::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Backspace};
    let alt = Modifiers::ALT;
    let mut h = harness();
    let p = at(&h, ROWS_AT, 2.0, 1.0);
    // The first click opens the paragraph, the next one puts the caret there.
    clicks(&mut h, p, 1);
    clicks(&mut h, p, 1);
    let row = ROWS[0].len() + 1;
    let page = |h: &App| h.state().views[0].current();
    key(&mut h, CMD, ArrowLeft);
    assert_eq!((caret(&h), page(&h)), (row, 0), "⌘← is the start of the row");
    key(&mut h, CMD, ArrowRight);
    assert_eq!((caret(&h), page(&h)), (row + ROWS[1].len(), 0), "⌘→ its end");
    key(&mut h, alt, ArrowLeft);
    assert_eq!(caret(&h), row + ROWS[1].rfind("here").unwrap(), "⌥← a word");
    key(&mut h, alt | Modifiers::SHIFT, ArrowRight);
    assert_eq!(selected(&h), "here");
    key(&mut h, CMD | Modifiers::SHIFT, ArrowDown);
    assert_eq!((selected(&h), page(&h)), (format!("here\n{}", ROWS[2]), 0), "⇧⌘↓ selects to the end of the text");
    key(&mut h, CMD, ArrowUp);
    assert_eq!((caret(&h), page(&h)), (0, 0));
    key(&mut h, alt, ArrowDown);
    assert_eq!(caret(&h), ROWS.join("\n").len(), "the rows are one paragraph, which ⌥↓ leaves at its end");
    key(&mut h, alt, ArrowUp);
    assert_eq!(caret(&h), 0);
    // A typed break makes two.
    select(&mut h, " that its");
    key(&mut h, Modifiers::NONE, Key::Enter);
    key(&mut h, CMD, ArrowUp);
    key(&mut h, alt, ArrowDown);
    assert_eq!(caret(&h), row + 3, "the start of the second");
    key(&mut h, alt | Modifiers::SHIFT, ArrowUp);
    assert_eq!(selected(&h), format!("{}\nso\n", ROWS[0]));
    // Deleting.
    key(&mut h, CMD, ArrowDown);
    key(&mut h, alt, Backspace);
    let text = |h: &App| h.state().views[0].session.line_editor.as_ref().unwrap().text.clone();
    assert!(text(&h).ends_with("one "), "{:?}", text(&h));
    key(&mut h, CMD, Backspace);
    assert!(text(&h).ends_with("down here\n"), "{:?}", text(&h));
}

/// Letters that get larger can wrap into more rows: the same letters stay selected, the text keeps the keyboard, and each
/// press is one step.
#[test]
fn a_larger_size_keeps_the_same_letters_selected() {
    let mut h = harness();
    let p = at(&h, ROWS_AT, 1.0, 0.0);
    clicks(&mut h, p, 1);
    select(&mut h, "row of this paragraph is long\nso that its second");
    let steps = depth(&h);
    for n in 1..=6 {
        press(&mut h, "Increase font size");
        assert_eq!(depth(&h), steps + n, "one step for each press");
        let words = selected(&h).split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(words, "row of this paragraph is long so that its second", "after {n}");
    }
    let ed = h.state().views[0].session.line_editor.as_ref().unwrap();
    assert!(ed.text.matches('\n').count() > 3, "the paragraph wrapped into more rows: {:?}", ed.text);
    h.event(egui::Event::Text("X".into()));
    h.run_steps(3);
    let text = h.state().views[0].session.line_editor.as_ref().unwrap().text.clone();
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert_eq!(words.split(' ').take(4).collect::<Vec<_>>(), ["The", "first", "X", "row"], "the text has the keyboard");
}

/// A size is typed over the one shown: a click used to put the caret into it, so that 24 made 1624, which was dropped
/// without a word.
#[test]
fn a_size_typed_into_the_box_replaces_the_one_there() {
    let mut h = harness();
    let at = at(&h, PLAIN_AT, 1.0, 0.0);
    clicks(&mut h, at, 3);
    let field = h.get_by_role_and_label(Role::ComboBox, "Font size").rect();
    clicks(&mut h, field.left_center() + egui::vec2(12.0, 0.0), 1);
    h.event(egui::Event::Text("24".into()));
    h.run_steps(3);
    key(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(h.get_by_role_and_label(Role::ComboBox, "Font size").value().as_deref(), Some("24"));
}
