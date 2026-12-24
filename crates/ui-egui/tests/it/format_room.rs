//! Letters set larger, bold or further apart can make a paragraph run over what stands below it. One press moves that down, as
//! while typing, and is one step together with the change of format.

use egui::Key;
use egui_kittest::kittest::Queryable;
use halopdf_engine::TextBlock;

use super::text_choice::{chosen, drag, read, selecting};
use super::text_format::{App, CMD, at, clicks, control, depth, key, opened, press, run};
use crate::support::{AppHarness as _, shown_notice};

const NOTE: &str = "This text runs over the text below or beside it.";
const OFFER: &str = "Move what is below down";

const FIRST: (f64, f64, f64) = (30.0, 270.0, 12.0);
/// The second row of the other paragraph.
const SECOND_END: (f64, f64, f64) = (30.0, 210.0, 12.0);

/// A page of 400 × 300 points with two paragraphs of two rows, a row under them at `last`, and what `more` draws.
fn page(last: f64, more: &str) -> Vec<u8> {
    let content = format!(
        "BT /F1 12 Tf 15 TL 30 270 Td (The first paragraph has words enough here) Tj T* (to fill two rows of the page.) Tj ET\n\
         BT /F1 12 Tf 15 TL 30 225 Td (Below it stands another one that says) Tj T* (what has to stay readable.) Tj ET\n\
         BT /F1 12 Tf 30 {last} Td (The last row) Tj ET\n{more}"
    );
    of(&content)
}

/// A page of 400 × 300 points that shows `content`.
fn of(content: &str) -> Vec<u8> {
    halopdf_testkit::Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 400 300] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>")
        .stream("", content.as_bytes())
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        .build()
}

fn blocks(h: &App) -> Vec<TextBlock> {
    h.state().session.docs()[0].text_blocks(0)
}

fn block(h: &App, start: &str) -> TextBlock {
    blocks(h).into_iter().find(|b| b.editor_text.starts_with(start)).unwrap_or_else(|| panic!("no {start:?}: {:?}", blocks(h)))
}

/// Every row of the page: its text, its baseline and its size.
fn rows(h: &App) -> Vec<(String, f64, f64)> {
    h.state().session.docs()[0].text_lines(0).iter().map(|l| (l.text.clone(), l.baseline()[1], l.size)).collect()
}

fn letters(h: &App) -> String {
    let mut all: Vec<char> = rows(h).iter().flat_map(|row| row.0.chars()).filter(|c| !c.is_whitespace()).collect();
    all.sort_unstable();
    all.into_iter().collect()
}

/// No row of the page reaches into another one.
fn assert_apart(h: &App) {
    let lines = h.state().session.docs()[0].text_lines(0);
    for (i, a) in lines.iter().enumerate() {
        for b in lines.iter().skip(i + 1) {
            let (wide, high) = (a.rect[2].min(b.rect[2]) - a.rect[0].max(b.rect[0]), a.rect[3].min(b.rect[3]) - a.rect[1].max(b.rect[1]));
            assert!(wide <= 1.0 || high <= 0.35 * (a.rect[3] - a.rect[1]).min(b.rect[3] - b.rect[1]), "{:?} over {:?}", a.text, b.text);
        }
    }
}

/// Types `points` in the ribbon's box for the size.
fn size(h: &mut App, points: &str) {
    let field = control(h, "Font size").rect().center();
    h.hover_at(field);
    h.run_steps(1);
    h.drag_at(field);
    h.run_steps(1);
    h.drop_at(field);
    h.run_steps(3);
    key(h, CMD, Key::A);
    h.event(egui::Event::Text(points.into()));
    h.run_steps(2);
    key(h, egui::Modifiers::NONE, Key::Enter);
    h.run_steps(4);
}

fn take_offer(h: &mut App) {
    let button = h.get_by_label(OFFER).rect().center();
    h.hover_at(button);
    h.run_steps(1);
    h.drag_at(button);
    h.run_steps(1);
    h.drop_at(button);
    h.run_steps(5);
}

/// Selects both paragraphs, from the first letter of one to the end of the other.
fn select_both(h: &mut App) {
    let (from, to) = (at(h, FIRST, 0.1, 0.0), at(h, SECOND_END, 13.0, 0.0));
    drag(h, from, to);
    let taken = chosen(h).unwrap_or_default();
    assert!(taken.starts_with("The first") && taken.ends_with("readable."), "{taken:?}");
}

