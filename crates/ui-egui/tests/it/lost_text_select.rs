//! Text selected with clicks, with Shift and across pages: what it takes, what Copy gives, and that a marking tool
//! leaves out none of its pages, also while some of them are still to be read.

use std::sync::Arc;

use egui::{Event, Key, Modifiers, PointerButton, Pos2};
use egui_kittest::Harness;
use halopdf_engine::{Edit, NewAnnotation, Shape, Style};
use halopdf_host::{ManualJobs, ScriptedFiles};
use halopdf_ui_egui::HaloPdfApp;

use crate::support::fixtures::{pdf_of, stream};
use crate::support::{AppHarness as _, RecordingClipboard, host_with, services, settle_held, shown_notice, step_until};

type App = Harness<'static, HaloPdfApp>;

/// `count` pages of 300 x 200 pt, each with two paragraphs of a line: "Page 1 opens" (glyphs 0 to 11) and
/// "and ends here" (12 to 24).
fn pages(count: usize) -> Vec<u8> {
    let kids: Vec<String> = (0..count).map(|i| format!("{} 0 R", 4 + 2 * i)).collect();
    let mut objs = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!("<< /Type /Pages /Kids [{}] /Count {count} /MediaBox [0 0 300 200] >>", kids.join(" ")).into_bytes(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
    ];
    for i in 0..count {
        objs.push(format!("<< /Type /Page /Parent 2 0 R /Contents {} 0 R /Resources << /Font << /F1 3 0 R >> >> >>", 5 + 2 * i).into_bytes());
        let text = format!("BT /F1 14 Tf 20 150 Td (Page {} opens) Tj 0 -90 Td (and ends here) Tj ET", i + 1);
        objs.push(stream("", text.as_bytes()));
    }
    pdf_of(&objs)
}

/// The text of page `page` (0-based), as Copy gives it.
fn page_text(page: usize) -> String {
    format!("Page {} opens\nand ends here", page + 1)
}

/// `count` pages scrolling continuously at 200 %, those in view read. The jobs wait in the second value until the test
/// runs them, so a page out of view is unread until then. Frames are 1/60 s: egui counts quick clicks by time.
fn open(count: usize, clipboard: RecordingClipboard) -> (App, Arc<ManualJobs>) {
    let jobs = Arc::new(ManualJobs::new());
    let held = jobs.clone();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).with_step_dt(1.0 / 60.0).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let ctx = egui::Context::default();
        let mut app = HaloPdfApp::with_host(host_with(held, Arc::new(ScriptedFiles::answering(Vec::new()))), services(clipboard));
        app.set_option(&ctx, "language", "en").unwrap();
        app.open_bytes(&ctx, "pages.pdf", None, pages(count)).expect("opens");
        for (key, value) in [("left", "closed"), ("layout", "continuous"), ("zoom", "200")] {
            app.set_option(&ctx, key, value).unwrap();
        }
        app
    });
    show(&mut h, &jobs, 0);
    (h, jobs)
}

/// Goes to `page` and waits until it is drawn and read.
fn show(h: &mut App, jobs: &ManualJobs, page: usize) {
    h.state_mut().views[0].go_to_page(page);
    let read = step_until(h, |h| {
        jobs.run_all();
        h.state().views[0].glyph_screen_pos(page, 0).is_some()
    });
    assert!(read, "page {page} is on screen and read");
    settle_held(h, jobs);
}

fn glyph(h: &App, page: usize, glyph: usize) -> Pos2 {
    h.state().views[0].glyph_screen_pos(page, glyph).unwrap_or_else(|| panic!("glyph {glyph} of page {page} is on screen"))
}

fn button(h: &mut App, pos: Pos2, pressed: bool, modifiers: Modifiers) {
    h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers });
    h.run_steps(1);
}

fn click(h: &mut App, pos: Pos2, modifiers: Modifiers) {
    h.hover_at(pos);
    button(h, pos, true, modifiers);
    button(h, pos, false, modifiers);
}

fn shift_click(h: &mut App, pos: Pos2) {
    h.event(Event::ModifiersChanged(Modifiers::SHIFT));
    click(h, pos, Modifiers::SHIFT);
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    h.run_steps(2);
}

