//! The swatch palette and the swatch table through the fixture.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use egui::{Key, Modifiers, Vec2};
use halopdf_behavior::{EditEvent, Mixed, Selection};
use halopdf_color_ui::ui::{SwatchPalette, SwatchPaletteOutput};
use halopdf_theme::Srgba;
use halopdf_ui::choice::SwatchTable;
use halopdf_ui::contract::Role;
use halopdf_ui::contract::tooltip::DELAY;
use halopdf_ui::contract::{Bind, Show as _};
use halopdf_ui::runtime::env::Label;
use halopdf_ui::runtime::requests::ColorRequest;
use halopdf_ui::testing::pointer::moved;
use halopdf_ui::testing::{Fixture, trial};

const RED: Srgba = Srgba::rgb(1.0, 0.0, 0.0);
const BLUE: Srgba = Srgba::rgb(0.0, 0.0, 1.0);

const PALETTE_WIDE: Vec2 = Vec2::new(600.0, 300.0);

const SWATCHES: [(&str, [f32; 3]); 6] = [
    ("Red", [0.90, 0.28, 0.30]),
    ("Orange", [0.97, 0.42, 0.08]),
    ("Green", [0.19, 0.64, 0.42]),
    ("Teal", [0.07, 0.65, 0.58]),
    ("Blue", [0.24, 0.39, 0.87]),
    ("Violet", [0.56, 0.31, 0.78]),
];

/// A palette over `SWATCHES` choosing the colour the test sets.
struct PaletteRig {
    fixture: Fixture,
    events: Rc<Cell<usize>>,
}

impl PaletteRig {
    fn new(start: Srgba, room: Vec2) -> Self {
        let swatches: Vec<(Label, Srgba)> = SWATCHES.iter().map(|(name, [r, g, b])| (Label::from(*name), Srgba::rgb(*r, *g, *b))).collect();
        let events = Rc::new(Cell::new(0));
        let (c, e) = (Rc::new(Cell::new(start)), events.clone());
        let mut fixture = Fixture::new(move |ui| {
            let mut current = c.get();
            let shown = SwatchPalette::new("Swatches", Bind::bound(&mut current), &swatches).show(ui);
            // A second Tab stop for the Tab that leaves the palette to land on.
            let _ = halopdf_ui::buttons::Button::new("After").show(ui);
            c.set(current);
            e.set(e.get() + usize::from(shown.edit.is_some()));
        });
        fixture.room(room);
        fixture.settle();
        PaletteRig { fixture, events }
    }

    fn focused(&self) -> Option<String> {
        let tree = self.fixture.tree();
        tree.name_of(halopdf_ui::testing::access::focused_key(tree)).map(str::to_owned)
    }
}

/// Up and Down walk the wrapped rows of the palette to the swatch in the same column.
#[trial]
fn the_palette_arrows_walk_the_wrapped_grid() {
    // Three to a row: Red Orange Green / Teal Blue Violet. The room is three cells and the gaps the wide rig lays out.
    let wide = PaletteRig::new(Srgba::rgb(0.19, 0.64, 0.42), PALETTE_WIDE);
    let (first, third) = (wide.fixture.by_label("Red").expect("red").rect, wide.fixture.by_label("Green").expect("green").rect);
    let narrow = Vec2::new(third.max.x + first.min.x, PALETTE_WIDE.y);
    let mut rig = PaletteRig::new(Srgba::rgb(0.19, 0.64, 0.42), narrow);
    let (red, teal) = (rig.fixture.by_label("Red").expect("red").rect, rig.fixture.by_label("Teal").expect("teal").rect);
    assert!(teal.min.y > red.min.y, "the palette wrapped");
    rig.fixture.key(Key::Tab, Modifiers::NONE);
    let steps = [
        (Key::ArrowDown, "Violet"),
        (Key::ArrowUp, "Green"),
        (Key::ArrowUp, "Green"),
        (Key::ArrowRight, "Teal"),
        (Key::ArrowLeft, "Green"),
        (Key::ArrowLeft, "Orange"),
        (Key::ArrowDown, "Blue"),
        (Key::ArrowRight, "Violet"),
        (Key::ArrowRight, "Violet"),
    ];
    for (key, expected) in steps {
        rig.fixture.key(key, Modifiers::NONE);
        assert_eq!(rig.focused().as_deref(), Some(expected), "{key:?}");
    }
    assert_eq!(rig.events.get(), 0);
}

