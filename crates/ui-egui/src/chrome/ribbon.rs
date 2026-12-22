//! Microsoft Office Fluent Ribbon built over `craft::menu::Ribbon`.
//!
//! Designed with calm, spacious horizontal rhythm across every tab: generous padding inside every
//! group, hero stacked actions paired with airy 2-row inline labeled controls (which gracefully
//! compact to icons on narrow windows — never cramped 3-story stacks), and concise localized
//! labels verified against `craft-i18n`.

use craft::behavior::IconId;
use craft::host::target::MenuPlacement;
use craft::host::{PickRequest, Picked};
use craft::keymap::CommandRef;
use craft::menu::ribbon::{SmallRows, small_rows};
use craft::menu::{Ribbon, RibbonGroup, RibbonMenuRequest, RibbonRow, RibbonTab};
use craft::ui::buttons::{Arrangement, Button, ToggleButton};
use craft::ui::contract::{Bind, BodyCx, Gap, MemoProps, Outbox, Pad, PadEdges, Props as _, Show as _, ShowContainer as _, Sizing};
use craft::ui::layout_components::Row;
use craft::ui::menu::MenuItem;
use craft::ui::patterns::panels::CommandPalette;
use craft::ui::runtime::windows::WindowHost;
use craft::ui::tabs::StripEnd;
use egui::Ui;

use crate::menus::PANEL;
use crate::{HaloPdfApp, Mode, QuickTool};

/// Top-level tabs of the Office Fluent Ribbon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, MemoProps)]
pub enum RibbonTabId {
    #[default]
    Home,
    Insert,
    Comment,
    Edit,
    Pages,
    FormsSign,
    Convert,
    View,
    /// Contextual tab shown while editing/adding text or selecting text content.
    FormatContext,
    /// Contextual tab shown while a comment/drawing markup tool is active.
    MarkupContext,
}

