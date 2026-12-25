//! `PreferencesPage` over a model with no draft: each edit reaches the model in the pass it lands in. With
//! [`PreferencesLayout::Categories`] the pages are categories, one shows at a time, short choices are radio buttons and
//! the search leads to the setting it found.

use egui::Ui;
use halopdf_ui::buttons::Button;
use halopdf_ui::contract::{Bind, Entry, Role, Show as _, ShowContainer as _};
use halopdf_ui::display::Text;
use halopdf_ui::form::Field;
use halopdf_ui::patterns::preferences::{
    GroupSpec, PageSpec, PrefValue, PreferencesDraft, PreferencesLayout, PreferencesMode, PreferencesModel, PreferencesPage, PreferencesState,
    PreferencesWindow, PreferencesWords, RowKind, RowSpec,
};
use halopdf_ui::runtime::env::Env;
use halopdf_ui::runtime::words::CommonWords;
use halopdf_ui::testing::pointer::{moved, press, release};
use halopdf_ui::testing::{Fixture, trial};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// One page with one check box row. Every `set` is recorded with the index of the pass it ran in. The model implements
/// no `PreferencesDraft`, so nothing can apply or cancel a draft.
#[derive(Default)]
struct Live {
    snap: bool,
    pass: usize,
    sets: Vec<(String, PrefValue, usize)>,
}

impl PreferencesModel for Live {
    fn pages(&self) -> Vec<PageSpec<'_>> {
        vec![PageSpec::new("general", "General", vec![RowSpec::new("general.snap", "Snap to grid", RowKind::Bool(self.snap))])]
    }

    fn set(&mut self, key: &str, value: PrefValue) {
        if let ("general.snap", PrefValue::Bool(on)) = (key, &value) {
            self.snap = *on;
        }
        self.sets.push((key.to_owned(), value, self.pass));
    }

    fn custom_row(&mut self, _: &mut Ui, _: &str) -> bool {
        false
    }

    fn custom_page(&mut self, _: &mut Ui, _: &str) -> bool {
        false
    }

    fn reset_page(&mut self, _: &str) {}
}

/// Guards the apply-at-once path of an options page: a click on a check box calls `set` once, with the new value, in
/// the pass that received the click, and a second pass of the same frame does not call it again. The page shows none
/// of a window's OK, Cancel or Apply.
#[trial]
fn a_page_edit_reaches_the_model_in_the_same_pass_and_no_draft_method_runs() {
    let live = Rc::new(RefCell::new(Live::default()));
    let footer = Rc::new(RefCell::new(Vec::<String>::new()));
    let rerun = Rc::new(Cell::new(false));
    let (shown, words, twice) = (Rc::clone(&live), Rc::clone(&footer), Rc::clone(&rerun));
    let mut state = PreferencesState::default();
    let mut fixture = Fixture::new(move |ui| {
        if twice.get() && ui.ctx().current_pass_index() == 0 {
            ui.ctx().request_discard("the trial runs a second pass");
        }
        let env = Env::of(ui);
        let (common, own) = (env.words::<CommonWords>(), env.words::<PreferencesWords>());
        *words.borrow_mut() = vec![common.ok.as_str().to_owned(), common.cancel.as_str().to_owned(), own.apply.as_str().to_owned()];
        let mut live = shown.borrow_mut();
        live.pass = ui.ctx().current_pass_index();
        PreferencesPage::new(Bind::bound(&mut state)).show(ui, &mut *live);
    });
    fixture.settle();

    let buttons: Vec<String> =
        fixture.by_role(Role::BUTTON).iter().filter_map(|button| fixture.tree().name_of(button.node).map(str::to_owned)).collect();
    assert!(!buttons.is_empty(), "the page shows Reset Section");
    assert!(buttons.iter().all(|name| !footer.borrow().contains(name)), "the page has no OK, Cancel or Apply: {buttons:?}");

    let check = fixture.by_role(Role::CHECK_BOX).into_iter().next().expect("the row shows a check box");
    fixture.frame(vec![moved(check.center())]);
    assert!(live.borrow().sets.is_empty(), "a hover edits nothing");
    rerun.set(true);
    fixture.frame(vec![press(check.center())]);
    fixture.frame(vec![release(check.center())]);
    assert!(fixture.passes() >= 2, "the click's frame ran a second pass");
    rerun.set(false);
    assert_eq!(
        live.borrow().sets,
        vec![("general.snap".to_owned(), PrefValue::Bool(true), 0)],
        "one set, with the new value, in the first pass of the click's frame"
    );
    fixture.settle();
    assert_eq!(live.borrow().sets.len(), 1, "later passes apply nothing again");
    assert!(live.borrow().snap, "the model holds the value");
}

