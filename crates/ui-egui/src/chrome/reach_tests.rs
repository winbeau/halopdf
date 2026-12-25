//! What can be reached from the window's chrome. `tests/data/reachable-commands.txt` lists every command and button the
//! title bar, the ribbon and the menus had before the Word-like title bar and ribbon; each must still be in one of them.

use std::collections::BTreeSet;
use std::sync::Arc;

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use halopdf_keymap::CommandRef;
use halopdf_menu::Target;
use halopdf_ui::contract::tooltip::with_chord;
use halopdf_ui::runtime::inspect::{self, Element, Recorded};

use super::RibbonTabId;
use crate::HaloPdfApp;

const BEFORE: &str = include_str!("../../tests/data/reachable-commands.txt");
/// Commands no longer there themselves, with the ones that do the same and must all be there instead.
const REPLACED: &[(&str, &[&str])] = &[
    // The theme button stepped through the three themes; View ▸ Display theme names each.
    ("app.theme {\"mode\":\"next\"}", &["view.theme.system", "view.theme.light", "view.theme.dark"]),
    // The buttons that ran something of the ribbon's own, which is a command as well: the Format button opened the Edit
    // pane with its formatting, as Edit text does.
    ("button Format", &["edit.edit_text"]),
    ("button Split", &["page.split"]),
    // The buttons that make a PDF of a file say so.
    ("button Word", &["button Word\nto PDF"]),
    ("button Excel", &["button Excel\nto PDF"]),
    ("button PPT", &["button PPT\nto PDF"]),
    ("button Stamp", &["comment.stamp"]),
    // The page on the web that it opened isn't there. The program has its guide in it.
    ("help.github", &["help.guide"]),
];
const PDF: &[u8] = include_bytes!("../../tests/data/form.pdf");

/// The app, its window recorded: what each component of it is, and which command it is bound to.
struct Watched(HaloPdfApp);

fn window() -> egui::Id {
    egui::Id::unique("test.window")
}

fn ribbon(tab: RibbonTabId) -> egui::Id {
    egui::Id::unique(("test.ribbon", tab))
}

/// Adds what the ribbon showed on `tab` in this pass to what it showed there before. It records itself, so the window's
/// record has none of it, and a pass in which nothing changed adds its row again without recording it.
pub(super) fn keep_ribbon(ctx: &egui::Context, tab: RibbonTabId, controls: Option<Arc<Recorded>>) {
    let targets: Vec<String> = controls.iter().flat_map(|controls| controls.elements.iter().filter_map(target)).collect();
    ctx.data_mut(|data| data.get_temp_mut_or_default::<BTreeSet<String>>(ribbon(tab)).extend(targets));
    let bound = |element: &Element| Some((element.command.clone()?, element.rect.center()));
    // A pass that shows the row again as it was records none of it.
    let places: Vec<(CommandRef, egui::Pos2)> = controls.iter().flat_map(|controls| controls.elements.iter().filter_map(bound)).collect();
    if !places.is_empty() {
        ctx.data_mut(|data| data.insert_temp(places_id(), places));
    }
}

/// Where the controls of the tab in front are that run a command.
fn places_id() -> egui::Id {
    egui::Id::unique("test.ribbon.places")
}

/// Adds the rows a button of the ribbon has in its menu, which are only shown, and recorded, while it is open.
pub(super) fn keep_menu(ctx: &egui::Context, commands: impl Iterator<Item = String>) {
    ctx.data_mut(|data| data.get_temp_mut_or_default::<BTreeSet<String>>(egui::Id::unique("test.ribbon.menus")).extend(commands));
}

impl eframe::App for Watched {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.0.raw_input_hook(ctx, raw);
    }

    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.0.logic(ctx, frame);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let _ = inspect::record(ui, window(), |ui| self.0.ui(ui, frame));
    }
}

/// A window wide enough for every control, with one document open.
fn harness() -> Harness<'static, Watched> {
    let mut h = Harness::builder().with_size(egui::vec2(2400.0, 1000.0)).build_eframe(|cc| {
        HaloPdfApp::install_runtime(&cc.egui_ctx);
        let mut app = HaloPdfApp::for_unit_tests();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "doc.pdf", None, PDF.to_vec()).unwrap();
        Watched(app)
    });
    h.run_steps(4);
    h
}

/// What a control stands for: its command, or the name of a button that runs something of its own.
fn target(element: &Element) -> Option<String> {
    if let Some(command) = &element.command {
        return Some(command.key());
    }
    let facts = element.facts.as_ref().filter(|facts| facts.interactive && element.part.is_none() && facts.role.contains("Button"))?;
    facts.name.clone().map(|name| format!("button {name}"))
}