impl RibbonTabId {
    /// The tab `name` names (`--ribbon-tab insert`): the top-level tabs only, as the contextual ones come and go
    /// with the tool.
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "home" => Self::Home,
            "insert" => Self::Insert,
            "comment" | "comments" => Self::Comment,
            "edit" => Self::Edit,
            "pages" => Self::Pages,
            "sign" | "e-sign" => Self::FormsSign,
            "convert" => Self::Convert,
            "view" => Self::View,
            _ => return None,
        })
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
fn palette_entries(app: &HaloPdfApp, ctx: &egui::Context) -> Vec<craft::ui::menu::HelpEntry> {
    use craft::ui::menu::HelpEntry;
    use halopdf_engine::catalog::{Availability, TOOL_GROUPS};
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
    let text_active = matches!(app.quick_tool, QuickTool::EditText | QuickTool::AddText)
        || app.active.and_then(|i| app.views.get(i)).is_some_and(|v| v.session.line_editor.is_some() || v.session.content.draft.is_some());
    let markup_active = matches!(app.quick_tool, QuickTool::Comment(_));

    let mut tabs = vec![
        RibbonTab::new(RibbonTabId::Home, tl!("Home")),
        RibbonTab::new(RibbonTabId::Insert, tl!("Insert")),
        RibbonTab::new(RibbonTabId::Comment, tl!("Comments")),
        RibbonTab::new(RibbonTabId::Edit, tl!("Edit")),
        RibbonTab::new(RibbonTabId::Pages, tl!("Pages")),
        RibbonTab::new(RibbonTabId::FormsSign, tl!("E-Sign")),
        RibbonTab::new(RibbonTabId::Convert, tl!("Convert")),
        RibbonTab::new(RibbonTabId::View, tl!("View")),
    ];
    if text_active {
        tabs.push(RibbonTab::new(RibbonTabId::FormatContext, tl!("Format")).contextual());
    } else if app.ribbon_tab == RibbonTabId::FormatContext {
        app.ribbon_tab = RibbonTabId::Edit;
    }
    if markup_active {
        tabs.push(RibbonTab::new(RibbonTabId::MarkupContext, tl!("Drawing")).contextual());
    } else if app.ribbon_tab == RibbonTabId::MarkupContext {
        app.ribbon_tab = RibbonTabId::Comment;
    }

    let trailing = [
        StripEnd::command(tl!("All tools"), IconId::new("layout_grid").into(), CommandRef::new("view.tools_pane")),
        StripEnd::command(tl!("Properties"), IconId::new("info").into(), CommandRef::new("file.properties")),
    ];

    let mut toggle_minimise = false;
    let minimised = app.ribbon_minimised;
    let mut ctx_menu = |ui: &mut Ui, _req: &RibbonMenuRequest, _: &mut BodyCx<'_>| {
        let label = if minimised { tl!("Expand") } else { tl!("Collapse") };
        if MenuItem::new(label).show(ui).response.clicked() {
            toggle_minimise = true;
        }
        MenuItem::command("view.tools_pane").show(ui);
        MenuItem::command("view.side_panel").show(ui);
        MenuItem::command("app.preferences").show(ui);
    };

    // Word for Mac's ribbon (`theme::RIBBON_LOOK`): a white card of untitled groups on the grey chrome.
    let look = crate::theme::RIBBON_LOOK;
    // Everything the tabs read of the app: a tab runs again only when this, or the state of a command on it, changed.
    let state = RibbonState {
        language: crate::i18n::current().code(),
        select: matches!(app.quick_tool, QuickTool::Select),
        hand: matches!(app.quick_tool, QuickTool::Hand),
        comment_pinned: app.comment_prefs.pinned,
    };
    let mut actions = Vec::new();
    let mut ribbon_minimised = app.ribbon_minimised;
    let ribbon_out = Ribbon::new(tl!("Tools"), &tabs, Bind::given(app.ribbon_tab))
        .trailing(&trailing)
        .minimised(Bind::bound(&mut ribbon_minimised))
        .context_menu(&mut ctx_menu)
        .look(look)
        .launcher_icon(IconId::new("chevron_down"))
        .show_kept(ui, &state, &mut actions, show_tab);

    #[cfg(test)]
    super::reach_tests::keep_ribbon(ui.ctx(), app.ribbon_tab, ribbon_out.controls.clone());
    app.ribbon_minimised = ribbon_minimised;
    if toggle_minimise {
        app.ribbon_minimised = !app.ribbon_minimised;
    }
    if let Some(next) = ribbon_out.shown
        && next != app.ribbon_tab
    {
        app.ribbon_tab = next;
        // Clicking a tab while minimised expands the Ribbon like Word/PowerPoint.
        if app.ribbon_minimised && ribbon_out.picked.is_some() {
            app.ribbon_minimised = false;
        }
    }
    for action in actions {
        action.apply(app, ui.ctx());
    }
}

/// What the tabs read of the app besides the commands' states, which the framework follows.
#[derive(MemoProps)]
struct RibbonState {
    /// The interface language: the tabs translate their labels.
    language: &'static str,
    select: bool,
    hand: bool,
    comment_pinned: bool,
}

/// Shows the groups of `tab`.
fn show_tab(row: &mut RibbonRow<'_>, tab: &RibbonTabId, state: &RibbonState, actions: &mut Outbox<'_, RibbonAction>) {
    match tab {
        RibbonTabId::Home => home_tab(row, state),
        RibbonTabId::Insert => insert_tab(row),
        RibbonTabId::Comment => comment_tab(row, state, actions),
        RibbonTabId::Edit => edit_tab(row, actions),
        RibbonTabId::Pages => pages_tab(row, actions),
        RibbonTabId::FormsSign => forms_sign_tab(row),
        RibbonTabId::Convert => convert_tab(row, actions),
        RibbonTabId::View => view_tab(row),
        RibbonTabId::FormatContext => format_context_tab(row, actions),
        RibbonTabId::MarkupContext => markup_context_tab(row, state, actions),
    }
}