/// Drags over the glyphs `from` to `to` of `page`.
fn drag(h: &mut App, page: usize, from: usize, to: usize) {
    let (from, to) = (glyph(h, page, from), glyph(h, page, to));
    h.hover_at(from);
    button(h, from, true, Modifiers::NONE);
    for k in 1..=4 {
        h.hover_at(from + (to - from) * (k as f32 / 4.0));
        h.run_steps(1);
    }
    button(h, to, false, Modifiers::NONE);
    h.run_steps(2);
}

fn selected(h: &App) -> Option<String> {
    h.state().views[0].selected_text()
}

/// The comments and redaction marks of the document: page and kind.
fn marks(h: &App) -> Vec<(usize, String)> {
    let app = h.state();
    let doc = app.session.get(app.views[0].id).unwrap();
    doc.info.annotations.iter().map(|a| (a.page, a.subtype.clone())).collect()
}

/// Selects from "opens" on page 1 to "opens" on page 6 of eight, the pages between never shown and so not read.
fn select_over_unread_pages(clipboard: RecordingClipboard) -> (App, Arc<ManualJobs>) {
    let (mut h, jobs) = open(8, clipboard);
    drag(&mut h, 0, 7, 11);
    assert_eq!(selected(&h).as_deref(), Some("opens"));
    show(&mut h, &jobs, 5);
    let end = glyph(&h, 5, 11);
    shift_click(&mut h, end);
    assert!((2..4).all(|page| !h.state().views[0].has_page_text(page)), "the pages between are not read yet");
    (h, jobs)
}

/// Runs what waits until every page of the selection is read, and the frames that act on it.
fn read_all(h: &mut App, jobs: &ManualJobs) {
    for _ in 0..12 {
        jobs.run_all();
        h.run_steps(2);
    }
    settle_held(h, jobs);
}

/// Two quick clicks take the word, three the line (the paragraph it is in), four all the text on the page; one lets go.
#[test]
fn quick_clicks_select_a_word_then_the_line_then_the_page() {
    let (mut h, _jobs) = open(2, RecordingClipboard::default());
    let at = glyph(&h, 0, 9);
    let page = page_text(0);
    for want in [None, Some("opens"), Some("Page 1 opens"), Some(page.as_str())] {
        click(&mut h, at, Modifiers::NONE);
        assert_eq!(selected(&h).as_deref(), want);
    }
    // Past the time of a quick click.
    h.run_steps(40);
    click(&mut h, at, Modifiers::NONE);
    assert_eq!(selected(&h), None, "a single click lets go");
}

/// A Shift-click moves the end of the selection and keeps where it began, on either side of it.
#[test]
fn shift_click_extends_the_selection_from_its_anchor() {
    let (mut h, _jobs) = open(2, RecordingClipboard::default());
    drag(&mut h, 0, 7, 11);
    assert_eq!(selected(&h).as_deref(), Some("opens"));
    for (to, want) in [(19, "opens\nand ends"), (14, "opens\nand"), (0, "Page 1 o")] {
        let at = glyph(&h, 0, to);
        shift_click(&mut h, at);
        assert_eq!(selected(&h).as_deref(), Some(want));
    }
}

/// On another page it takes the rest of the first page, the pages between whole and the last one up to the click.
#[test]
fn shift_click_extends_the_selection_onto_another_page() {
    let (mut h, jobs) = open(4, RecordingClipboard::default());
    drag(&mut h, 0, 7, 11);
    show(&mut h, &jobs, 2);
    let end = glyph(&h, 2, 11);
    shift_click(&mut h, end);
    read_all(&mut h, &jobs);
    assert_eq!(selected(&h), Some(format!("opens\nand ends here\n{}\nPage 3 opens", page_text(1))));
}

