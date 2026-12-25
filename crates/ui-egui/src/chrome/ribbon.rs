//! The ribbon: Word for Mac's tabs over `halopdf_menu::Ribbon`, each in a module of its own, and one more while an object of
//! the page is selected.

use egui::Ui;
use halopdf_behavior::IconId;
use halopdf_host::target::MenuPlacement;
use halopdf_host::{PickRequest, Picked};
use halopdf_keymap::CommandRef;
use halopdf_menu::{Ribbon, RibbonGroup, RibbonMenuRequest, RibbonRow, RibbonTab};
use halopdf_ui::contract::{Bind, BodyCx, Gap, MemoProps, Outbox, Pad, PadEdges, Props as _, Show as _, ShowContainer as _, Sizing};
use halopdf_ui::layout_components::Row;
use halopdf_ui::menu::MenuItem;
use halopdf_ui::patterns::panels::CommandPalette;
use halopdf_ui::runtime::windows::WindowHost;
use halopdf_ui::tabs::StripEnd;

pub(crate) use about::about as sentence;

use crate::menus::PANEL;
use crate::{HaloPdfApp, QuickTool};

mod about;
mod convert;
mod draw;
mod forms;
mod frame;
mod home;
mod insert;
mod items;
mod layout;
mod object;
mod review;
mod samples;
mod view;

/// The tabs of the ribbon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, MemoProps)]
pub enum RibbonTabId {
    #[default]
    Home,
    Insert,
    Draw,
    Layout,
    Forms,
    Review,
    Convert,
    View,
    /// What can be done to the selected picture, comment or form field; only while one is.
    Object,
}

impl RibbonTabId {
    /// The tabs that are always there, from the start, with their names in the options (`--ribbon-tab insert`).
    pub(super) const ALWAYS: [(RibbonTabId, &str); 8] = [
        (Self::Home, "home"),
        (Self::Insert, "insert"),
        (Self::Draw, "draw"),
        (Self::Layout, "layout"),
        (Self::Forms, "forms"),
        (Self::Review, "review"),
        (Self::Convert, "convert"),
        (Self::View, "view"),
    ];

    /// The tab `name` names.
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALWAYS.iter().find(|(_, known)| *known == name).map(|(tab, _)| *tab)
    }

    fn title(self) -> &'static str {
        match self {
            Self::Home => tl_ctx!("ribbon tab", "Home"),
            Self::Insert => tl!("Insert"),
            Self::Draw => tl_ctx!("ribbon tab", "Draw"),
            Self::Layout => tl_ctx!("ribbon tab", "Layout"),
            Self::Forms => tl_ctx!("ribbon tab", "Forms & Sign"),
            Self::Review => tl_ctx!("ribbon tab", "Review"),
            Self::Convert => tl!("Convert"),
            Self::View => tl!("View"),
            Self::Object => tl!("Format"),
        }
    }
}

/// Show the Office Fluent Ribbon (plus in-window menu bar on platforms without a native menu bar)
/// and the Command Palette overlay when open.
pub(super) fn show(app: &mut HaloPdfApp, ui: &mut Ui) {
    let hidden = app.hidden_interface();
    if menus_in_window(app, ui.ctx()) {
        Row::new().pad(Pad::Control).show(ui, |ui, _| app.menu_bar_ui(ui));
    }
    if !hidden.toolbar && (app.active.is_some() || app.combine_showing()) {
        show_ribbon(app, ui);
    }
    if app.palette_open {
        let ctx = ui.ctx().clone();
        let entries = palette_entries(app, &ctx);
        CommandPalette::new(tl!("Search"), &entries, Bind::bound(&mut app.palette_open)).show(ui);
    }
}

/// Whether the window shows the menus itself. Where they belong at the top of the screen the bar in the window is empty,
/// and its row would only be a gap.
pub(super) fn menus_in_window(app: &HaloPdfApp, ctx: &egui::Context) -> bool {
    let in_window = WindowHost::of(ctx).shell().menu() == MenuPlacement::InWindow;
    in_window && app.native_menu.is_none() && !app.hidden_interface().menubar
}

