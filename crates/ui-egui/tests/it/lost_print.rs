//! The Print dialog's printer: the default one of a list read in the background, and the search in the list of a large fleet.

use std::sync::Arc;

use egui::accesskit::Role;
use egui::{Key, Rect};
use egui_kittest::kittest::{NodeT, Queryable};
use halopdf_system_print::ui::Destination;

use crate::print::{Rig, harness, list_printers, printer};

fn to(name: &str) -> Destination {
    Destination::Printer(name.to_owned())
}

/// The default printer is the one chosen when the list, read in the background, arrives, unless a destination was picked
/// meanwhile. The list read anew does not undo a pick either.
#[test]
fn printers_listed_in_the_background_preselect_the_default_unless_one_was_picked() {
    let listed = || Arc::new(|| vec![printer("Attic", false), printer("Office", true), printer("Studio", false)]);
    let mut h = harness();
    h.state_mut().printer_source = Some(listed());
    h.open();
    assert!(h.hosted().state().discovering(), "the list is being read, and the dialog is there");
    h.settle();
    assert_eq!(h.destination(), to("Office"));
    h.pick(Some("Studio"));
    h.reopen();
    assert_eq!(h.destination(), to("Studio"), "the pick outlives the next list");

    let mut h = harness();
    h.state_mut().printer_source = Some(listed());
    h.open();
    h.pick(None);
    assert!(h.hosted().state().discovering());
    h.settle();
    assert_eq!(h.destination(), Destination::File, "Save as PDF, picked before the list was there, stays");
}

/// A fleet of 200 queues and one with a long name, the printer list open.
fn fleet() -> Rig {
    let mut names: Vec<String> = (0..200).map(|i| format!("Floor {:02} Printer {i:03}", i / 10)).collect();
    names.push(LONG.to_owned());
    let mut h = harness();
    list_printers(&mut h, &names.iter().map(String::as_str).collect::<Vec<_>>());
    h.open();
    h.settle();
    assert_eq!(h.destination(), to("Floor 00 Printer 000"));
    h.get_by_role_and_label(Role::ComboBox, "Printer").click();
    h.run_steps(4);
    h
}

const LONG: &str = "Zentrale Verwaltung Gebäude Nord, drittes Obergeschoss, Farblaserdrucker mit Heftung und Lochung (Kostenstelle 4711)";

fn options(h: &Rig) -> Vec<(String, Rect)> {
    let mut rows: Vec<(String, Rect)> =
        h.query_all_by_role(Role::ListBoxOption).filter_map(|n| Some((n.accesskit_node().label()?, n.rect()))).collect();
    rows.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
    rows
}

fn search(h: &mut Rig, text: &str) {
    h.event(egui::Event::Text(text.to_owned()));
    h.run_steps(4);
}

fn search_field(h: &Rig) -> Rect {
    h.query_all_by(|n| matches!(n.role(), Role::SearchInput | Role::TextInput) && n.label().is_some_and(|l| l.starts_with("Search printers")))
        .next()
        .expect("the list has its search field")
        .rect()
}

/// Typing narrows the list, whatever the case, and chooses nothing; closed, the choice is as it was, and the list opens
/// whole again.
#[test]
fn printer_picker_filters_a_large_fleet_without_changing_the_selection() {
    let mut h = fleet();
    search_field(&h);
    search(&mut h, "pRINTER 12");
    let shown: Vec<String> = options(&h).into_iter().map(|(name, _)| name).filter(|name| name != "Save as PDF").collect();
    assert_eq!(shown.len(), 10, "{shown:?}");
    assert!(shown.iter().all(|name| name.contains("Printer 12")), "{shown:?}");
    assert_eq!(h.destination(), to("Floor 00 Printer 000"), "typing chooses nothing");
    // Escape takes back what was typed, then closes the list, and the dialog stays.
    h.key_press(Key::Escape);
    h.run_steps(4);
    assert!(options(&h).len() > 11, "the list is whole again: {:?}", options(&h));
    h.key_press(Key::Escape);
    h.run_steps(4);
    assert!(options(&h).is_empty() && h.is_open());
    assert_eq!(h.destination(), to("Floor 00 Printer 000"));
    h.get_by_role_and_label(Role::ComboBox, "Printer").click();
    h.run_steps(4);
    search(&mut h, "printer 123");
    let (_, row) = options(&h).into_iter().find(|(name, _)| name.contains("Printer 123")).expect("found");
    crate::support::input::click_at(&mut *h, row.center(), crate::support::input::Button::Primary);
    h.run_steps(4);
    assert_eq!(h.destination(), to("Floor 12 Printer 123"));
}

/// With no printer of that name the list says so and still offers Save as PDF, which can be chosen.
#[test]
fn printer_picker_keeps_save_as_pdf_available_when_the_filter_matches_nothing() {
    let mut h = fleet();
    search(&mut h, "no such queue");
    let rows = options(&h);
    assert_eq!(rows.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["Save as PDF"]);
    assert_eq!(h.destination(), to("Floor 00 Printer 000"));
    crate::support::input::click_at(&mut *h, rows[0].1.center(), crate::support::input::Button::Primary);
    h.run_steps(4);
    assert_eq!(h.destination(), Destination::File);
}

/// The printers scroll under the search field, which stays where it is; a long name is inside the list whole, and Save as
/// PDF comes after the last one.
#[test]
fn printer_picker_scrolls_long_names_without_losing_the_search_or_pdf_choice() {
    let mut h = fleet();
    let field = search_field(&h);
    let window = h.ctx.content_rect();
    let first = options(&h).first().expect("the list is open").1;
    let list = Rect::from_min_max(first.min, egui::pos2(first.right(), (first.top() + 200.0).min(window.bottom())));
    let shown =
        |h: &Rig, wanted: &str| options(h).into_iter().find(|(name, rect)| name == wanted && window.contains_rect(*rect)).map(|(_, rect)| rect);
    for _ in 0..200 {
        crate::support::drive::wheel_over(&mut h, list, -200.0);
        assert_eq!(search_field(&h), field, "the search stays");
        if shown(&h, "Save as PDF").is_some() {
            break;
        }
    }
    let long = shown(&h, LONG).unwrap_or_else(|| panic!("the last printer is reached: {:?}", options(&h)));
    assert!((long.left() - first.left()).abs() < 1.0 && (long.right() - first.right()).abs() < 1.0, "{long:?} beside {first:?}");
    let pdf = shown(&h, "Save as PDF").expect("and Save as PDF under it");
    assert!(pdf.top() >= long.bottom());
    crate::support::input::click_at(&mut *h, pdf.center(), crate::support::input::Button::Primary);
    h.run_steps(4);
    assert_eq!(h.destination(), Destination::File);
}