/// Office document families supported by the Convert ▸ Create PDF file picker.
#[derive(Clone, Copy, MemoProps)]
enum OfficePickKind {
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
#[derive(Clone, Copy, MemoProps)]
enum RibbonAction {
    OpenEditPanel,
    ToggleCommentPin,
    OpenStampGroup,
    OpenMergeDialog,
    OpenSplitDialog,
    PickOffice(OfficePickKind),
}

impl RibbonAction {
    fn apply(self, app: &mut HaloPdfApp, ctx: &egui::Context) {
        match self {
            Self::OpenEditPanel => {
                app.switch_mode(ctx, Mode::Edit, true);
                app.set_left_open(true);
            }
            Self::ToggleCommentPin => app.comment_prefs.pinned = !app.comment_prefs.pinned,
            Self::OpenStampGroup => app.run_command(ctx, "comment.stamp"),
            Self::OpenMergeDialog => app.open_merge_dialog(),
            Self::OpenSplitDialog => app.open_split(ctx, false),
            Self::PickOffice(kind) => pick_office_to_pdf(app, kind),
        }
    }
}

fn pick_office_to_pdf(app: &mut HaloPdfApp, kind: OfficePickKind) {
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

// ---- Airy, Balanced Office Ribbon Primitives ---------------------------------------------------

/// Add calm, uniform horizontal breathing room inside every Ribbon group so controls never hug
/// dividers and tabs distribute evenly across standard desktop widths. The ribbon's card keeps the room above and below;
/// the group is as high as the row, so a column of small buttons stands in its middle.
fn airy_group(row: &mut RibbonRow<'_>, key: &'static str, title: &'static str, icon: &'static str, mut body: impl FnMut(&mut Ui)) {
    row.group(RibbonGroup::new(key, title, IconId::new(icon).into()), |ui| {
        ui.add_space(6.0);
        Row::new().pad(Pad::Control).pad_edges(PadEdges::Inline).gap(Gap::Row).sizing(Sizing::FillHeight).show(ui, |ui, _| body(ui));
        ui.add_space(6.0);
    });
}

fn hero_cmd(ui: &mut Ui, cmd: impl Into<CommandRef>, label: &'static str, icon: &'static str) {
    Button::command(cmd).label(label).icon(IconId::new(icon)).arrangement(Arrangement::Stacked).show(ui);
}

fn hero_toggle(ui: &mut Ui, cmd: impl Into<CommandRef>, label: &'static str, icon: &'static str) {
    ToggleButton::command(cmd).label(label).icon(IconId::new(icon)).arrangement(Arrangement::Stacked).show(ui);
}

/// A large button whose label is the short, one-line name (a stacked label longer than ten characters is broken in
/// two), with the full name in its tooltip.
fn hero_short(ui: &mut Ui, cmd: impl Into<CommandRef>, label: &'static str, full: &'static str, icon: &'static str) {
    Button::command(cmd).label(label).tooltip(full).icon(IconId::new(icon)).arrangement(Arrangement::Stacked).show(ui);
}

/// [`hero_short`] for a toggle.
fn hero_toggle_short(ui: &mut Ui, cmd: impl Into<CommandRef>, label: &'static str, full: &'static str, icon: &'static str) {
    ToggleButton::command(cmd).label(label).tooltip(full).icon(IconId::new(icon)).arrangement(Arrangement::Stacked).show(ui);
}

/// Labeled inline button (icon + concise label) for relaxed 2-row columns; automatically compacts
/// to icon-only when the Ribbon narrows a group.
fn inline_cmd(ui: &mut Ui, cmd: impl Into<CommandRef>, label: &'static str, icon: &'static str) {
    Button::command(cmd).label(label).icon(IconId::new(icon)).arrangement(Arrangement::Inline).show(ui);
}

fn inline_toggle(ui: &mut Ui, cmd: impl Into<CommandRef>, label: &'static str, icon: &'static str) {
    ToggleButton::command(cmd).label(label).icon(IconId::new(icon)).arrangement(Arrangement::Inline).show(ui);
}

/// Relaxed 2-row column of inline controls (never cramped 3-row icon towers), in the middle of the ribbon's height.
fn two_row_col(ui: &mut Ui, mut top: impl FnMut(&mut Ui), mut bottom: impl FnMut(&mut Ui)) {
    small_rows(ui, SmallRows::Two, |ui| {
        top(ui);
        bottom(ui);
    });
}

fn panel_cmd(panel: &str) -> CommandRef {
    CommandRef::with_params(PANEL, serde_json::json!({ "panel": panel }))
}

// ---- Tab 1: Home: the everyday essentials, one group per job --------------------------------

fn home_tab(row: &mut RibbonRow<'_>, state: &RibbonState) {
    airy_group(row, "home.file", tl!("File"), "folder_open", |ui| {
        hero_cmd(ui, "file.open", tl!("Open"), "folder_open");
        hero_cmd(ui, "file.save", tl!("Save"), "save");
        hero_cmd(ui, "print.dialog", tl!("Print"), "printer");
        two_row_col(
            ui,
            |ui| inline_cmd(ui, "file.save_as", tl!("Save as…"), "file-down"),
            |ui| inline_cmd(ui, "file.properties", tl!("Properties"), "info"),
        );
    });

    airy_group(row, "home.tools", tl!("Tools"), "mouse_pointer_2", |ui| {
        Button::command("view.select_tool")
            .label(tl!("Select"))
            .icon(IconId::new("mouse_pointer_2"))
            .arrangement(Arrangement::Stacked)
            .selected(state.select)
            .show(ui);
        Button::command("view.hand_tool")
            .label(tl!("Hand"))
            .icon(IconId::new("hand"))
            .arrangement(Arrangement::Stacked)
            .selected(state.hand)
            .show(ui);
        two_row_col(
            ui,
            |ui| inline_cmd(ui, "view.marquee_zoom", tl!("Marquee zoom"), "zoom_in"),
            |ui| inline_cmd(ui, "edit.snapshot", tl!("Take a snapshot"), "camera"),
        );
    });

    airy_group(row, "home.annotate", tl!("Markup"), "highlighter", |ui| {
        hero_cmd(ui, "comment.highlight", tl!("Highlight"), "highlighter");
        hero_cmd(ui, "comment.note", tl!("Note"), "sticky-note");
        hero_cmd(ui, "comment.freetext", tl!("Text box"), "type");
        hero_cmd(ui, "comment.ink", tl!("Draw"), "pencil");
    });

    airy_group(row, "home.edit", tl!("Edit"), "text-cursor-input", |ui| {
        hero_cmd(ui, "edit.edit_text", tl!("Edit"), "text-cursor-input");
        hero_cmd(ui, "edit.text", tl!("Add text"), "type");
        hero_cmd(ui, "edit.image", tl!("Image"), "image-plus");
    });

    airy_group(row, "home.find", tl!("Find"), "search", |ui| {
        hero_cmd(ui, "edit.find", tl!("Find"), "search");
        hero_cmd(ui, "edit.replace", tl!("Replace"), "replace");
    });
}

// ---- Tab 2: Insert: what goes onto the pages ---------------------------------------------------

fn insert_tab(row: &mut RibbonRow<'_>) {
    airy_group(row, "insert.pages", tl!("Pages"), "file-plus-2", |ui| {
        hero_short(ui, "page.insert", tl!("Insert"), tl!("Insert pages"), "file-input");
        hero_cmd(ui, "page.insert_blank", tl!("Blank page"), "new_file");
    });

    airy_group(row, "insert.content", tl!("Insert"), "type", |ui| {
        hero_cmd(ui, "edit.text", tl!("Add text"), "type");
        hero_cmd(ui, "edit.image", tl!("Image"), "image-plus");
        hero_cmd(ui, "edit.link", tl!("Links"), "link");
        two_row_col(
            ui,
            |ui| inline_cmd(ui, "edit.attach", tl!("Attachment"), "paperclip"),
            |ui| inline_cmd(ui, "bookmark.add", tl!("Bookmarks"), "bookmark-plus"),
        );
    });

    airy_group(row, "insert.marks", tl!("Appearance"), "heading", |ui| {
        hero_cmd(ui, "edit.watermark", tl!("Watermark"), "stamp");
        hero_cmd(ui, "edit.background", tl!("Background"), "palette");
        two_row_col(
            ui,
            |ui| inline_cmd(ui, "edit.header_footer", tl!("Header and footer"), "heading"),
            |ui| inline_cmd(ui, "page.number", tl!("Number pages"), "list"),
        );
        two_row_col(
            ui,
            |ui| inline_cmd(ui, "edit.bates", tl!("Bates numbering"), "hash"),
            |ui| inline_cmd(ui, "comment.stamp", tl!("Stamp"), "stamp"),
        );
    });

    airy_group(row, "insert.sign", tl!("Sign"), "signature", |ui| {
        hero_cmd(ui, "sign.fill.signature", tl!("Sign"), "signature");
        two_row_col(
            ui,
            |ui| inline_cmd(ui, "sign.fill.initials", tl!("Initials"), "a-large-small"),
            |ui| inline_cmd(ui, "sign.fill.date", tl!("Date"), "clock-3"),
        );
    });
}

// ---- Tab 3: Comments: mark up, annotate and review -------------------------------------------

fn comment_tab(row: &mut RibbonRow<'_>, state: &RibbonState, actions: &mut Outbox<'_, RibbonAction>) {
    airy_group(row, "comment.markup", tl!("Markup"), "highlighter", |ui| {
        hero_cmd(ui, "comment.highlight", tl!("Highlight"), "highlighter");
        hero_cmd(ui, "comment.underline", tl!("Underline"), "text_underline");
        hero_cmd(ui, "comment.strikeout", tl!("Strikethrough"), "text_strikethrough");
        two_row_col(
            ui,
            |ui| inline_cmd(ui, "comment.squiggly", tl!("Squiggly underline"), "spline"),
            |ui| inline_cmd(ui, "comment.caret", tl!("Insert text"), "message-square-text"),
        );
    });

    airy_group(row, "comment.notes", tl!("Note"), "sticky-note", |ui| {
        hero_cmd(ui, "comment.note", tl!("Note"), "sticky-note");
        hero_cmd(ui, "comment.freetext", tl!("Text box"), "type");
        if Button::new(tl!("Stamp")).icon(IconId::new("stamp")).arrangement(Arrangement::Stacked).show(ui).clicked() {
            actions.send(RibbonAction::OpenStampGroup);
        }
        two_row_col(
            ui,
            |ui| inline_cmd(ui, "comment.callout", tl!("Callout"), "message-square-quote"),
            |ui| inline_cmd(ui, "comment.attach", tl!("Attachment"), "paperclip"),
        );
    });

    airy_group(row, "comment.draw", tl!("Shapes"), "pencil", |ui| {
        hero_cmd(ui, "comment.ink", tl!("Draw"), "pencil");
        hero_cmd(ui, "comment.eraser", tl!("Eraser"), "eraser");
        two_row_col(ui, |ui| inline_cmd(ui, "comment.line", tl!("Line"), "minus"), |ui| inline_cmd(ui, "comment.arrow", tl!("Arrow"), "move-right"));
        two_row_col(
            ui,
            |ui| inline_cmd(ui, "comment.square", tl!("Rectangle"), "square"),
            |ui| inline_cmd(ui, "comment.circle", tl!("Oval"), "circle"),
        );
    });

    airy_group(row, "comment.review", tl!("Review"), "message-square-text", |ui| {
        hero_cmd(ui, "comment.list", tl!("Comments"), "message-square-text");
        if ToggleButton::new(tl!("Pin"), Bind::given(state.comment_pinned))
            .icon(IconId::new("pin"))
            .arrangement(Arrangement::Stacked)
            .show(ui)
            .response
            .clicked()
        {
            actions.send(RibbonAction::ToggleCommentPin);
        }
        two_row_col(
            ui,
            |ui| inline_cmd(ui, "comment.export", tl!("Export"), "file-output"),
            |ui| inline_cmd(ui, "comment.flatten", tl!("Flatten"), "layers"),
        );
    });
}

// ---- Tab 4: Edit: change the content itself --------------------------------------------------

fn edit_tab(row: &mut RibbonRow<'_>, actions: &mut Outbox<'_, RibbonAction>) {
    airy_group(row, "edit.content", tl!("Text"), "text-cursor-input", |ui| {
        hero_cmd(ui, "edit.edit_text", tl!("Edit"), "text-cursor-input");
        hero_cmd(ui, "edit.text", tl!("Add text"), "type");
        hero_cmd(ui, "edit.image", tl!("Image"), "image-plus");
        two_row_col(
            ui,
            |ui| {
                if Button::new(tl!("Format")).icon(IconId::new("a-large-small")).arrangement(Arrangement::Inline).show(ui).clicked() {
                    actions.send(RibbonAction::OpenEditPanel);
                }
            },
            |ui| inline_cmd(ui, "edit.link", tl!("Links"), "link"),
        );
    });

    airy_group(row, "edit.redact", tl!("Redact"), "rectangle", |ui| {
        hero_cmd(ui, "redact.mark", tl!("Redact"), "rectangle");
        hero_cmd(ui, "redact.apply", tl!("Apply"), "check");
        two_row_col(
            ui,
            |ui| inline_cmd(ui, "redact.search", tl!("Find text and redact…"), "file-search"),
            |ui| inline_cmd(ui, "redact.sanitize", tl!("Sanitize"), "shield-check"),
        );
    });

    airy_group(row, "edit.protect", tl!("Security"), "lock", |ui| {
        hero_cmd(ui, "protect.password", tl!("Password"), "lock");
        hero_cmd(ui, "protect.properties", tl!("Security"), "shield-check");
    });

    airy_group(row, "edit.ocr", tl!("Optimize"), "scan-text", |ui| {
        hero_cmd(ui, "ocr.recognize", "OCR", "scan-text");
        hero_cmd(ui, "ocr.enhance", tl!("Optimize"), "sparkles");
        hero_short(ui, "optimize.reduce", tl!("Compress"), tl!("Reduce file size"), "file-down");
    });
}

// ---- Tab 5: Pages: files in, pages around, files out -----------------------------------------

fn pages_tab(row: &mut RibbonRow<'_>, actions: &mut Outbox<'_, RibbonAction>) {
    airy_group(row, "pages.document", tl!("Pages"), "layout_grid", |ui| {
        hero_short(ui, "page.organize", tl!("Organize"), tl!("Organize pages"), "layout_grid");
        hero_cmd(ui, "page.rotate", tl!("Rotate"), "rotate_cw");
        hero_cmd(ui, "page.delete", tl!("Delete"), "trash-2");
        two_row_col(
            ui,
            |ui| inline_cmd(ui, "page.duplicate", tl!("Duplicate"), "copy-plus"),
            |ui| inline_cmd(ui, "page.reverse", tl!("Reverse"), "swap_vertical"),
        );
    });

    airy_group(row, "pages.external", tl!("Files"), "file-input", |ui| {
        hero_cmd(ui, "page.insert", tl!("Insert"), "file-input");
        hero_cmd(ui, "page.replace", tl!("Replace"), "replace");
        hero_cmd(ui, "page.extract", tl!("Extract"), "file-output");
    });

    airy_group(row, "pages.layout", tl!("Layout"), "crop", |ui| {
        hero_cmd(ui, "page.crop", tl!("Crop"), "crop");
        two_row_col(
            ui,
            |ui| inline_cmd(ui, "page.number", tl!("Number pages"), "hash"),
            |ui| inline_cmd(ui, "page.boxes", tl!("Set page boxes…"), "square-dashed-mouse-pointer"),
        );
    });

    airy_group(row, "pages.tools", tl!("Tools"), "files", |ui| {
        if Button::new(tl!("Merge")).icon(IconId::new("files")).arrangement(Arrangement::Stacked).show(ui).clicked() {
            actions.send(RibbonAction::OpenMergeDialog);
        }
        if Button::new(tl!("Split")).icon(IconId::new("scissors")).arrangement(Arrangement::Stacked).show(ui).clicked() {
            actions.send(RibbonAction::OpenSplitDialog);
        }
    });
}

// ---- Tab 6: E-Sign: fill, sign and certify ---------------------------------------------------

fn forms_sign_tab(row: &mut RibbonRow<'_>) {
    airy_group(row, "sign.fill", tl!("Sign"), "signature", |ui| {
        hero_cmd(ui, "sign.fill.signature", tl!("Sign"), "signature");
        hero_cmd(ui, "sign.fill.text", tl!("Text"), "type");
        two_row_col(
            ui,
            |ui| inline_cmd(ui, "sign.fill.check", tl!("Checkmark"), "check"),
            |ui| inline_cmd(ui, "sign.fill.cross", tl!("Cross"), "close"),
        );
        two_row_col(
            ui,
            |ui| inline_cmd(ui, "sign.fill.initials", tl!("Initials"), "a-large-small"),
            |ui| inline_cmd(ui, "sign.fill.date", tl!("Date"), "clock-3"),
        );
    });

    airy_group(row, "sign.forms", tl!("Forms"), "text-cursor-input", |ui| {
        hero_cmd(ui, "form.prepare", tl!("Forms"), "text-cursor-input");
        hero_short(ui, "form.detect", tl!("Auto-detect"), tl!("Detect form fields"), "scan");
        two_row_col(
            ui,
            |ui| inline_cmd(ui, "form.add.text", tl!("Text field"), "text-cursor-input"),
            |ui| inline_cmd(ui, "form.add.checkbox", tl!("Checkbox"), "check-circle-2"),
        );
        two_row_col(
            ui,
            |ui| inline_cmd(ui, "form.add.radio", tl!("Radio button"), "circle"),
            |ui| inline_cmd(ui, "form.add.signature", tl!("Signature"), "signature"),
        );
    });

    airy_group(row, "sign.certs", tl!("Certificates"), "badge-check", |ui| {
        hero_cmd(ui, "sign.digital", tl!("Sign"), "signature");
        hero_cmd(ui, "sign.certify", tl!("Certify"), "badge-check");
        hero_cmd(ui, "sign.validate", tl!("Validate"), "shield-check");
    });
}

// ---- Tab 7: Convert: other formats to PDF, PDF to other formats ------------------------------

fn convert_tab(row: &mut RibbonRow<'_>, actions: &mut Outbox<'_, RibbonAction>) {
    airy_group(row, "convert.to_pdf", tl!("Create PDF"), "conv-file-pdf", |ui| {
        if Button::new("Word").icon(IconId::new("conv-word-pdf")).arrangement(Arrangement::Stacked).show(ui).clicked() {
            actions.send(RibbonAction::PickOffice(OfficePickKind::Word));
        }
        if Button::new("Excel").icon(IconId::new("conv-excel-pdf")).arrangement(Arrangement::Stacked).show(ui).clicked() {
            actions.send(RibbonAction::PickOffice(OfficePickKind::Excel));
        }
        if Button::new("PPT").icon(IconId::new("conv-ppt-pdf")).arrangement(Arrangement::Stacked).show(ui).clicked() {
            actions.send(RibbonAction::PickOffice(OfficePickKind::PowerPoint));
        }
        hero_cmd(ui, "create.images", tl!("Images"), "conv-img-pdf");
        two_row_col(
            ui,
            |ui| inline_cmd(ui, "create.clipboard", tl!("Clipboard"), "conv-clip-pdf"),
            |ui| inline_cmd(ui, "create.multiple", tl!("Multiple files"), "files"),
        );
    });

    airy_group(row, "convert.from_pdf", tl!("Export a PDF"), "conv-pdf-word", |ui| {
        hero_cmd(ui, "export.docx", "Word", "conv-pdf-word");
        hero_cmd(ui, "export.pptx", "PPT", "conv-pdf-ppt");
        hero_cmd(ui, "export.image", tl!("Image"), "conv-pdf-img");
        two_row_col(
            ui,
            |ui| inline_cmd(ui, "export.html", "HTML", "conv-pdf-html"),
            |ui| inline_cmd(ui, "export.text", tl!("Text"), "conv-pdf-text"),
        );
        two_row_col(ui, |ui| inline_cmd(ui, "export.rtf", "RTF", "conv-pdf-rtf"), |ui| inline_cmd(ui, "standards.pdfa", "PDF/A", "conv-pdfa"));
    });

    airy_group(row, "convert.compress", tl!("Optimize"), "conv-compress-pdf", |ui| {
        hero_short(ui, "optimize.advanced", tl!("Compress"), tl!("Reduce file size"), "conv-compress-pdf");
    });
}

// ---- Tab 8: View: how the pages show ---------------------------------------------------------

fn view_tab(row: &mut RibbonRow<'_>) {
    airy_group(row, "view.display", tl!("Display"), "columns-2", |ui| {
        hero_toggle_short(ui, "view.layout.single", tl!("One page"), tl!("Single page"), "file-text");
        hero_toggle_short(ui, "view.layout.two_up", tl!("Two pages"), tl!("Two-page view"), "columns-2");
        hero_toggle_short(ui, "view.continuous", tl!("Scrolling"), tl!("Continuous scrolling"), "swap_vertical");
    });

    airy_group(row, "view.zoom", tl!("Zoom"), "zoom_in", |ui| {
        hero_short(ui, "view.fit_width_scrolling", tl!("Fit width"), tl!("Fit to width"), "move-horizontal");
        hero_short(ui, "view.fit_one_page", tl!("Fit page"), tl!("Fit one full page"), "maximize_2");
        two_row_col(
            ui,
            |ui| inline_cmd(ui, "view.zoom.in", tl!("Zoom in"), "zoom_in"),
            |ui| inline_cmd(ui, "view.zoom.out", tl!("Zoom out"), "zoom_out"),
        );
        two_row_col(
            ui,
            |ui| inline_cmd(ui, "view.zoom.actual_size", tl!("Actual size"), "scan"),
            |ui| inline_cmd(ui, "view.rotate.cw", tl!("Rotate clockwise"), "rotate_cw"),
        );
    });

    airy_group(row, "view.panes", tl!("Panels"), "panel-left", |ui| {
        hero_cmd(ui, panel_cmd("pages"), tl!("Pages"), "files");
        hero_cmd(ui, panel_cmd("bookmarks"), tl!("Bookmarks"), "bookmark");
        two_row_col(
            ui,
            |ui| inline_cmd(ui, panel_cmd("layers"), tl!("Layers"), "layers"),
            |ui| inline_cmd(ui, panel_cmd("attachments"), tl!("Attachments"), "paperclip"),
        );
        hero_toggle(ui, "view.rulers", tl!("Rulers"), "ruler");
    });

    airy_group(row, "view.window", tl!("Window"), "monitor", |ui| {
        hero_toggle(ui, "view.read_mode", tl!("Read mode"), "book-open");
        hero_toggle(ui, "view.full_screen", tl!("Maximize"), "maximize");
        two_row_col(
            ui,
            |ui| inline_toggle(ui, "view.split", tl!("Split"), "columns-2"),
            |ui| inline_cmd(ui, "file.word_count", tl!("Word count"), "hash"),
        );
    });
}

// ---- Contextual Tabs ---------------------------------------------------------------------------

fn format_context_tab(row: &mut RibbonRow<'_>, actions: &mut Outbox<'_, RibbonAction>) {
    airy_group(row, "ctx.format.font", tl!("Format"), "a-large-small", |ui| {
        if Button::new(tl!("Format")).icon(IconId::new("a-large-small")).arrangement(Arrangement::Stacked).show(ui).clicked() {
            actions.send(RibbonAction::OpenEditPanel);
        }
        hero_cmd(ui, "edit.edit_text", tl!("Edit"), "text-cursor-input");
        hero_cmd(ui, "edit.text", tl!("Add text"), "type");
        two_row_col(ui, |ui| inline_cmd(ui, "edit.image", tl!("Image"), "image-plus"), |ui| inline_cmd(ui, "edit.link", tl!("Links"), "link"));
        two_row_col(ui, |ui| inline_cmd(ui, "edit.replace", tl!("Replace"), "replace"), |ui| inline_cmd(ui, "edit.find", tl!("Find"), "search"));
    });
    airy_group(row, "ctx.format.history", tl!("Edit"), "undo", |ui| {
        hero_cmd(ui, "edit.undo", tl!("Undo"), "undo");
        hero_cmd(ui, "edit.redo", tl!("Redo"), "redo");
        hero_cmd(ui, "view.select_tool", tl!("Select"), "mouse_pointer_2");
    });
}

fn markup_context_tab(row: &mut RibbonRow<'_>, state: &RibbonState, actions: &mut Outbox<'_, RibbonAction>) {
    airy_group(row, "ctx.markup.tools", tl!("Markup"), "highlighter", |ui| {
        hero_cmd(ui, "comment.highlight", tl!("Highlight"), "highlighter");
        hero_cmd(ui, "comment.note", tl!("Note"), "sticky-note");
        hero_cmd(ui, "comment.freetext", tl!("Text box"), "type");
        hero_cmd(ui, "comment.ink", tl!("Draw"), "pencil");
        two_row_col(
            ui,
            |ui| inline_cmd(ui, "comment.underline", tl!("Underline"), "text_underline"),
            |ui| inline_cmd(ui, "comment.strikeout", tl!("Strikethrough"), "text_strikethrough"),
        );
    });
    airy_group(row, "ctx.markup.opts", tl!("Settings"), "settings-2", |ui| {
        if ToggleButton::new(tl!("Pin"), Bind::given(state.comment_pinned))
            .icon(IconId::new("pin"))
            .arrangement(Arrangement::Stacked)
            .show(ui)
            .response
            .clicked()
        {
            actions.send(RibbonAction::ToggleCommentPin);
        }
        hero_cmd(ui, "comment.list", tl!("Comments"), "message-square-text");
        hero_cmd(ui, "view.select_tool", tl!("Select"), "mouse_pointer_2");
    });
}
