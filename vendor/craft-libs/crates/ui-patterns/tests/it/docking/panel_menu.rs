//! A group's panel menu: its button is the group's own part, its menu a popup of the group, and its command rows reach
//! that group's command scope.

use craft_behavior::Axis;
use craft_behavior::PartKey;
use craft_behavior::dock::{Action, Column, DockEdge, Group, Layout, Node, SplitSize, Workspace};
use craft_ui::contract::{Bind, BodyCx, PlainData, Role, ShowContainer as _, Tracked};
use craft_ui::docking::{DockConfig, DockPanels, PanelSpec, PanelSpecs, WindowMenuRows};
use craft_ui::menu::{Menu, PanelRow};
use craft_ui::patterns::dock::DockArea;
use craft_ui::testing::{Fixture, Target, trial};
use egui::{Key, Modifiers, Ui, Vec2};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// Panels named by number.
#[derive(PlainData)]
struct Specs;

impl PanelSpecs<usize> for Specs {
    fn spec(&self, panel: &usize) -> PanelSpec {
        PanelSpec::new(format!("Panel {panel}"))
    }
}

struct Panels;

impl DockPanels<usize> for Panels {
    fn body(&mut self, _: &usize, _: &mut Ui, _: &mut BodyCx<'_>) {}

    /// A host row, so each group shows its panel menu button.
    fn panel_rows(&mut self, _: &usize) -> Vec<PanelRow> {
        vec![PanelRow::Separator]
    }
}

/// With the first group's tabs focused, Float in the second group's panel menu floats the second group's panel.
#[trial]
fn a_panel_menu_command_reaches_the_group_whose_button_opened_it() {
    let root = Node::split(Axis::X, SplitSize::Ratio(0.5), Node::tabs(vec![0, 1], 0), Node::tabs(vec![2, 3], 0));
    let workspace = Rc::new(RefCell::new(Arc::new(Workspace::new(Layout::new(Some(root), Vec::new())))));
    let (held, specs) = (Rc::clone(&workspace), Tracked::new(Specs));
    let mut fixture = Fixture::new(move |ui| {
        let mut shown = held.borrow().clone();
        DockArea::new("Dock", Bind::bound(&mut shown), &specs, &mut Panels, DockConfig::default()).show(ui);
        *held.borrow_mut() = shown;
    });
    fixture.room(Vec2::new(1200.0, 600.0)).settle();
    let first = fixture.by_label("Panel 0").expect("the first group's tab");
    fixture.click(&first).idle(1);
    let buttons: Vec<_> =
        fixture.by_role(Role::BUTTON).into_iter().filter(|button| fixture.tree().name_of(button.node) == Some("Panel Menu")).collect();
    assert_eq!(buttons.len(), 2, "each group shows its panel menu button");
    fixture.click(&buttons[1]).idle(2);
    let float = fixture.by_label("Float").expect("the menu's Float row");
    fixture.click(&float).idle(2);
    let shown = workspace.borrow();
    let layout = shown.layout();
    let floated: Vec<usize> = layout.floating.iter().flat_map(|window| window.panels().copied().collect::<Vec<_>>()).collect();
    assert_eq!(floated, vec![2], "Float reaches the group whose menu ran it");
}

/// The group's header parts at its end edge come after its tabs in Tab order, in the order they sit: the drag band,
/// then the panel menu button.
#[trial]
fn tab_reaches_the_tabs_then_the_drag_band_then_the_panel_menu_button() {
    let mut workspace = Arc::new(Workspace::new(Layout::new(Some(Node::tabs(vec![0, 1], 0)), Vec::new())));
    let specs = Tracked::new(Specs);
    let mut fixture = Fixture::new(move |ui| {
        DockArea::new("Dock", Bind::bound(&mut workspace), &specs, &mut Panels, DockConfig::default()).show(ui);
    });
    fixture.room(Vec2::new(800.0, 600.0)).settle();
    let tab = fixture.by_label("Panel 0").expect("the group's tab");
    fixture.click(&tab).idle(1);
    let mut parts = Vec::new();
    for _ in 0..2 {
        fixture.key(Key::Tab, Modifiers::NONE).idle(1);
        parts.push(fixture.focused_stop().and_then(|(_, part)| part).map(|part| part.key));
    }
    assert_eq!(parts, vec![Some(PartKey::new("grip")), Some(PartKey::new("panel_menu"))], "Tab order after the tabs");
}

/// A panel in a column collapsed to icons shows in its flyout: its Window menu row opens the flyout, is checked while
/// the flyout is open, and closes it on a second pick; the row of a panel elsewhere asks for an action instead.
#[trial]
fn the_window_menu_opens_and_closes_the_flyout_of_a_panel_in_a_collapsed_column() {
    let mut iconic = Column::new(vec![Group::new(vec![2], 0)]);
    iconic.iconic = true;
    let dock = Node::dock(DockEdge::Start, vec![iconic]);
    let layout = Layout::new(Some(Node::split(Axis::X, SplitSize::FixedFirst(40.0), dock, Node::tabs(vec![1], 0))), Vec::new());
    let flyout: Rc<RefCell<Option<usize>>> = Rc::default();
    let actions: Rc<RefCell<Vec<Action<usize>>>> = Rc::default();
    let (open, taken) = (Rc::clone(&flyout), Rc::clone(&actions));
    let mut fixture = Fixture::new(move |ui| {
        let shown = *open.borrow();
        let mut menu_open = true;
        Menu::new("Window").open(Bind::bound(&mut menu_open)).show(ui, |ui, _| {
            let out = WindowMenuRows::new(&layout, &Tracked::new(Specs), &[1, 2]).flyout(shown.as_ref()).show(ui);
            if let Some(next) = out.flyout {
                *open.borrow_mut() = next;
            }
            taken.borrow_mut().extend(out.action);
        });
    });
    fixture.settle();
    for expected in [Some(2), None] {
        let row = fixture.by_label("Panel 2").expect("the collapsed panel's row shows");
        fixture.click(&row).settle();
        assert_eq!(*flyout.borrow(), expected, "the row opens, then closes, the panel's flyout");
    }
    assert!(actions.borrow().is_empty(), "the collapsed panel's row changes no layout: {:?}", actions.borrow());
    let row = fixture.by_label("Panel 1").expect("the docked panel's row shows");
    fixture.click(&row).settle();
    assert_eq!(*actions.borrow(), vec![Action::close(1)], "the row of a showing panel closes it");
    assert_eq!(*flyout.borrow(), None, "and leaves the flyout alone");
}

/// Floats panel 2 through the panel menu of the second group.
fn float_second_group(fixture: &mut Fixture) {
    let buttons: Vec<_> =
        fixture.by_role(Role::BUTTON).into_iter().filter(|button| fixture.tree().name_of(button.node) == Some("Panel Menu")).collect();
    fixture.click(&buttons[1]).idle(2);
    let float = fixture.by_label("Float").expect("the menu's Float row");
    fixture.click(&float).idle(2);
}

/// An undo that brings back the workspace from before a float keeps the area's next window off the id the undone
/// window had: the area remembers the ids it has shown.
#[trial]
fn a_window_floated_after_an_undo_takes_a_new_id() {
    let root = Node::split(Axis::X, SplitSize::Ratio(0.5), Node::tabs(vec![0, 1], 0), Node::tabs(vec![2, 3], 0));
    let workspace = Rc::new(RefCell::new(Arc::new(Workspace::new(Layout::new(Some(root), Vec::new())))));
    let (held, specs) = (Rc::clone(&workspace), Tracked::new(Specs));
    let mut fixture = Fixture::new(move |ui| {
        DockArea::new("Dock", Bind::bound(&mut *held.borrow_mut()), &specs, &mut Panels, DockConfig::default()).show(ui);
    });
    fixture.room(Vec2::new(1200.0, 600.0)).settle();
    let older = Arc::clone(&workspace.borrow());
    float_second_group(&mut fixture);
    let undone: Vec<u64> = workspace.borrow().layout().floating.iter().map(|window| window.id).collect();
    assert_eq!(undone.len(), 1, "Float made a window");
    *workspace.borrow_mut() = older;
    fixture.settle();
    float_second_group(&mut fixture);
    let ids: Vec<u64> = workspace.borrow().layout().floating.iter().map(|window| window.id).collect();
    assert_eq!(ids.len(), 1, "Float made a window again");
    assert_ne!(ids, undone, "the window after the undo does not take the undone window's id");
}

/// A dock with a column at each side of its canvas (panel 1): a group of panels 2 and 4 at the start and panel 3 at the
/// end.
fn plain(config: DockConfig) -> (Fixture, Rc<RefCell<Arc<Workspace<usize>>>>) {
    let side = |edge, panels| Node::dock(edge, vec![Column::new(vec![Group::new(panels, 0)]).with_width(240.0)]);
    let page = Node::split(Axis::X, SplitSize::FixedSecond(240.0), Node::tabs(vec![1], 0), side(DockEdge::End, vec![3]));
    let root = Node::split(Axis::X, SplitSize::FixedFirst(240.0), side(DockEdge::Start, vec![2, 4]), page);
    let workspace = Rc::new(RefCell::new(Arc::new(Workspace::new(Layout::new(Some(root), Vec::new())))));
    let (held, specs) = (Rc::clone(&workspace), Tracked::new(Specs));
    let mut fixture = Fixture::new(move |ui| {
        let mut shown = held.borrow().clone();
        DockArea::new("Dock", Bind::bound(&mut shown), &specs, &mut Panels, config.clone()).show(ui);
        *held.borrow_mut() = shown;
    });
    fixture.room(Vec2::new(1200.0, 600.0)).settle();
    (fixture, workspace)
}

/// The panel menu buttons, from the start of the area.
fn menus(fixture: &Fixture) -> Vec<Target> {
    let buttons = fixture.by_role(Role::BUTTON).into_iter();
    let mut buttons: Vec<_> = buttons.filter(|button| fixture.tree().name_of(button.node) == Some("Panel Menu")).collect();
    buttons.sort_by(|a, b| a.rect.left().total_cmp(&b.rect.left()));
    buttons
}

/// The panels of the docks at the start and the end edge.
fn sides(workspace: &Rc<RefCell<Arc<Workspace<usize>>>>) -> [Vec<usize>; 2] {
    let held = workspace.borrow();
    let layout = held.layout();
    [DockEdge::Start, DockEdge::End].map(|edge| {
        let node = layout.dock_path(edge).and_then(|path| craft_behavior::dock::node_at(layout.root.as_ref()?, &path));
        match node {
            Some(Node::Dock { columns, .. }) => columns.iter().flat_map(|column| column.panels().copied()).collect(),
            _ => Vec::new(),
        }
    })
}

/// Without column bars a column starts with its group's title row, at its top edge, and nothing of the bar shows; the
/// panel menu of the group has what the bar's menu had and moves the column to the other side, by keyboard too.
#[trial]
fn without_column_bars_the_panel_menu_takes_the_bars_work() {
    let config = || DockConfig::default().titled_headers(true).tab_close_buttons(true);
    let named = |fixture: &Fixture, name: &str| fixture.by_label(name).is_some();
    let (fixture, _) = plain(config());
    assert!(named(&fixture, "Collapse column to icons"), "a column's bar has its arrow");

    let (mut fixture, workspace) = plain(config().column_bars(false));
    assert!(!named(&fixture, "Collapse column to icons"), "no bar, no arrow");
    let first = menus(&fixture)[0].clone();
    assert!(first.rect.top() < 20.0, "the title row is at the column's top: {first:?}");
    fixture.click(&first).idle(2);
    for row in
        ["Move to Other Side", "Float", "Float Tab Group", "Collapse column to icons", "Auto-Collapse Iconic Panels", "Close", "Close Tab Group"]
    {
        assert!(named(&fixture, row), "{row} is in the panel menu");
    }
    fixture.key(Key::Escape, Modifiers::NONE).settle();
    assert_eq!(sides(&workspace), [vec![2, 4], vec![3]]);
    // Tab reaches the button, and Enter opens its menu.
    for _ in 0..12 {
        fixture.key(Key::Tab, Modifiers::NONE).idle(1);
        let at = fixture.focused_stop().and_then(|(owner, part)| fixture.part_rect(owner, part?));
        if at.is_some_and(|at| at.contains(first.rect.center()) && at.width() < 40.0) {
            break;
        }
    }
    fixture.key(Key::Enter, Modifiers::NONE).idle(2);
    let row = fixture.by_label("Move to Other Side").expect("the button opens the menu by keyboard");
    fixture.click(&row).settle();
    assert_eq!(sides(&workspace), [vec![], vec![3, 2, 4]], "the column is in the end dock now");
    // After the canvas's own button: the moved column stands inward of the one that was there.
    let back = menus(&fixture)[1].clone();
    fixture.click(&back).idle(2);
    let row = fixture.by_label("Move to Other Side").expect("the row shows again");
    fixture.click(&row).settle();
    assert_eq!(sides(&workspace), [vec![2, 4], vec![3]], "and back at the start");
}

/// A host that shows no collapsed columns turns the collapse rows off.
#[trial]
fn a_host_without_icons_offers_no_collapse() {
    let (mut fixture, _) = plain(DockConfig::default().titled_headers(true).column_bars(false).collapse_items(false));
    let button = menus(&fixture)[0].clone();
    fixture.click(&button).idle(2);
    assert!(fixture.by_label("Move to Other Side").is_some(), "the menu is open");
    for row in ["Collapse column to icons", "Auto-Collapse Iconic Panels"] {
        assert!(fixture.by_label(row).is_none(), "{row} would only hide the panel");
    }
}