/// What a palette reported over the passes since the last `take`.
#[derive(Default)]
struct PaletteReports {
    edits: Vec<EditEvent<Srgba>>,
    requests: Vec<ColorRequest>,
    picked: Vec<Srgba>,
}

type Reports = Rc<RefCell<PaletteReports>>;

/// Collects what one pass of a palette reported.
fn collect(reports: &Reports, shown: SwatchPaletteOutput) {
    let mut reports = reports.borrow_mut();
    reports.edits.extend(shown.edit);
    reports.requests.extend(shown.pick_color);
    reports.picked.extend(shown.picked);
}

fn palette_swatches() -> Vec<(Label, Srgba)> {
    SWATCHES.iter().map(|(name, [r, g, b])| (Label::from(*name), Srgba::rgb(*r, *g, *b))).collect()
}

/// The colour of `SWATCHES` named `name`.
fn swatch(name: &str) -> Srgba {
    SWATCHES.iter().find(|(n, _)| *n == name).map(|(_, [r, g, b])| Srgba::rgb(*r, *g, *b)).unwrap_or_else(|| panic!("no swatch {name}"))
}

const RECENT: [Srgba; 1] = [Srgba::rgb(0.40, 0.10, 0.50)];

/// Activating the Other… cell files a request keyed by the host's key at the bound colour and sets nothing; a pick in
/// the recent row is one `Set` of its colour; a click on the swatch of the bound colour reports `picked` and no edit.
#[trial]
fn the_other_cell_files_a_request_at_the_colour_and_a_recent_pick_sets_it() {
    let swatches = palette_swatches();
    let green = swatch("Green");
    let bound = Rc::new(Cell::new(green));
    let reports = Reports::default();
    let (c, r) = (bound.clone(), reports.clone());
    let mut fixture = Fixture::new(move |ui| {
        let mut current = c.get();
        let shown = SwatchPalette::new("Swatches", Bind::bound(&mut current), &swatches)
            .other("custom", "Other colour…")
            .recent("Recent colours", &RECENT)
            .show(ui);
        c.set(current);
        collect(&r, shown);
    });
    fixture.room(PALETTE_WIDE).settle();
    let other = fixture.by_label("Other colour…").expect("the Other… cell is named by its label");
    let palette = fixture.by_label("Swatches").expect("the palette's list box");
    assert!(palette.rect.contains_rect(other.rect), "the Other… cell is a cell of the palette's table: {other:?} in {palette:?}");

    fixture.click(&other).settle();
    let taken = std::mem::take(&mut *reports.borrow_mut());
    assert_eq!(taken.requests.len(), 1, "one request for one activation");
    assert_eq!(taken.requests[0].key, "custom", "the request carries the host's key");
    assert_eq!(taken.requests[0].color.map(Srgba::to_rgba), Some(green.to_rgba()), "the picker opens at the bound colour");
    assert!(taken.edits.is_empty() && taken.picked.is_empty(), "the Other… cell sets nothing");
    assert_eq!(bound.get().to_rgba(), green.to_rgba(), "the bound colour stays");

    let recent = fixture.by_label(&RECENT[0].to_hex()).expect("a recent colour is named by its hex");
    fixture.click(&recent).settle();
    let taken = std::mem::take(&mut *reports.borrow_mut());
    assert!(taken.requests.is_empty(), "a recent pick files no request");
    assert_eq!(taken.edits.len(), 1, "one edit for one recent pick");
    assert!(
        matches!(&taken.edits[0], EditEvent::Set { before: Mixed::Same(before), after, .. }
            if before.to_rgba() == green.to_rgba() && after.to_rgba() == RECENT[0].to_rgba()),
        "a Set from the bound colour to the recent one: {:?}",
        taken.edits[0]
    );
    assert_eq!(bound.get().to_rgba(), RECENT[0].to_rgba(), "the recent pick is written");

    let violet = fixture.by_label("Violet").expect("violet");
    fixture.click(&violet).settle();
    let _ = std::mem::take(&mut *reports.borrow_mut());
    assert_eq!(bound.get().to_rgba(), swatch("Violet").to_rgba());
    // Past the double-click time, so the repeat is a single click of its own.
    fixture.advance(1.0);
    let violet = fixture.by_label("Violet").expect("violet");
    fixture.click(&violet).settle();
    let taken = std::mem::take(&mut *reports.borrow_mut());
    assert!(taken.edits.is_empty(), "a click on the bound colour changes nothing: {:?}", taken.edits);
    assert_eq!(taken.picked.iter().map(|c| c.to_rgba()).collect::<Vec<_>>(), [swatch("Violet").to_rgba()], "and still reports the pick");
}