/// The controls inside the first `component` of `recorded`.
fn inside(recorded: &Recorded, component: &str) -> Vec<String> {
    let Some(start) = recorded.elements.iter().position(|element| element.component == component) else { return Vec::new() };
    let depth = recorded.elements[start].depth;
    recorded.elements[start + 1..].iter().take_while(|element| element.depth > depth).filter_map(target).collect()
}

/// Every command and button of the chrome, with where it is.
fn reachable() -> BTreeSet<(String, String)> {
    let mut found = BTreeSet::new();
    let mut add = |place: &str, targets: Vec<String>| found.extend(targets.into_iter().map(|target| (target, place.to_owned())));
    let mut h = harness();
    let recorded = inspect::recorded(&h.ctx, window()).expect("the window is recorded");
    add("title bar", inside(&recorded, "TitleBar"));

    let app = &h.state().0;
    for (place, target) in [("menus", Target::Linux), ("macOS menus", Target::Mac)] {
        let bar = halopdf_menu::layout(&app.menu_bar(&h.ctx), target, &crate::menus::layout_options()).bar;
        add(place, bar.items().into_iter().map(|item| item.command.key()).collect());
    }

    for (tab, name) in RibbonTabId::ALWAYS {
        h.state_mut().0.ribbon_tab = tab;
        h.run_steps(4);
        assert_eq!(h.state().0.ribbon_tab, tab, "the {name} tab shows");
        let shown = h.ctx.data(|data| data.get_temp::<BTreeSet<String>>(ribbon(tab))).unwrap_or_default();
        assert!(shown.len() > 3, "the {name} tab is recorded: {shown:?}");
        add(&format!("ribbon {name}"), shown.into_iter().collect());
    }
    let menus = h.ctx.data(|data| data.get_temp::<BTreeSet<String>>(egui::Id::unique("test.ribbon.menus"))).unwrap_or_default();
    assert!(menus.len() > 10, "the menus of the ribbon's buttons: {menus:?}");
    found.extend(menus.into_iter().map(|target| (target, "ribbon menus".to_owned())));
    found
}

/// The tooltip of a button that runs a command says its key after the name, as the keymap has it now: "Find (⌘F)".
#[test]
fn every_button_of_the_ribbon_says_its_key() {
    let mut h = harness();
    let (mut checked, mut keyless) = (BTreeSet::new(), BTreeSet::new());
    for (tab, name) in RibbonTabId::ALWAYS {
        h.state_mut().0.ribbon_tab = tab;
        h.run_steps(4);
        let places = h.ctx.data(|data| data.get_temp::<Vec<(CommandRef, egui::Pos2)>>(places_id())).unwrap_or_default();
        for (command, at) in places {
            let Some(chord) = halopdf_ui::runtime::commands::chord(&h.ctx, &command) else {
                keyless.insert(command.key());
                continue;
            };
            let keys = with_chord("", &chord, halopdf_ui::runtime::windows::os_of(&h.ctx)).trim().to_owned();
            h.hover_at(at);
            h.run_steps(40);
            let texts = h.query_all_by(|n| matches!(n.role(), Role::Tooltip | Role::Label)).filter_map(|n| n.accesskit_node().label());
            let said = texts.collect::<Vec<_>>().join("|");
            assert!(keys.len() > 2 && said.contains(&keys), "{name}, {}: {keys} isn't in {said:?}", command.key());
            checked.insert(command.key());
            h.hover_at(egui::pos2(1200.0, 900.0));
            h.run_steps(20);
        }
    }
    assert!(checked.len() >= 8, "buttons with a key: {checked:?}, without: {keyless:?}");
}

#[test]
fn everything_the_chrome_reached_before_is_still_reached() {
    let now = reachable();
    if std::env::var_os("HALOPDF_PRINT_COMMANDS").is_some() {
        now.iter().for_each(|(target, place)| println!("LIST {target}\t{place}"));
    }
    let targets: BTreeSet<&str> = now.iter().map(|(target, _)| target.as_str()).collect();
    let still = |target: &str| match REPLACED.iter().find(|(gone, _)| *gone == target) {
        Some((_, instead)) => instead.iter().all(|target| targets.contains(target)),
        None => targets.contains(target),
    };
    let before = BEFORE.lines().filter(|line| !line.is_empty() && !line.starts_with('#'));
    let lost: Vec<&str> = before.filter(|line| !still(line.split('\t').next().unwrap_or(line))).collect();
    assert!(lost.is_empty(), "no longer in the title bar, the ribbon or a menu: {lost:#?}");
}