/// A paragraph set larger runs over the next one: the note has a button, one press of it moves all below down, and one step
/// takes the size back with it.
#[test]
fn one_press_makes_room_below_a_paragraph_set_larger() {
    let mut h = selecting(opened(page(180.0, "")));
    let (before, spelled) = (rows(&h), letters(&h));
    let (first, second) = (block(&h, "The first").rect, block(&h, "Below").rect);
    let p = at(&h, FIRST, 3.0, 0.0);
    clicks(&mut h, p, 3);
    size(&mut h, "20");
    assert_eq!((run(&h, "The first").1, depth(&h)), (20.0, 1), "one step");
    assert!(h.query_by_label(NOTE).is_some(), "the note is there: {:?}", rows(&h));
    take_offer(&mut h);
    assert_apart(&h);
    let (larger, moved) = (block(&h, "The first").rect, block(&h, "Below").rect);
    let (longer, down) = (first[1] - larger[1], second[1] - moved[1]);
    assert!(longer > 20.0 && (longer - down).abs() < 0.5, "the space between them stays: {longer} and {down}");
    assert_eq!((letters(&h), depth(&h)), (spelled, 1));
    assert!(h.query_by_label(NOTE).is_none() && h.query_by_label(OFFER).is_none(), "nothing is in the way any more");
    // The same letters are selected for the next change.
    let open = h.state().views[0].session.line_editor.as_ref().expect("the paragraph stays open");
    assert_eq!(open.selection.map(|s| s.range().len()), Some(open.text.chars().count()));
    assert!(h.execute("edit.undo"));
    h.run_steps(4);
    assert_eq!((rows(&h), depth(&h)), (before.clone(), 0));
    assert!(h.execute("edit.redo"));
    h.run_steps(4);
    assert_apart(&h);
}

/// The room is for all that the paragraph grew by, over several changes, and goes with the last of them.
#[test]
fn room_is_made_for_every_change_since_the_text_ran_over() {
    let mut h = selecting(opened(page(180.0, "")));
    let p = at(&h, FIRST, 3.0, 0.0);
    clicks(&mut h, p, 3);
    for _ in 0..3 {
        press(&mut h, "Increase font size");
    }
    assert_eq!((run(&h, "The first").1, depth(&h)), (18.0, 3));
    let still = block(&h, "Below").rect;
    take_offer(&mut h);
    assert_apart(&h);
    assert_eq!((run(&h, "The first").1, depth(&h)), (18.0, 3));
    assert!(block(&h, "Below").rect[1] < still[1] - 10.0);
    assert!(h.execute("edit.undo"));
    h.run_steps(4);
    assert_eq!((run(&h, "The first").1, block(&h, "Below").rect), (16.0, still));
}

/// Rows set further apart make a paragraph longer as larger letters do.
#[test]
fn room_is_made_for_rows_set_further_apart() {
    let rows = [
        "The first of four rows of this paragraph",
        "with a second one that is as long as it,",
        "a third one that is not much shorter",
        "and the last.",
    ];
    let first = rows.map(|row| format!("({row}) Tj T* ")).concat();
    let content = format!("BT /F1 12 Tf 15 TL 30 270 Td {first}ET\nBT /F1 12 Tf 30 195 Td (Below it stands another one) Tj ET\n");
    let mut h = selecting(opened(of(&content)));
    let p = at(&h, FIRST, 3.0, 0.0);
    clicks(&mut h, p, 3);
    // It opens with the first change; the keys are its own then.
    press(&mut h, "Italic");
    assert!(h.query_by_label(OFFER).is_none());
    key(&mut h, CMD, Key::Num2);
    take_offer(&mut h);
    assert_apart(&h);
    let first = block(&h, "The first").rect;
    assert!(first[3] - first[1] > 75.0 && block(&h, "Below").rect[3] < first[1], "{first:?}");
}