/// What the command palette searches: every menu command, ready tool group, and catalog item.
fn palette_entries(app: &HaloPdfApp, ctx: &egui::Context) -> Vec<halopdf_ui::menu::HelpEntry> {
    use halopdf_engine::catalog::{Availability, TOOL_GROUPS};
    use halopdf_ui::menu::HelpEntry;
    let mut entries = app.menu_bar(ctx).help_entries(crate::menus::shell_target(ctx), &crate::menus::layout_options());
    for group in TOOL_GROUPS {
        if group.availability == Availability::Ready {
            let select = CommandRef::with_params("tool.group", serde_json::json!({ "group": group.id }));
            entries.push(HelpEntry::new(select, tl!(group.label)).with_path([tl!("Tools")]));
        }
        for section in group.sections {
            for item in section.items {
                if item.availability == Availability::Ready && halopdf_engine::commands::command(item.command).is_none() {
                    entries.push(HelpEntry::new(item.command, tl!(item.label)).with_path([tl!(group.label)]));
                }
            }
        }
    }
    entries
}

fn show_ribbon(app: &mut HaloPdfApp, ui: &mut Ui) {
    let object = object::Object::of(app);
    follow_object(app, ui, object.is_some());
    let mut tabs: Vec<RibbonTab<RibbonTabId>> = RibbonTabId::ALWAYS.iter().map(|(tab, _)| RibbonTab::new(*tab, tab.title())).collect();
    if let Some(object) = &object {
        tabs.push(RibbonTab::new(RibbonTabId::Object, object.title()).contextual());
    }

    let trailing = [
        StripEnd::command(tl!("All tools"), IconId::new("fluent-grid").into(), CommandRef::new("view.tools_pane")),
        StripEnd::command(tl!("Properties"), IconId::new("fluent-info").into(), CommandRef::new("file.properties")),
    ];

    let mut ctx_menu = |ui: &mut Ui, _req: &RibbonMenuRequest, _: &mut BodyCx<'_>| {
        MenuItem::command("view.collapse_ribbon").show(ui);
        MenuItem::command("view.tools_pane").show(ui);
        MenuItem::command("view.side_panel").show(ui);
        MenuItem::command("app.preferences").show(ui);
    };

    // Word for Mac's ribbon (`theme::RIBBON_LOOK`): a white card of untitled groups on the grey chrome.
    let look = crate::theme::RIBBON_LOOK;
    // Collapsed, the ribbon is its tabs; a click on one opens it for one command.
    let hidden = app.ribbon_minimised && app.ribbon_open.is_none();
    let home = app.ribbon_tab == RibbonTabId::Home && !hidden;
    // Everything the tabs read of the app: a tab runs again only when this, or the state of a command on it, changed.
    let state = RibbonState {
        covered: app.modal_open(),
        language: crate::i18n::current().code(),
        touch: ui.input(|i| i.has_touch_screen()),
        select: matches!(app.quick_tool, QuickTool::Select),
        hand: matches!(app.quick_tool, QuickTool::Hand),
        edit_text: matches!(app.quick_tool, QuickTool::EditText),
        redact: matches!(app.quick_tool, QuickTool::Redact),
        comment_tool: if let QuickTool::Comment(tool) = app.quick_tool { Some(tool.command()) } else { None },
        comment_pinned: app.comment_prefs.pinned,
        markup: home::Markup::in_hand(app),
        chinese_stamps: app.stamp_words() == halopdf_engine::StampWords::Chinese,
        pen: draw::Pen::in_hand(app),
        seals: app.seals().into_iter().filter_map(|i| Some((i, app.custom_stamps.get(i)?.name.clone()))).collect(),
        object,
        format: home.then(|| crate::format_text_ui::ribbon::Shown::of(app, ui.ctx())),
    };
    let mut actions = Vec::new();
    let mut now_hidden = hidden;
    let ribbon_out = Ribbon::new(tl!("Tools"), &tabs, Bind::given(app.ribbon_tab))
        .trailing(&trailing)
        .minimised(Bind::bound(&mut now_hidden))
        .context_menu(&mut ctx_menu)
        .look(look)
        .launcher_icon(IconId::new("chevron_down"))
        .show_kept(ui, &state, &mut actions, show_tab);
    if hidden {
        // The card's margin, which keeps the line under the tab in front clear of the edge.
        ui.add_space(6.0);
    }

    #[cfg(test)]
    super::reach_tests::keep_ribbon(ui.ctx(), app.ribbon_tab, ribbon_out.controls.clone());
    if let Some(next) = ribbon_out.shown {
        app.ribbon_tab = next;
    }
    if now_hidden != hidden {
        // A double click on a tab.
        app.collapse_ribbon(!app.ribbon_minimised);
    } else if let Some(pressed) = ribbon_out.pressed.filter(|_| app.ribbon_minimised) {
        // The open tab closes the ribbon again; another one stays open.
        app.ribbon_open = (app.ribbon_open != Some(pressed)).then_some(pressed);
    } else if app.ribbon_open.is_some() && (!actions.is_empty() || pressed_elsewhere(ui)) {
        app.ribbon_open = None;
    }
    for action in actions {
        action.apply(app, ui.ctx());
    }
}