/// A page of two titled groups with labels of different lengths, and a host-labelled row that draws its own field.
struct Grouped;

impl PreferencesModel for Grouped {
    fn pages(&self) -> Vec<PageSpec<'_>> {
        let text = |key, label| RowSpec::new(key, label, RowKind::Text("v"));
        let mut page = PageSpec::new("general", "General", Vec::new());
        page.groups = vec![
            GroupSpec::new(Some("First"), vec![text("general.a", "Aa"), RowSpec::new("general.host", "Hosted", RowKind::CustomRows)]),
            GroupSpec::new(Some("Second"), vec![text("general.b", "A much longer label")]),
        ];
        vec![page]
    }

    fn set(&mut self, _: &str, _: PrefValue) {}

    fn custom_row(&mut self, ui: &mut Ui, _: &str) -> bool {
        let _ = Field::new("Hosted").show(ui, |ui, _| {
            Text::new("hosted value").show(ui);
        });
        false
    }

    fn custom_page(&mut self, _: &mut Ui, _: &str) -> bool {
        false
    }

    fn reset_page(&mut self, _: &str) {}
}

fn grouped_page() -> Fixture {
    let mut state = PreferencesState::default();
    let mut fixture = Fixture::new(move |ui| {
        PreferencesPage::new(Bind::bound(&mut state)).show(ui, &mut Grouped);
    });
    fixture.settle();
    fixture
}

#[trial]
fn the_rows_of_every_group_of_a_page_share_one_label_column() {
    let fixture = grouped_page();
    let end = |label: &str| {
        let run = fixture.texts().iter().find(|run| run.text.trim_end_matches(':') == label).unwrap_or_else(|| panic!("no label {label}"));
        run.rect.right()
    };
    assert_eq!(end("Aa"), end("A much longer label"), "the labels of both groups end at one x");
}

#[trial]
fn a_host_labelled_custom_row_shows_its_label_once() {
    let fixture = grouped_page();
    let tree = fixture.tree();
    let fields = tree.keys().into_iter().filter(|key| tree.name_of(*key) == Some("Hosted") && tree.role_of(*key) == Some(Role::GROUP)).count();
    assert_eq!(fields, 1, "the host's field is the row's only labelled group");
}

/// A disabled host-labelled row with help: the host draws a button.
struct HelpedRows;

impl PreferencesModel for HelpedRows {
    fn pages(&self) -> Vec<PageSpec<'_>> {
        let row = RowSpec::new("general.host", "Hosted", RowKind::CustomRows).help("Drawn with its note").enabled(false);
        vec![PageSpec::new("general", "General", vec![row])]
    }

    fn set(&mut self, _: &str, _: PrefValue) {}

    fn custom_row(&mut self, ui: &mut Ui, _: &str) -> bool {
        Button::new("Hosted button").show(ui);
        false
    }

    fn custom_page(&mut self, _: &mut Ui, _: &str) -> bool {
        false
    }

    fn reset_page(&mut self, _: &str) {}
}