/// Two paragraphs set larger at once each push what is below them down, the second one along with what is under it.
#[test]
fn several_paragraphs_set_larger_make_room_together() {
    let mut h = selecting(opened(page(180.0, "")));
    let (before, spelled) = (rows(&h), letters(&h));
    select_both(&mut h);
    size(&mut h, "17");
    assert_eq!((run(&h, "The first").1, run(&h, "Below").1, depth(&h)), (17.0, 17.0, 1));
    read(&mut h);
    take_offer(&mut h);
    assert_apart(&h);
    assert_eq!((letters(&h), depth(&h)), (spelled, 1));
    let (first, second, last) = (block(&h, "The first").rect, block(&h, "Below").rect, block(&h, "The last").rect);
    assert!(first[1] > second[3] && second[1] > last[3], "{first:?} {second:?} {last:?}");
    read(&mut h);
    assert!(h.query_by_label(OFFER).is_none());
    assert!(chosen(&h).is_some_and(|t| t.starts_with("The first") && t.ends_with("readable.")), "still selected");
    assert!(h.execute("edit.undo"));
    h.run_steps(4);
    assert_eq!((rows(&h), depth(&h)), (before, 0));
}

/// On a page without room for it the size stays, nothing leaves the page, and the reason is given.
#[test]
fn a_page_without_room_says_so_and_loses_nothing() {
    let full = (0..11).map(|i| format!("BT /F1 12 Tf 30 {} Td (Row {i} of the rest) Tj ET\n", 172 - 12 * i)).collect::<String>();
    let mut h = selecting(opened(page(190.0, &full)));
    let spelled = letters(&h);
    let p = at(&h, FIRST, 3.0, 0.0);
    clicks(&mut h, p, 3);
    size(&mut h, "20");
    let larger = rows(&h);
    take_offer(&mut h);
    let said = shown_notice(&h).expect("a reason");
    assert!(said.contains("enough room at the end of the page"), "{said}");
    assert_eq!((rows(&h), letters(&h), depth(&h)), (larger, spelled, 1));
    assert!(h.query_by_label(NOTE).is_some(), "it still runs over");
}

/// Rows that lie on one another are read letter by letter across both, which no selection of the paragraphs alone is: they
/// stay chosen for the next change, and for the room, which gives the selection back.
#[test]
fn paragraphs_that_are_read_together_stay_chosen() {
    let content = "BT /F1 18 Tf 30 250 Td (A heading over it) Tj ET\n\
                   BT /F1 12 Tf 15 TL 30 220 Td (The first paragraph has words enough here) Tj T* (to fill two rows of the page.) Tj ET\n\
                   BT /F2 12 Tf 30 178 Td (Below it stands another one that says) Tj ET\n";
    let bytes = halopdf_testkit::Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 400 300] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> >>")
        .stream("", content.as_bytes())
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman >>")
        .build();
    let mut h = selecting(opened(bytes));
    let (from, to) = (at(&h, (30.0, 250.0, 18.0), 0.1, 0.0), at(&h, (30.0, 205.0, 12.0), 13.0, 0.0));
    drag(&mut h, from, to);
    let taken = chosen(&h).unwrap();
    assert!(taken.starts_with("A heading") && taken.ends_with("page."), "{taken:?}");
    size(&mut h, "17");
    read(&mut h);
    assert_eq!((chosen(&h), depth(&h)), (None, 1), "read in another order");
    assert_eq!(control(&h, "Font size").value().as_deref(), Some("17"));
    take_offer(&mut h);
    read(&mut h);
    assert_apart(&h);
    let again: String = chosen(&h).expect("the selection is back").split_whitespace().collect();
    assert_eq!((again, depth(&h)), (taken.split_whitespace().collect::<String>(), 1));
}

/// A title set much larger, twice, stays below the row that stands close above it, and one press moves what is below it.
#[test]
fn a_title_set_larger_twice_stays_below_the_row_above() {
    let content = "BT /F2 12 Tf 30 270 Td (A row that stands close above it) Tj ET\n\
                   BT /F1 12 Tf 30 250 Td (A short title) Tj ET\n\
                   BT /F2 12 Tf 30 225 Td (Below it stands another one) Tj ET\n";
    let bytes = halopdf_testkit::Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 400 300] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> >>")
        .stream("", content.as_bytes())
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman >>")
        .build();
    let mut h = selecting(opened(bytes));
    let before = rows(&h);
    let title = at(&h, (30.0, 250.0, 12.0), 1.5, 0.0);
    clicks(&mut h, title, 3);
    for points in ["24", "40"] {
        size(&mut h, points);
    }
    take_offer(&mut h);
    assert_apart(&h);
    let (above, title, below) = (block(&h, "A row").rect, block(&h, "A short").rect, block(&h, "Below").rect);
    assert!(above[1] > title[3] - 2.0 && title[1] > below[3] - 2.0, "{above:?} {title:?} {below:?}");
    assert_eq!((rows(&h)[0].clone(), depth(&h)), (before[0].clone(), 2), "what is above stays");
    for _ in 0..2 {
        assert!(h.execute("edit.undo"));
        h.run_steps(4);
    }
    assert_eq!(rows(&h), before);
}

