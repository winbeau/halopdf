//! What a test does to the running app with the harness alone, the way a user's input and a screen
//! reader's reach it: the accessibility tree, the pointer and the keyboard.

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable};
use halopdf_host::ManualJobs;
use halopdf_render::{PageRenderer, RenderRequest, RequestKind};
use halopdf_ui_egui::HaloPdfApp;

use super::AppHarness as _;

pub type App = Harness<'static, HaloPdfApp>;

/// The number of pages the first tab's document has.
pub fn pages(h: &App) -> usize {
    h.state().session.get(h.state().views[0].id).expect("the first tab's document is open").info.pages.len()
}

/// Whether the first tab's document has unsaved changes.
pub fn dirty(h: &App) -> bool {
    h.state().session.get(h.state().views[0].id).expect("the first tab's document is open").dirty
}

/// The first tab's document name.
pub fn doc_name(h: &App) -> String {
    h.state().session.get(h.state().views[0].id).expect("the first tab's document is open").name.clone()
}

/// The first tab's document as the shell shows it: its name, page count and whether it has unsaved changes.
pub fn doc_facts(h: &App) -> (String, usize, bool) {
    (doc_name(h), pages(h), dirty(h))
}

/// Every registered command with whether it can run now.
pub fn command_table(h: &App) -> Vec<(&'static str, bool)> {
    halopdf_engine::commands::COMMANDS.iter().map(|spec| (spec.id, h.state().command_enabled(spec))).collect()
}

/// Runs the registered command `id` and the frames that show its result; it must be enabled.
pub fn run_command(h: &mut App, id: &str) {
    assert!(h.execute(id), "{id} is registered and enabled");
    h.run_steps(2);
}

/// Whether the registered command `id` can run now, as the menus and the palette judge it.
pub fn command_enabled(h: &App, id: &str) -> bool {
    let spec = halopdf_engine::commands::command(id).unwrap_or_else(|| panic!("{id} is not a registered command"));
    h.state().command_enabled(spec)
}

/// Clicks the widget named exactly `label` through the accessibility tree, as a screen reader's
/// "press" does, and runs the frames that follow.
pub fn click_label(h: &mut App, label: &str) {
    // A dialog's widgets come after the shell's in the tree, so the last of the name is the one in front.
    h.query_all_by_label(label).last().unwrap_or_else(|| panic!("nothing is labelled {label:?}")).click_accesskit();
    h.run_steps(3);
}

/// Clicks the option `label` of the open drop-down list through the accessibility tree.
pub fn click_option(h: &mut App, label: &str) {
    h.get_by_role_and_label(egui::accesskit::Role::ListBoxOption, label).click_accesskit();
    h.run_steps(3);
}

/// Clicks the centre of `rect` with the pointer, as a user does: the mode tabs and combo boxes react
/// to a pointer press, not to the accessibility click.
pub fn click_rect(h: &mut App, rect: egui::Rect) {
    super::input::click_at(h, rect.center(), super::input::Button::Primary);
}

/// Clicks the ribbon tab `label` with the pointer.
pub fn click_tab(h: &mut App, label: &str) {
    let tab = h
        .query_all_by(|n| n.role() == egui::accesskit::Role::Tab && n.label().as_deref() == Some(label))
        .find(|n| n.rect().top() > 60.0)
        .unwrap_or_else(|| panic!("the ribbon has no tab {label:?}"))
        .rect();
    click_rect(h, tab);
}

/// Whether the ribbon's tab `label` is the one in front. The strip's own name is translated too, so
/// the tab is the one of that name below the title bar's document tabs.
pub fn tab_selected(h: &App, label: &str) -> bool {
    let tab = h
        .query_all_by(|n| n.role() == egui::accesskit::Role::Tab && n.label().as_deref() == Some(label))
        .find(|n| n.rect().top() > 60.0)
        .unwrap_or_else(|| panic!("the ribbon has no tab {label:?}"));
    tab.accesskit_node().is_selected() == Some(true)
}

/// How many widgets in the accessibility tree carry `text` in their label or value, whatever the case.
pub fn count_labelled(h: &App, text: &str) -> usize {
    let want = text.to_lowercase();
    h.query_all_by(move |n| {
        n.label().is_some_and(|label| label.to_lowercase().contains(&want)) || n.value().is_some_and(|value| value.to_lowercase().contains(&want))
    })
    .count()
}