/// Copy of a selection across pages whose text is read puts each page's part on lines of its own, at once.
#[test]
fn a_selection_across_pages_copies_each_page_on_its_own_line_once_all_are_read() {
    let clipboard = RecordingClipboard::default();
    let (mut h, jobs) = select_over_unread_pages(clipboard.clone());
    read_all(&mut h, &jobs);
    let between: Vec<String> = (1..5).map(page_text).collect();
    let want = format!("opens\nand ends here\n{}\nPage 6 opens", between.join("\n"));
    assert_eq!(selected(&h).as_ref(), Some(&want));
    assert!(h.execute("edit.copy"));
    assert_eq!(clipboard.copied(), Some(want));
}

/// Copied before that, nothing goes to the clipboard until every page is read: never a part of it.
#[test]
fn a_selection_across_pages_still_to_be_read_is_copied_once_read() {
    let clipboard = RecordingClipboard::default();
    let (mut h, jobs) = select_over_unread_pages(clipboard.clone());
    assert!(h.execute("edit.copy"), "Copy is on while the pages are being read");
    h.run_steps(4);
    assert!(clipboard.writes().is_empty(), "nothing is copied short");
    read_all(&mut h, &jobs);
    let between: Vec<String> = (1..5).map(page_text).collect();
    assert_eq!(clipboard.copied(), Some(format!("opens\nand ends here\n{}\nPage 6 opens", between.join("\n"))));
}

/// A tool picked for a selection with pages still to be read marks nothing until they are, then every one of them, in
/// one step. A mark left out of a redaction would leave that page's text in the file.
#[test]
fn a_marking_tool_waits_for_the_selections_pages() {
    for (command, kind) in [("comment.underline", "Underline"), ("redact.mark", "Redact")] {
        let (mut h, jobs) = select_over_unread_pages(RecordingClipboard::default());
        assert!(h.execute(command));
        h.run_steps(4);
        assert_eq!(marks(&h), [], "{command}: no page is marked before the others");
        assert_ne!(
            shown_notice(&h).as_deref(),
            Some("Drag over the text or the area to black out, then choose Apply"),
            "{command}: the text is selected already"
        );
        read_all(&mut h, &jobs);
        let every: Vec<(usize, String)> = (0..6).map(|page| (page, kind.to_owned())).collect();
        assert_eq!(marks(&h), every, "{command}");
        assert_eq!(selected(&h), None, "{command}: the selection is used up");
        h.undo();
        h.run_steps(3);
        assert_eq!(marks(&h), [], "{command}: one step");
    }
}

/// The same for a drag with the Redact tool that ends pages further on, those between scrolled past unread.
#[test]
fn a_redaction_dragged_past_unread_pages_marks_them_once_read() {
    let (mut h, jobs) = open(8, RecordingClipboard::default());
    assert!(h.execute("redact.mark"));
    h.run_steps(2);
    let (from, near) = (glyph(&h, 0, 7), glyph(&h, 0, 11));
    h.hover_at(from);
    button(&mut h, from, true, Modifiers::NONE);
    h.hover_at(near);
    h.run_steps(2);
    show(&mut h, &jobs, 5);
    let end = glyph(&h, 5, 11);
    h.hover_at(end);
    h.run_steps(2);
    button(&mut h, end, false, Modifiers::NONE);
    h.run_steps(4);
    read_all(&mut h, &jobs);
    let every: Vec<(usize, String)> = (0..6).map(|page| (page, "Redact".to_owned())).collect();
    assert_eq!(marks(&h), every);
}

/// A page changed meanwhile may hold other text at the same places: the selection goes, and what waited on it. A change
/// of a page it does not cover leaves it be.
#[test]
fn waiting_marks_are_dropped_when_their_pages_change() {
    let rectangle = |page: usize| {
        let shape = Shape::Rectangle { rect: [10.0, 10.0, 50.0, 50.0] };
        let style = Style::default_for(&shape);
        Edit::AddAnnotation(NewAnnotation { page, shape, style, contents: String::new(), author: String::new() })
    };
    for (command, kind) in [("comment.underline", "Underline"), ("redact.mark", "Redact")] {
        for (changed, marked) in [(2, 0), (7, 6)] {
            let (mut h, jobs) = select_over_unread_pages(RecordingClipboard::default());
            assert!(h.execute(command));
            h.run_steps(2);
            let ctx = h.ctx.clone();
            assert!(h.state_mut().apply_edit(&ctx, rectangle(changed)));
            read_all(&mut h, &jobs);
            let made = marks(&h).iter().filter(|(_, subtype)| subtype == kind).count();
            assert_eq!(made, marked, "{command}: page {} changed", changed + 1);
        }
    }
}

