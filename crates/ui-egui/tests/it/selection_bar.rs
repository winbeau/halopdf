//! The bar beside text selected on the page: over the selection and clear of it, with Bold and the text's colour first where
//! the text can take them.

use egui::accesskit::{Role, Toggled};
use egui::{Pos2, Rect};
use egui_kittest::kittest::{NodeT, Queryable};
use halopdf_engine::Edit;

use super::text_choice::{chosen, drag, selecting};
use super::text_format::{App, PLAIN_AT, ROWS_AT, at, clicks, depth, harness, run, selected};
use crate::support::{AppHarness as _, wait_until};

fn bar(h: &App) -> Rect {
    h.get_by_role_and_label(Role::Group, "Selection").rect()
}

fn button<'h>(h: &'h App, name: &'h str) -> egui_kittest::Node<'h> {
    h.get_by_role_and_label(Role::Group, "Selection").get_by_label(name)
}

/// Where the selected letters are on screen, those of glyphs `glyphs` of the first page.
fn letters(h: &App, glyphs: std::ops::RangeInclusive<usize>) -> Rect {
    glyphs.filter_map(|n| h.state().views[0].glyph_screen_rect(0, n)).fold(Rect::NOTHING, Rect::union)
}

/// The bar stands over all of the selection, wherever the drag ended, and covers no letter of it. Where there is no room over
/// it, it stands below.
#[test]
fn the_bar_stands_over_the_selection_and_covers_none_of_it() {
    let mut h = selecting(harness());
    let (from, to) = (at(&h, ROWS_AT, 2.1, 0.0), at(&h, ROWS_AT, 2.9, 1.0));
    drag(&mut h, from, to);
    let count = chosen(&h).unwrap().chars().count();
    assert!(count > 20, "two rows");
    let rows = Rect::from_two_pos(from, to);
    let shown = bar(&h);
    assert!(shown.bottom() <= rows.top(), "{shown:?} over {rows:?}");
    assert!((shown.center().x - to.x).abs() < 40.0, "where the drag ended: {shown:?}, {to:?}");

    // Scrolled so that the first row is right under the top of the window.
    let word = at(&h, PLAIN_AT, 3.5, 0.0);
    clicks(&mut h, word, 2);
    assert_eq!(chosen(&h).as_deref(), Some("words"));
    let row = letters(&h, 6..=10);
    let shown = bar(&h);
    assert!(shown.bottom() <= row.top(), "{shown:?} over {row:?}");
    // Scrolled up under the top of the pages, the row has no room over it at last.
    h.set_option("zoom", "300").unwrap();
    h.run_steps(6);
    let middle = h.state().views[0].viewport_rect().center();
    h.hover_at(middle);
    let mut under = false;
    for _ in 0..200 {
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -8.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Unknown,
        });
        h.run_steps(4);
        let (row, shown) = (letters(&h, 6..=10), bar(&h));
        assert!(!shown.intersects(row), "{shown:?} covers {row:?}");
        under = shown.top() >= row.bottom();
        if under {
            break;
        }
    }
    assert!(under, "it goes below in the end: {:?} {:?}", bar(&h), letters(&h, 6..=10));
}

/// Bold and the text's colour come first, as they are for the selected letters, and a press formats them.
#[test]
fn the_bar_begins_with_bold_and_the_colour() {
    let mut h = selecting(harness());
    let heavy: Pos2 = at(&h, PLAIN_AT, 7.6, 0.0);
    clicks(&mut h, heavy, 2);
    let place = |h: &App, name: &str| button(h, name).rect().left();
    let order = ["Bold", "Text color", "Add comment", "Highlight", "Copy"].map(|name| place(&h, name));
    assert!(order.is_sorted(), "{order:?}");
    let bold = |h: &App| button(h, "Bold").accesskit_node().toggled().unwrap_or(Toggled::False);
    assert_eq!(bold(&h), Toggled::True);
    button(&h, "Bold").click();
    h.run_steps(5);
    assert_eq!((run(&h, "heavy").0, run(&h, "ones").0, depth(&h), selected(&h).as_str()), (false, true, 1, "heavy"));

    let mut h = selecting(harness());
    let words = at(&h, PLAIN_AT, 3.5, 0.0);
    clicks(&mut h, words, 2);
    assert_eq!(bold(&h), Toggled::False);
    button(&h, "Text color").click();
    h.run_steps(5);
    assert!(h.query_all_by_role_and_label(Role::Dialog, "Text color").next().is_some(), "the colour picker opens");
}

/// Over two pages the letters can't be formatted from here: the two buttons are off, and the others are there.
#[test]
fn what_cannot_be_formatted_leaves_bold_off_in_the_bar() {
    let mut h = harness();
    let ctx = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx, Edit::DuplicatePages { pages: vec![0], at: Some(1) }));
    let mut h = selecting(h);
    let two = halopdf_pages::ui::TextSelection::new(1, halopdf_pages::ui::TextSpan::run(3, 0, 4));
    h.state_mut().views[0].session.text.selection = Some(two);
    wait_until(&mut h, "both pages", |app| app.views[0].has_page_text(1));
    h.run_steps(4);
    assert!(button(&h, "Bold").accesskit_node().is_disabled() && button(&h, "Text color").accesskit_node().is_disabled());
    assert!(!button(&h, "Highlight").accesskit_node().is_disabled());
}