/// The rule's help shows under the rows the host draws, and a disabled rule disables them.
#[trial]
fn a_host_labelled_row_shows_its_rules_help_and_follows_its_enabled_state() {
    let mut state = PreferencesState::default();
    let mut fixture = Fixture::new(move |ui| {
        PreferencesPage::new(Bind::bound(&mut state)).show(ui, &mut HelpedRows);
    });
    fixture.settle();
    let button = fixture.by_label("Hosted button").expect("the host's button");
    let help = fixture.texts().iter().find(|run| run.text == "Drawn with its note").map(|run| run.rect).expect("the help shows");
    assert!(help.top() >= button.rect.bottom(), "the help {help:?} sits under the host's rows {:?}", button.rect);
    assert!(fixture.tree().is_disabled_key(button.node), "the disabled rule disables the host's button");
}

#[derive(Default)]
struct Model {
    side: String,
    snap: bool,
    /// What Canvas had before its last reset.
    before_reset: Option<bool>,
    opened: Vec<String>,
}

impl PreferencesModel for Model {
    fn pages(&self) -> Vec<PageSpec<'_>> {
        let sides = vec![Entry::new("left", "Left"), Entry::new("right", "Right")];
        let icon = || halopdf_behavior::IconId::new("settings");
        vec![
            PageSpec::new("general", "General", vec![RowSpec::new("side", "Tools side", RowKind::choice(&self.side, sides))])
                .category("Personal", icon()),
            PageSpec::new("canvas", "Canvas", vec![RowSpec::new("snap", "Snap", RowKind::Bool(self.snap))]).category("Documents", icon()),
            PageSpec::elsewhere("keys", "Keys").category("Documents", icon()),
        ]
    }
    fn set(&mut self, _: &str, value: PrefValue) {
        match value {
            PrefValue::Choice(side) => self.side = side,
            PrefValue::Bool(on) => self.snap = on,
            _ => {}
        }
    }
    fn custom_row(&mut self, _: &mut Ui, _: &str) -> bool {
        false
    }
    fn custom_page(&mut self, _: &mut Ui, _: &str) -> bool {
        false
    }
    fn reset_page(&mut self, _: &str) {
        self.before_reset = Some(self.snap);
        self.snap = false;
    }
    fn page_at_defaults(&self, page: &str) -> bool {
        page == "canvas" && !self.snap
    }
    fn can_undo_reset(&self, page: &str) -> bool {
        page == "canvas" && self.before_reset.is_some()
    }
    fn undo_reset(&mut self, _: &str) {
        self.snap = self.before_reset.take().unwrap_or(self.snap);
    }
    fn open_page(&mut self, page: &str) {
        self.opened.push(page.to_owned());
    }
}