/// How many widgets of `role` carry `text` in their label, whatever the case.
pub fn count_with_role(h: &App, role: egui::accesskit::Role, text: &str) -> usize {
    let want = text.to_lowercase();
    h.query_all_by(move |n| n.role() == role && n.label().is_some_and(|label| label.to_lowercase().contains(&want))).count()
}

/// The combo box labelled or valued `current` (the selector that shows it), by the widget rectangle.
pub fn combo_showing(h: &App, current: &str) -> egui::Rect {
    h.query_all_by(|n| {
        n.role() == egui::accesskit::Role::ComboBox
            && (n.label().is_some_and(|l| l.contains(current)) || n.value().is_some_and(|v| v.contains(current)))
    })
    .next()
    .unwrap_or_else(|| panic!("no selector shows {current:?}"))
    .rect()
}

/// Runs the jobs the host holds back (`ManualJobs`) and the frames that apply their results; a job
/// that starts another is run by the next round.
pub fn run_jobs(h: &mut App, jobs: &ManualJobs) {
    for _ in 0..4 {
        jobs.run_all();
        h.step();
    }
}

/// Scrolls the open drop-down list with the mouse wheel until the option `label` is shown, as a
/// user does: the list lays out only the rows in view, so an option further down has no widget yet.
pub fn scroll_list_to(h: &mut App, label: &str) {
    use egui::accesskit::Role;
    for _ in 0..40 {
        let shown = h.query_all_by_role_and_label(Role::ListBoxOption, label).next().map(|option| option.scroll_to_me()).is_some();
        if shown {
            h.run_steps(3);
            return;
        }
        let list = h.query_all_by_role(Role::ListBox).next().expect("an open drop-down list").rect();
        wheel_over(h, list, -60.0);
    }
    panic!("{label} is not offered in the open drop-down list");
}

/// One wheel step of `dy` points over the middle of `area`.
pub fn wheel_over(h: &mut App, area: egui::Rect, dy: f32) {
    h.event(egui::Event::PointerMoved(area.center()));
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, dy),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
        source: egui::MouseWheelSource::Unknown,
    });
    h.run_steps(3);
}

/// Scrolls the open window's table from its top with the mouse wheel until a widget reads `label`,
/// as a user does: the table lays out only the rows in view, so a row further down has no widget yet.
/// Text outside the table (the title, the buttons) is found without scrolling.
pub fn scroll_table_to(h: &mut App, label: &str) {
    use egui::accesskit::Role;
    if count_labelled(h, label) > 0 {
        return;
    }
    let Some(table) = h.query_all_by_role(Role::Table).next().map(|t| t.rect()) else { return };
    for _ in 0..20 {
        wheel_over(h, table, 400.0);
    }
    for _ in 0..200 {
        if count_labelled(h, label) > 0 {
            return;
        }
        wheel_over(h, table, -60.0);
    }
}

/// The text each page of the first tab shows, in order, as the app's session holds it.
pub fn page_texts(app: &HaloPdfApp) -> Vec<String> {
    let doc = app.session.get(app.views[0].id).unwrap();
    let mut r = PageRenderer::new(doc.bytes.clone(), Default::default());
    (0..r.page_count())
        .map(|p| {
            let out = r.render(RenderRequest { page: p, kind: RequestKind::Text, scale: 1.0, ..Default::default() });
            out.text.map(|t| t.plain_text().trim().to_string()).unwrap_or_default()
        })
        .collect()
}

/// What the Bookmarks panel's Search field holds, as the access tree reports it.
pub fn search_text(h: &App) -> String {
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Search").value().unwrap_or_default()
}

/// Whether the command palette is on screen: its command rows are list-box options in the access tree.
pub fn palette_on_screen(h: &App) -> bool {
    h.query_all_by_role(egui::accesskit::Role::ListBoxOption).next().is_some()
}

/// Whether the app asked its window to close.
pub fn close_requested(h: &App) -> bool {
    h.output().viewport_output.values().any(|v| v.commands.iter().any(|c| matches!(c, egui::ViewportCommand::Close)))
}

/// The light or dark mode the app resolves its preference to on this desktop, as its frames draw with it.
pub fn resolved_theme(h: &App) -> &'static str {
    let root = halopdf_ui::runtime::env::RootEnv::new().mode(h.state().theme_preference);
    match root.resolved(&h.ctx).mode {
        halopdf_theme::Mode::Light => "Light",
        halopdf_theme::Mode::Dark => "Dark",
    }
}