/// Whether the pointer was pressed beside what `ui` shows and beside any menu, or Escape was.
fn pressed_elsewhere(ui: &Ui) -> bool {
    let (press, escape) =
        ui.input(|input| (input.pointer.any_pressed().then(|| input.pointer.interact_pos()).flatten(), input.key_pressed(egui::Key::Escape)));
    let on_menu = |at| ui.ctx().layer_id_at(at).is_some_and(|layer| layer != ui.layer_id());
    escape || press.is_some_and(|at| !ui.min_rect().contains(at) && !on_menu(at))
}

/// Brings the tab of the selected object: it comes to the front by itself only when the object was just inserted, and
/// goes with the selection, back to the tab that was in front.
fn follow_object(app: &mut HaloPdfApp, ui: &Ui, selected: bool) {
    if app.ribbon_tab == RibbonTabId::Object {
        if !selected {
            app.ribbon_tab = app.ribbon_tab_before;
        }
    } else {
        app.ribbon_tab_before = app.ribbon_tab;
    }
    if !app.object_inserted {
        return;
    }
    if selected {
        app.ribbon_tab = RibbonTabId::Object;
    }
    // What is selected after the next press was not just inserted.
    let pressed =
        ui.input(|input| input.pointer.any_pressed() || input.events.iter().any(|event| matches!(event, egui::Event::Key { pressed: true, .. })));
    app.object_inserted = !selected && !pressed;
}

/// What the tabs read of the app besides the commands' states, which the framework follows.
#[derive(MemoProps)]
struct RibbonState {
    /// Whether a dialog is open over the window.
    covered: bool,
    /// The interface language: the tabs translate their labels.
    language: &'static str,
    /// Whether a finger has touched the screen: egui's text fields, such as the font box's, then leave drags to scrolling.
    touch: bool,
    select: bool,
    hand: bool,
    edit_text: bool,
    redact: bool,
    /// The command of the comment or drawing tool in hand.
    comment_tool: Option<&'static str>,
    comment_pinned: bool,
    /// The ready-made markup in hand.
    markup: Option<home::Markup>,
    /// Whether the stamps among it are in Chinese.
    chinese_stamps: bool,
    /// The pen in hand.
    pen: Option<draw::Pen>,
    /// The seals to choose from: their places among the custom stamps, and their names.
    seals: Vec<(usize, String)>,
    /// The selected object, which has a tab.
    object: Option<object::Object>,
    /// What the font and paragraph controls show; only the Home tab has them.
    format: Option<crate::format_text_ui::ribbon::Shown>,
}

/// The row a tab puts its groups in.
struct Groups<'a, 'b> {
    row: &'a mut RibbonRow<'b>,
    /// A dialog is open: the buttons with an action of the ribbon's own are off, as the commands are.
    covered: bool,
}

/// Shows the groups of `tab`.
fn show_tab(row: &mut RibbonRow<'_>, tab: &RibbonTabId, state: &RibbonState, actions: &mut Outbox<'_, RibbonAction>) {
    let row = &mut Groups { row, covered: state.covered };
    match tab {
        RibbonTabId::Home => home::home_tab(row, state, actions),
        RibbonTabId::Insert => insert::insert_tab(row, &state.seals, actions),
        RibbonTabId::Draw => draw::draw_tab(row, state, actions),
        RibbonTabId::Layout => layout::layout_tab(row, actions),
        RibbonTabId::Forms => forms::forms_tab(row, &state.seals, actions),
        RibbonTabId::Review => review::review_tab(row, state, actions),
        RibbonTabId::Convert => convert::convert_tab(row, actions),
        RibbonTabId::View => view::view_tab(row),
        RibbonTabId::Object => {
            if let Some(object) = &state.object {
                object::object_tab(row, object, actions);
            }
        }
    }
}

/// Office document families supported by the Convert ▸ Create PDF file picker.
#[derive(Clone, Copy, MemoProps)]
pub(crate) enum OfficePickKind {
    Word,
    Excel,
    PowerPoint,
}