impl PreferencesDraft for Model {
    fn differs(&self) -> bool {
        false
    }
    fn apply(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn cancel(&mut self) {}
}

/// A live window of categories over two pages and a dialog elsewhere; whether it closed.
fn categories() -> (Fixture, Rc<RefCell<Model>>, Rc<Cell<bool>>) {
    let model = Rc::new(RefCell::new(Model { side: "left".into(), snap: true, ..Model::default() }));
    let closed = Rc::new(Cell::new(false));
    let (shown, seen) = (Rc::clone(&model), Rc::clone(&closed));
    let mut state = PreferencesState::default();
    let mut fixture = Fixture::new(move |ui| {
        if seen.get() {
            return;
        }
        let window = PreferencesWindow::new(Bind::bound(&mut state)).layout(PreferencesLayout::Categories).mode(PreferencesMode::Live).embedded();
        seen.set(window.show(ui, &mut *shown.borrow_mut()).closed.is_some());
    });
    fixture.room(egui::vec2(900.0, 900.0)).settle();
    (fixture, model, closed)
}

fn press_label(fixture: &mut Fixture, label: &str) {
    let hit = fixture.by_label(label).unwrap_or_else(|| panic!("{label} shows"));
    fixture.click(&hit).settle();
}

fn shows(fixture: &Fixture, text: &str) -> bool {
    fixture.texts().iter().any(|run| run.text.trim_end_matches(':') == text)
}

#[trial]
fn a_category_shows_its_page_alone_and_the_way_back() {
    let (mut fixture, model, _) = categories();
    assert!(["Personal", "Documents", "General", "Canvas", "Keys"].iter().all(|text| shows(&fixture, text)));
    assert!(!shows(&fixture, "Tools side") && fixture.by_label("Show All").is_none(), "no page is open");
    press_label(&mut fixture, "General");
    assert!(shows(&fixture, "Tools side") && !shows(&fixture, "Canvas"), "one page at a time");
    press_label(&mut fixture, "Right");
    assert_eq!(model.borrow().side, "right", "a short choice is radio buttons, all of them in sight");
    assert!(shows(&fixture, "Left"));
    press_label(&mut fixture, "Show All");
    assert!(shows(&fixture, "Canvas") && !shows(&fixture, "Tools side"));
    press_label(&mut fixture, "Keys");
    assert_eq!(model.borrow().opened, ["keys"], "a page kept elsewhere is the host's to open, once");
    assert!(shows(&fixture, "Canvas"), "the categories stay");
}

/// Escape goes from a page to the categories, from a search to what it hid, and only then closes the window.
#[trial]
fn escape_goes_back_a_step_before_it_closes_the_window() {
    let (mut fixture, _, closed) = categories();
    press_label(&mut fixture, "Canvas");
    let escape = |fixture: &mut Fixture| {
        fixture.key(egui::Key::Escape, egui::Modifiers::NONE).settle();
    };
    escape(&mut fixture);
    assert!(!closed.get() && shows(&fixture, "General"), "back at the categories");
    let search = fixture.by_label("Search settings").expect("the search field");
    fixture.click(&search).type_text("snap").settle();
    assert!(!shows(&fixture, "General"));
    escape(&mut fixture);
    assert!(!closed.get() && shows(&fixture, "General"), "the search is gone, the window is not");
    escape(&mut fixture);
    assert!(closed.get());
}

#[trial]
fn a_search_lists_the_settings_and_leads_to_the_one_picked() {
    let (mut fixture, _, _) = categories();
    let search = fixture.by_label("Search settings").expect("the search field");
    fixture.click(&search).type_text("snap").settle();
    assert!(shows(&fixture, "1 match") && shows(&fixture, "Snap") && shows(&fixture, "Canvas"), "the setting with its page");
    // The mark is a layer of its own over the window.
    let layers = |fixture: &Fixture| halopdf_ui::testing::snapshot::layer_rects(fixture.ctx()).len();
    let unmarked = layers(&fixture);
    press_label(&mut fixture, "Snap");
    assert!(fixture.by_role(Role::CHECK_BOX).len() == 1 && !shows(&fixture, "1 match"), "its page shows");
    assert_eq!(layers(&fixture), unmarked + 1, "the setting is marked");
    fixture.click_at(egui::pos2(4.0, 4.0));
    fixture.settle();
    assert_eq!(layers(&fixture), unmarked, "until the next press");
}

/// Restore Defaults is off on a page that has them, resets that page alone and can be taken back.
#[trial]
fn restored_defaults_can_be_taken_back() {
    let (mut fixture, model, _) = categories();
    press_label(&mut fixture, "Canvas");
    assert!(fixture.by_label("Undo Restore").is_none());
    press_label(&mut fixture, "Restore Defaults");
    assert!(!model.borrow().snap);
    let button = fixture.by_label("Restore Defaults").expect("the button stays");
    assert!(fixture.tree().is_disabled_key(button.node), "nothing is left to restore");
    press_label(&mut fixture, "Undo Restore");
    assert!(model.borrow().snap && fixture.by_label("Undo Restore").is_none());
}
