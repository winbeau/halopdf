//! The print panel: finding a printer in a long list.

use std::cell::RefCell;
use std::rc::Rc;

use egui::Vec2;
use halopdf_system_print::ui::{Destination, PrintPanel, Printer, Settings};
use halopdf_ui::contract::{Bind, Role};
use halopdf_ui::testing::{Fixture, trial};

/// The long last queue of the trial fleet.
const LAST: &str = "München Satellite 119 - Engineering floor 4 (network queue) - colour duplex device, Building North";

/// A searchable panel over a fleet of 120 queues, Save as PDF after them, the first queue the default and chosen; the
/// settings it edits.
fn fleet(room: Vec2) -> (Fixture, Rc<RefCell<Settings>>) {
    use halopdf_system_print::ui::Destinations;
    let settings = Rc::new(RefCell::new(Settings::default()));
    let first = "Office 000 - Engineering floor 4 (network queue)";
    settings.borrow_mut().destination = Destination::Printer(first.into());
    let shown = Rc::clone(&settings);
    let mut printers: Vec<Printer> =
        (0..119).map(|i| Printer::new(format!("Office {i:03} - Engineering floor 4 (network queue)")).is_default(i == 0)).collect();
    printers.push(Printer::new(LAST));
    let mut fixture = Fixture::new(move |ui| {
        let _ = PrintPanel::new(Bind::bound(&mut *shown.borrow_mut()), &printers)
            .destinations(Destinations::PrintersAndFile)
            .printer_search(true)
            .show(ui);
    });
    fixture.room(room);
    fixture.settle();
    (fixture, settings)
}

/// Opens the printer list, which shows `value`.
fn open_list(fixture: &mut Fixture, value: &str) {
    let list =
        fixture.by_role(Role::COMBO_BOX).into_iter().find(|list| fixture.tree().value_of(list.node).is_some_and(|shown| shown.starts_with(value)));
    let list = list.unwrap_or_else(|| panic!("the printer list shows {value}"));
    fixture.click(&list).idle(3);
}

/// Searching folds the names and changes no choice; a pick chooses and closes the list, and the list opens again on
/// the whole fleet (upstream PdfCraft printer_picker_filters_a_large_fleet_without_changing_the_selection).
#[trial]
fn printer_picker_filters_a_large_fleet_without_changing_the_selection() {
    let (mut fixture, settings) = fleet(Vec2::new(1400.0, 900.0));
    let initial = settings.borrow().destination.clone();
    open_list(&mut fixture, "Office 000");
    let search = fixture.by_label("Search printers").expect("the search field heads the list");
    assert!(search.rect.width() > 350.0, "room for long device names: {:?}", search.rect);
    fixture.type_text("  MÜNCHEN satellite  ").idle(3);
    assert_eq!(settings.borrow().destination, initial, "typing is not a printer choice");
    assert!(fixture.by_label("Office 001 - Engineering floor 4 (network queue)").is_none(), "the search hides the other queues");
    let last = fixture.by_label(LAST).expect("the search finds the queue");
    fixture.click(&last).idle(3);
    assert_eq!(settings.borrow().destination, Destination::Printer(LAST.into()), "the pick chooses the queue");
    assert!(fixture.by_label("Search printers").is_none(), "choosing closes the list");

    open_list(&mut fixture, "München");
    let search = fixture.by_label("Search printers").expect("the list opens again");
    assert!(fixture.tree().value_of(search.node).is_none_or(str::is_empty), "the search starts empty: the whole fleet shows again");
    assert!(fixture.by_label("No printers match.").is_none());
}

/// Save as PDF stays a destination when no queue matches the search, and choosing it does not print
/// (upstream printer_picker_keeps_save_as_pdf_available_when_the_filter_matches_nothing).
#[trial]
fn printer_picker_keeps_save_as_pdf_available_when_the_filter_matches_nothing() {
    let (mut fixture, settings) = fleet(Vec2::new(1400.0, 900.0));
    let initial = settings.borrow().destination.clone();
    open_list(&mut fixture, "Office 000");
    let search = fixture.by_label("Search printers").expect("the search field heads the list");
    fixture.click(&search).idle(2);
    assert!(fixture.by_label("Search printers").is_some(), "a click in the search keeps the list open");
    fixture.type_text("no-such-printer").idle(3);
    assert!(fixture.by_label("No printers match.").is_some(), "the list says no queue matches");
    assert_eq!(settings.borrow().destination, initial);
    let pdf = fixture.by_label("Save as PDF").expect("Save as PDF stays in the list");
    fixture.click(&pdf).idle(3);
    assert_eq!(settings.borrow().destination, Destination::File, "the pick chooses Save as PDF");
    assert!(fixture.by_label("Search printers").is_none(), "choosing closes the list");
}

/// In a smaller window the list keeps long names within the screen, the search and Save as PDF on it, and reopens
/// with the chosen queue in sight (upstream printer_picker_scrolls_long_names_without_losing_the_search_or_pdf_choice).
#[trial]
fn printer_picker_scrolls_long_names_without_losing_the_search_or_pdf_choice() {
    let size = Vec2::new(1024.0, 768.0);
    let (mut fixture, settings) = fleet(size);
    open_list(&mut fixture, "Office 000");
    fixture.type_text("münchen").idle(3);
    let last = fixture.by_label(LAST).expect("the search finds the queue");
    assert!(last.rect.left() >= 0.0 && last.rect.right() <= size.x, "the long name stays within the screen: {:?}", last.rect);
    fixture.click(&last).idle(3);
    assert_eq!(settings.borrow().destination, Destination::Printer(LAST.into()));

    open_list(&mut fixture, "München");
    let search = fixture.by_label("Search printers").expect("the search field heads the list").rect;
    let row = fixture.by_label(LAST).expect("the chosen queue shows").rect;
    assert!(search.top() >= 0.0 && row.top() >= search.bottom() && row.bottom() <= size.y, "the chosen queue {row:?} is in sight on reopening");
    fixture.key(egui::Key::End, egui::Modifiers::NONE).idle(3);
    let pdf = fixture.by_label("Save as PDF").expect("Save as PDF ends the list").rect;
    assert!(pdf.bottom() <= size.y, "Save as PDF is on screen: {pdf:?}");
    let pdf = fixture.by_label("Save as PDF").expect("Save as PDF ends the list");
    fixture.click(&pdf).idle(3);
    assert_eq!(settings.borrow().destination, Destination::File, "the PDF row is clickable with the whole fleet shown");
}