/// A palette over a colour that may be none, bound to no colour: no swatch is selected and Tab enters on the first;
/// a click writes `Same(Some(colour))` and reports one `Set` from `Mixed`.
#[trial]
fn an_optional_palette_bound_to_no_colour_selects_nothing_and_a_pick_writes_a_colour() {
    let swatches = palette_swatches();
    let bound = Rc::new(Cell::new(Mixed::<Option<Srgba>>::Same(None)));
    let reports = Reports::default();
    let (c, r) = (bound.clone(), reports.clone());
    let mut fixture = Fixture::new(move |ui| {
        let mut current = c.get();
        let shown = SwatchPalette::optional("Swatches", Bind::bound_mixed(&mut current), &swatches).show(ui);
        let _ = halopdf_ui::buttons::Button::new("After").show(ui);
        c.set(current);
        collect(&r, shown);
    });
    fixture.room(PALETTE_WIDE).settle();
    for (name, _) in SWATCHES {
        let cell = fixture.by_label(name).unwrap_or_else(|| panic!("the {name} cell"));
        assert_ne!(fixture.tree().selected_of(cell.node), Some(true), "no colour selects no swatch, {name} is selected");
    }
    fixture.key(Key::Tab, Modifiers::NONE);
    let tree = fixture.tree();
    assert_eq!(tree.name_of(halopdf_ui::testing::access::focused_key(tree)), Some("Red"), "Tab enters on the first swatch");

    let blue = fixture.by_label("Blue").expect("blue");
    fixture.click(&blue).settle();
    let written = bound.get();
    assert!(matches!(written, Mixed::Same(Some(color)) if color.to_rgba() == swatch("Blue").to_rgba()), "the pick is written: {written:?}");
    let taken = std::mem::take(&mut *reports.borrow_mut());
    assert_eq!(taken.edits.len(), 1, "one edit for one pick");
    assert!(
        matches!(&taken.edits[0], EditEvent::Set { before: Mixed::Mixed, after, .. } if after.to_rgba() == swatch("Blue").to_rgba()),
        "a Set from no colour, reported as from Mixed: {:?}",
        taken.edits[0]
    );
    let blue = fixture.by_label("Blue").expect("blue");
    assert_eq!(fixture.tree().selected_of(blue.node), Some(true), "the written colour's swatch is selected");
}

/// `count` entries of a colour table, each named by its index.
fn table_entries(count: usize) -> Vec<(Label, Srgba)> {
    (0..count).map(|i| (Label::from(format!("Index {i}")), Srgba::rgb(i as f32 / count as f32, 0.5, 0.25))).collect()
}

/// The component runs of a settled pass of a table of `count` entries.
fn settled_table_runs(count: usize) -> u32 {
    let entries = table_entries(count);
    let mut fixture = Fixture::new(move |ui| {
        let _ = SwatchTable::new("Color Table", &entries).per_row(8).show_all(ui);
    });
    fixture.room(Vec2::new(400.0, 400.0)).settle().idle(1);
    halopdf_ui::testing::last_pass_runs(fixture.ctx()).iter().map(|(_, runs)| runs).sum()
}