/// Letters so large that rows of the text are past the end of the page: the note says so, for one paragraph, for several, and for
/// what is typed.
#[test]
fn text_past_the_end_of_the_page_is_pointed_out() {
    const PAST: &str = "Part of this text is past the edge of the page.";
    let mut h = selecting(opened(page(180.0, "")));
    let before = rows(&h);
    let p = at(&h, FIRST, 3.0, 0.0);
    clicks(&mut h, p, 3);
    size(&mut h, "14");
    assert!(h.query_by_label(PAST).is_none());
    size(&mut h, "72");
    assert!(h.query_by_label(PAST).is_some());
    size(&mut h, "13");
    assert!(h.query_by_label(PAST).is_none(), "it is on the page again");
    for _ in 0..depth(&h) {
        assert!(h.execute("edit.undo"));
        h.run_steps(4);
    }
    assert_eq!(rows(&h), before);
    // Several paragraphs.
    let mut h = selecting(h);
    select_both(&mut h);
    size(&mut h, "48");
    assert!(h.query_by_label(PAST).is_some());
    // Typed.
    let mut h = selecting(opened(page(180.0, "")));
    assert!(h.execute("edit.edit_text"));
    h.run_steps(4);
    let last = at(&h, (30.0, 180.0, 12.0), 1.0, 0.0);
    clicks(&mut h, last, 1);
    key(&mut h, egui::Modifiers::NONE, Key::End);
    let mut said = Vec::new();
    for _ in 0..16 {
        key(&mut h, egui::Modifiers::NONE, Key::Enter);
        h.event(egui::Event::Text("more".into()));
        h.run_steps(3);
        said.push(h.query_by_label(PAST).is_some());
    }
    assert!(!said[0] && said[15] && said.is_sorted(), "{said:?}");
}

/// Of two paragraphs selected, one is bold already: Bold changes the other alone, and both stay what the next change is for, also
/// once there was room made.
#[test]
fn a_paragraph_that_had_the_format_stays_chosen_with_the_others() {
    let mut h = selecting(opened(page(180.0, "")));
    let p = at(&h, FIRST, 3.0, 0.0);
    clicks(&mut h, p, 3);
    size(&mut h, "13");
    press(&mut h, "Bold");
    let mut h = selecting(h);
    select_both(&mut h);
    let shown = |h: &App| control(h, "Font size").value().unwrap_or_default();
    assert_eq!(shown(&h), "", "two sizes");
    press(&mut h, "Bold");
    read(&mut h);
    assert_eq!((shown(&h).as_str(), depth(&h)), ("", 3), "both are chosen");
    size(&mut h, "12");
    read(&mut h);
    assert_eq!((run(&h, "The first").1, run(&h, "Below").1), (12.0, 12.0));
    // The first has the size already: the other one gets it, and room.
    let p = at(&h, FIRST, 3.0, 0.0);
    clicks(&mut h, p, 3);
    size(&mut h, "18");
    take_offer(&mut h);
    let mut h = selecting(h);
    let row = |h: &App, text: &str| rows(h).into_iter().find(|row| row.0.contains(text)).unwrap_or_else(|| panic!("no {text:?}"));
    let ((_, top, _), (_, end, _)) = (row(&h, "The first"), row(&h, "readable."));
    let (from, to) = (at(&h, (30.0, top, 18.0), 0.1, 0.0), at(&h, (30.0, end, 12.0), 14.0, 0.0));
    drag(&mut h, from, to);
    size(&mut h, "18");
    take_offer(&mut h);
    read(&mut h);
    assert_apart(&h);
    size(&mut h, "14");
    assert_eq!((run(&h, "The first").1, run(&h, "Below").1), (14.0, 14.0), "both are chosen still");
}