/// The mean colour of the first page over the glyphs `from` to `to`.
fn colour_of_text(h: &mut App, (from, to): (usize, usize)) -> [u64; 3] {
    let view = &h.state().views[0];
    let area = view.glyph_screen_rect(0, from).unwrap().union(view.glyph_screen_rect(0, to).unwrap());
    assert!(view.viewport_rect().contains_rect(area), "the text is in view: {area:?}");
    let picture = h.render().expect("renders");
    let mut sum = [0; 3];
    for y in area.top() as u32..area.bottom() as u32 {
        for x in area.left() as u32..area.right() as u32 {
            sum.iter_mut().zip(picture.get_pixel(x, y).0).for_each(|(sum, part)| *sum += u64::from(part));
        }
    }
    let count = u64::from(area.height() as u32 * area.width() as u32).max(1);
    sum.map(|sum| sum / count)
}

/// Scrolling continuously, Select All takes the text of every page, those never shown too, and Copy waits for them. The
/// text in view is highlighted, as any that is selected, until Esc.
#[test]
fn select_all_copies_the_whole_document_while_scrolling_continuously() {
    let _gpu = crate::gpu();
    let clipboard = RecordingClipboard::default();
    let (mut h, jobs) = open(8, clipboard.clone());
    let paragraphs = [(0, 11), (12, 24)];
    let plain = paragraphs.map(|glyphs| colour_of_text(&mut h, glyphs));
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(2);
    assert!(h.state().views[0].all_text_active());
    let shown = paragraphs.map(|glyphs| colour_of_text(&mut h, glyphs));
    for (plain, shown) in plain.iter().zip(shown) {
        assert!(plain.iter().zip(shown).any(|(a, b)| a.abs_diff(b) > 15), "highlighted: {plain:?} and {shown:?}");
    }
    assert!(h.execute("edit.copy"));
    h.run_steps(4);
    assert!(clipboard.writes().is_empty(), "nothing is copied short");
    read_all(&mut h, &jobs);
    let every: Vec<String> = (0..8).map(page_text).collect();
    assert_eq!(clipboard.copied(), Some(every.join("\n")));
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert_eq!(selected(&h), None, "Esc lets go of it, as of any selection");
    assert_eq!(paragraphs.map(|glyphs| colour_of_text(&mut h, glyphs)), plain);
}

/// With the text of the whole document selected a marking tool is picked up but marks nothing, and says so.
#[test]
fn a_marking_tool_says_that_it_does_not_mark_the_whole_document() {
    let (mut h, _jobs) = open(3, RecordingClipboard::default());
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(2);
    assert!(h.execute("comment.highlight"));
    h.run_steps(2);
    let told = crate::support::shown_notice(&h).unwrap_or_default();
    assert!(told.contains("can't be marked at once"), "{told:?}");
    let id = h.state().views[0].id;
    assert!(h.state().session.get(id).unwrap().info.annotations.is_empty());
}

/// One page at a time it takes the page shown, and so it does in a document of one page. What was selected of the whole
/// document is not copied from a view of one page, which can't show it.
#[test]
fn select_all_of_the_document_only_while_scrolling_through_several_pages() {
    let (mut h, jobs) = open(3, RecordingClipboard::default());
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(2);
    assert!(h.state().views[0].all_text_active());
    h.set_option("layout", "single").unwrap();
    show(&mut h, &jobs, 1);
    assert!(!h.state().views[0].all_text_active());
    assert_eq!(selected(&h), None, "a page alone does not stand for the document");
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(2);
    assert_eq!(selected(&h), Some(page_text(1)));

    let (mut h, _jobs) = open(1, RecordingClipboard::default());
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(2);
    assert!(!h.state().views[0].all_text_active(), "one page is selected as text on it");
    assert_eq!(selected(&h), Some(page_text(0)));
}