impl OfficePickKind {
    fn request(self) -> PickRequest {
        match self {
            Self::Word => PickRequest::open_many("create.word")
                .title(tl!("Create PDF from file…"))
                .filter("Word", &["docx", "doc", "docm", "dot", "dotx", "dotm", "odt", "ott", "rtf"]),
            Self::Excel => PickRequest::open_many("create.excel")
                .title(tl!("Create PDF from file…"))
                .filter("Excel", &["xlsx", "xls", "xlsm", "xlt", "xltx", "xltm", "ods", "ots"]),
            Self::PowerPoint => PickRequest::open_many("create.ppt")
                .title(tl!("Create PDF from file…"))
                .filter("PowerPoint", &["pptx", "ppt", "pptm", "pot", "potx", "potm", "pps", "ppsx", "ppsm", "odp", "otp"]),
        }
    }
}

/// Actions of the ribbon's own buttons that need `&mut HaloPdfApp`, which run after `Ribbon::show_kept`.
#[derive(Clone, MemoProps)]
enum RibbonAction {
    /// A pick of the Home tab's font or paragraph controls.
    Format(crate::format_text_ui::ribbon::Pick),
    /// Ready-made markup taken in hand.
    TakeMarkup(home::Markup),
    /// A pen taken in hand.
    TakePen(draw::Pen),
    /// The custom stamp at this place, a seal, taken in hand.
    TakeSeal(usize),
    ToggleCommentPin,
    OpenMergeDialog,
    PickOffice(OfficePickKind),
    /// The window of the conversions, with their options.
    OfficeOptions,
    /// A change to the selected object.
    Change(object::Change),
}

impl RibbonAction {
    fn apply(self, app: &mut HaloPdfApp, ctx: &egui::Context) {
        match self {
            Self::Format(pick) => crate::format_text_ui::ribbon::run(app, ctx, pick),
            Self::TakeMarkup(markup) => markup.run(app, ctx),
            Self::TakePen(pen) => pen.run(app, ctx),
            Self::TakeSeal(at) => app.start_seal_task(ctx, crate::seal_ui::Task::Take(at)),
            Self::ToggleCommentPin => app.comment_prefs.pinned = !app.comment_prefs.pinned,
            Self::OpenMergeDialog => app.open_merge_dialog(),
            Self::Change(change) => change.run(app, ctx),
            Self::PickOffice(kind) => pick_office_to_pdf(app, kind),
            Self::OfficeOptions => {
                #[cfg(not(target_arch = "wasm32"))]
                app.show_office_window();
            }
        }
    }
}

pub(crate) fn pick_office_to_pdf(app: &mut HaloPdfApp, kind: OfficePickKind) {
    app.pick_file(kind.request(), None, move |app, ctx, picked| match picked {
        #[cfg(not(target_arch = "wasm32"))]
        Picked::Paths(paths) => {
            for path in paths {
                app.open_path_in_group(&path.to_string_lossy(), None);
            }
        }
        Picked::Contents(files) => {
            for (name, bytes) in files {
                if let Err(error) = app.open_bytes(ctx, &name, None, bytes) {
                    app.notify_fmt("Couldn't open {name}: {e}", &[("name", &name), ("e", &error)]);
                }
            }
        }
        _ => {}
    });
}

/// A group of `row` with room at both sides, so that its controls keep clear of the dividers. The ribbon's card keeps the
/// room above and below; the group is as high as the row, so a column of small buttons stands in its middle.
fn airy_group(row: &mut Groups<'_, '_>, key: &'static str, title: &'static str, icon: &'static str, body: impl FnMut(&mut Ui)) {
    airy(row, RibbonGroup::new(key, title, IconId::new(icon).into()), body);
}

/// [`airy_group`], `group` being one with more than a title and an icon.
fn airy(row: &mut Groups<'_, '_>, group: RibbonGroup, mut body: impl FnMut(&mut Ui)) {
    let on = !row.covered;
    row.row.group(group, |ui| {
        ui.add_space(6.0);
        Row::new().enabled(on).pad(Pad::Control).pad_edges(PadEdges::Inline).gap(Gap::Row).sizing(Sizing::FillHeight).show(ui, |ui, _| body(ui));
        ui.add_space(6.0);
    });
}

fn panel_cmd(panel: &str) -> CommandRef {
    CommandRef::with_params(PANEL, serde_json::json!({ "panel": panel }))
}