/// A table's cells are members of its run: a settled pass runs as many components for 64 cells as for 4.
#[trial]
fn a_swatch_table_runs_as_many_components_for_many_cells_as_for_few() {
    let (few, many) = (settled_table_runs(4), settled_table_runs(64));
    assert!(few > 0, "the table runs");
    assert_eq!(few, many, "the runs grow with the cells: {few} for 4 cells, {many} for 64");
}

/// A spanning table of 4 cells to a row: the cells of a row cover the table's width edge to edge, each next to the one
/// before without overlap, and the second row starts under the first.
#[trial]
fn a_spanning_swatch_table_divides_its_width_among_a_rows_cells() {
    let entries = table_entries(8);
    let mut fixture = Fixture::new(move |ui| {
        let _ = SwatchTable::new("Color Table", &entries).per_row(4).span(true).show_all(ui);
    });
    fixture.room(Vec2::new(400.0, 200.0)).settle();
    let table = fixture.by_role(Role::LIST_BOX).first().expect("the table").rect;
    let cell = |i: usize| fixture.by_label(&format!("Index {i}")).unwrap_or_else(|| panic!("cell {i}")).rect;
    let row: Vec<_> = (0..4).map(cell).collect();
    assert!((row[0].left() - table.left()).abs() < 0.5, "the first cell starts at the table's edge: {row:?} in {table:?}");
    assert!((row[3].right() - table.right()).abs() < 0.5, "the last cell ends at the table's edge: {row:?} in {table:?}");
    for pair in row.windows(2) {
        assert!(pair[1].left() >= pair[0].right() - 0.5 && pair[1].left() <= pair[0].right() + 0.5, "cells touch without overlap: {pair:?}");
    }
    assert!(row[0].width() > row[0].height(), "a spanning cell is wider than the square cell: {:?}", row[0]);
    assert!(cell(4).top() >= row[0].bottom() - 0.5 && (cell(4).left() - row[0].left()).abs() < 0.5, "the fifth cell starts the second row");
}

/// A table's cell is a list box option named by its entry with the colour as its value; a click selects it, and the
/// pointer's rest shows its name.
#[trial]
fn a_swatch_table_cell_reports_its_colour_selects_on_click_and_shows_its_name() {
    let entries: Vec<(Label, Srgba)> = [("Red", RED), ("Blue", BLUE)].into_iter().map(|(name, color)| (Label::from(name), color)).collect();
    let chosen = Rc::new(RefCell::new(Selection::<usize>::default()));
    let held = Rc::clone(&chosen);
    let mut fixture = Fixture::new(move |ui| {
        let mut selection = held.borrow().clone();
        let _ = SwatchTable::new("Color Table", &entries).tips(true).selection(Bind::bound(&mut selection)).show_all(ui);
        *held.borrow_mut() = selection;
    });
    fixture.room(Vec2::new(400.0, 200.0)).settle();
    let options = fixture.by_role(Role::LIST_BOX_OPTION);
    assert_eq!(options.len(), 2, "one option per entry");
    let blue = fixture.by_label("Blue").expect("the Blue cell is named by its entry");
    assert_eq!(fixture.tree().value_of(blue.node), Some(BLUE.to_hex().as_str()), "the cell's value is its colour");
    fixture.click(&blue).settle();
    assert_eq!(chosen.borrow().items, [1], "a click selects the cell");
    let blue = fixture.by_label("Blue").expect("blue");
    assert_eq!(fixture.tree().selected_of(blue.node), Some(true), "the selected cell reports it");
    assert!(!fixture.texts().iter().any(|run| run.text == "Red"), "no tooltip before the rest");
    let red = fixture.by_label("Red").expect("red");
    fixture.frame(vec![moved(red.center())]);
    fixture.advance(DELAY);
    fixture.settle();
    assert!(fixture.texts().iter().any(|run| run.text == "Red"), "the pointer's rest on a cell shows its name");
}
