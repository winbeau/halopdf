//! The dock around the page: the Tools panel, the toolbar rail and the eleven side panels
//! ([`crate::RightPanel`]) as panels of one [`Workspace`], shown by a [`DockArea`].
//!
//! The workspace is the one record of which panels are open and where they sit. Settings written
//! by earlier versions (`side_panels`, `docking`) are read once by [`migrate`].

use std::collections::BTreeSet;
use std::sync::Arc;

use egui::Ui;
use halopdf_behavior::dock::{
    Action, Column, DockEdge, DockError, DockPlacement, Floating, Group, Layout, Node, PanelPlace, PanelState, Permissions, SplitSize, Target,
    Workspace, node_at,
};
use halopdf_behavior::{Axis, DockSide, IconId};
use halopdf_keymap::CommandRef;
use halopdf_ui::buttons::IconButton;
use halopdf_ui::contract::{Bind, BodyCx, PlainData, Props as _, Show as _, SizeLimits};
use halopdf_ui::docking::{DockConfig, DockPanels, DockSizes, GroupAt, HeaderLead, HidePanels, IconicMode, PanelKey, PanelSpec, PanelSpecs};
use halopdf_ui::menu::PanelRow;
use halopdf_ui::patterns::dock::DockArea;
use halopdf_ui::primitives::IconSpec;
use halopdf_ui::runtime::env::Env;
use halopdf_ui::style::GlyphRole;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{HaloPdfApp, LeftPanel, Mode, RightPanel};

mod navigation;

/// Deepest split tree the old layout migration walks; the old renderer allowed far fewer.
const MAX_DEPTH: usize = 32;

/// A panel of the dock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelId {
    /// The tool panels (All tools, a tool's options).
    Tools,
    /// The rail of panel buttons and page navigation.
    Toolbar,
    /// The page area: the document canvas, which no action closes or moves.
    Document,
    /// [`RightPanel::Comments`].
    Comments,
    /// [`RightPanel::Bookmarks`].
    Bookmarks,
    /// [`RightPanel::Pages`].
    Pages,
    /// [`RightPanel::Fields`].
    Fields,
    /// [`RightPanel::Layers`].
    Layers,
    /// [`RightPanel::Attachments`].
    Attachments,
    /// [`RightPanel::Signatures`].
    Signatures,
    /// [`RightPanel::Accessibility`].
    Accessibility,
    /// [`RightPanel::Tags`].
    Tags,
    /// [`RightPanel::Search`].
    Search,
    /// [`RightPanel::Compare`].
    Compare,
}

/// The panels of the navigation pane, in the order it lists them: the first [`IN_VIEW`] stand at its top, the others in the
/// menu after them.
const SIDE: [PanelId; 11] = [
    PanelId::Pages,
    PanelId::Bookmarks,
    PanelId::Comments,
    PanelId::Search,
    PanelId::Layers,
    PanelId::Attachments,
    PanelId::Signatures,
    PanelId::Fields,
    PanelId::Accessibility,
    PanelId::Tags,
    PanelId::Compare,
];
const IN_VIEW: usize = 4;

impl PanelId {
    /// The name the panel option and the panel's toggle command use.
    pub fn name(self) -> &'static str {
        match self {
            Self::Tools => "tools",
            Self::Toolbar => "toolbar",
            Self::Document => "document",
            Self::Comments => "comments",
            Self::Bookmarks => "bookmarks",
            Self::Pages => "pages",
            Self::Fields => "fields",
            Self::Layers => "layers",
            Self::Attachments => "attachments",
            Self::Signatures => "signatures",
            Self::Accessibility => "accessibility",
            Self::Tags => "tags",
            Self::Search => "search",
            Self::Compare => "compare",
        }
    }

    /// The panel `name` names.
    pub fn parse(name: &str) -> Option<Self> {
        [Self::Tools, Self::Toolbar].into_iter().chain(SIDE).find(|panel| panel.name() == name)
    }

    /// The side panel this is, `None` for Tools and the toolbar.
    pub fn side(self) -> Option<RightPanel> {
        Some(match self {
            Self::Comments => RightPanel::Comments,
            Self::Bookmarks => RightPanel::Bookmarks,
            Self::Pages => RightPanel::Pages,
            Self::Fields => RightPanel::Fields,
            Self::Layers => RightPanel::Layers,
            Self::Attachments => RightPanel::Attachments,
            Self::Signatures => RightPanel::Signatures,
            Self::Accessibility => RightPanel::Accessibility,
            Self::Tags => RightPanel::Tags,
            Self::Search => RightPanel::Search,
            Self::Compare => RightPanel::Compare,
            Self::Tools | Self::Toolbar | Self::Document => return None,
        })
    }
}

impl From<RightPanel> for PanelId {
    /// The panel of side panel `panel`.
    fn from(panel: RightPanel) -> Self {
        match panel {
            RightPanel::Comments => Self::Comments,
            RightPanel::Bookmarks => Self::Bookmarks,
            RightPanel::Pages => Self::Pages,
            RightPanel::Fields => Self::Fields,
            RightPanel::Layers => Self::Layers,
            RightPanel::Attachments => Self::Attachments,
            RightPanel::Signatures => Self::Signatures,
            RightPanel::Accessibility => Self::Accessibility,
            RightPanel::Tags => Self::Tags,
            RightPanel::Search => Self::Search,
            RightPanel::Compare => Self::Compare,
        }
    }
}

impl From<LeftPanel> for PanelId {
    /// Every left panel is a view of the Tools panel.
    fn from(_: LeftPanel) -> Self {
        Self::Tools
    }
}

/// What may happen to `panel`. Tools and the toolbar never collapse to icons and never share their column; the page
/// area is protected; every other panel may close.
fn permissions(panel: &PanelId) -> Permissions {
    match panel {
        PanelId::Document => Permissions::PROTECTED,
        PanelId::Tools | PanelId::Toolbar => Permissions::ALL.collapses(false).shares_column(false),
        _ => Permissions::ALL,
    }
}

/// The edge of the rail's dock; the rail is on the start or the end side, never above or below.
fn rail_edge(side: DockSide) -> DockEdge {
    if side == DockSide::Start { DockEdge::Start } else { DockEdge::End }
}

/// Share of the window the start dock takes.
const START_SHARE: f32 = 0.2;
/// Share of the rest the page area takes beside the end dock.
const PAGE_SHARE: f32 = 0.8;

/// The Tools pane's default width at every window width. Its content has 248 points of it between the pane's margins:
/// room for two number fields with their units side by side in Format text.
pub(crate) const TOOLS_WIDTH: f32 = 288.0;
/// The least width of a pane: the back button, a few letters of the title, its count and three buttons fit its title row,
/// and a tool's name its lists.
const PANE_LEAST: f32 = 200.0;
/// The navigation pane's width until the user drags its edge.
const NAVIGATION_WIDTH: f32 = 288.0;
/// How far into the page area the floating toolbar starts. Production's quick bar stood 14 points into a narrow margin
/// and was 46 points wide, so its page-side edge was 60 points into the page area (which starts 3 points past the pane,
/// after the splitter); the rail is 52 points wide, so it starts 10 points past the pane to end just inside that edge
/// and leave the page's margin beyond it to the page.
const TOOLBAR_INSET: f32 = 10.0;
/// A toolbar that starts this far into the page area or less stands in its margin, and moves with the area's edge.
const TOOLBAR_MARGIN: f32 = 40.0;

/// The arrangement of a new install, as Word for Mac's: the navigation pane at the window's start edge, whose panels are one
/// collapsed group, the Tools pane at the end edge, and the toolbar floating at the start of the page area. With the
/// navigation pane on the other side the Tools pane changes sides too.
pub fn default_workspace(rail_side: DockSide) -> Workspace<PanelId> {
    let single = |panel| Column::new(vec![Group::new(vec![panel], 0)]);
    // The rail is one tool column wide: its column keeps the toolbar's grid, never the theme's column width.
    // The Tools pane opens at `TOOLS_WIDTH`, not the theme's column width.
    let (tools, toolbar) = (single(PanelId::Tools).with_width(TOOLS_WIDTH), single(PanelId::Toolbar).with_steps(1));
    let side = Column::new(vec![Group::new(SIDE.to_vec(), 0)]).with_iconic(true).with_width(NAVIGATION_WIDTH);
    let (start, end) = if rail_edge(rail_side) == DockEdge::Start { (vec![side], vec![tools]) } else { (vec![tools], vec![side]) };
    let page = Node::split(Axis::X, SplitSize::Ratio(PAGE_SHARE), Node::tabs(vec![PanelId::Document], 0), Node::dock(DockEdge::End, end));
    let root = Node::split(Axis::X, SplitSize::Ratio(START_SHARE), Node::dock(DockEdge::Start, start), page);
    let rect = egui::Rect::from_min_size(egui::pos2(TOOLBAR_INSET, 14.0), egui::vec2(48.0, 400.0));
    let floating = Floating::new(1, toolbar, rect);
    let mut workspace = Workspace::new(Layout::new(Some(root), vec![floating]));
    // Office Fluent Ribbon puts primary tools in the top Ribbon, so keep the Acrobat left Tools
    // sidebar and floating left hotbar tucked away initially (they reopen cleanly on demand).
    let _ = workspace.set_visible(PanelId::Tools, false, None, false, permissions);
    let _ = workspace.set_visible(PanelId::Toolbar, false, None, false, permissions);
    workspace
}

/// How wide the panes open at the window's start edge are together: where the page area starts.
fn start_room(app: &HaloPdfApp) -> f32 {
    let shown = |column: &&Column<PanelId>| column.panels().any(|panel| app.dock.layout().panel_state(panel) == PanelState::Front);
    let width = |column: &Column<PanelId>| column.width.unwrap_or(app.default_tools_width);
    dock_columns(&app.dock, DockEdge::Start).iter().filter(shown).map(width).sum()
}

/// The floating quick toolbar sits in the left margin of the page area, as production's does. The page area starts where the
/// panes at the window's start end, so the toolbar moves with their edge when one opens, closes or grows, and stays clear of
/// the page text. A toolbar the user has dragged elsewhere stays where it is, unless a pane opens over it.
fn keep_toolbar_in_the_margin(app: &mut HaloPdfApp) {
    let Some(rect) = toolbar_rect(&app.dock) else {
        app.toolbar_room = 0.0;
        return;
    };
    let room = start_room(app);
    let before = std::mem::replace(&mut app.toolbar_room, room);
    let x = rect.min.x;
    let covered = room > before && x < room;
    if (room - before).abs() < 0.5 || !(covered || (0.0..=TOOLBAR_MARGIN).contains(&(x - before))) {
        return;
    }
    let to = x + room - before;
    if to.is_finite() {
        move_toolbar(app, rect.translate(egui::vec2(to - x, 0.0)));
    }
}

/// The floating toolbar's window rect, `None` when the toolbar is docked or closed.
fn toolbar_rect(workspace: &Workspace<PanelId>) -> Option<egui::Rect> {
    workspace.layout().floating.iter().find(|window| window.contains(&PanelId::Toolbar)).map(|window| window.rect)
}

/// Moves the floating toolbar's window to `rect`. A refused move (a locked layout) leaves it where it is.
fn move_toolbar(app: &mut HaloPdfApp, rect: egui::Rect) {
    drop(Arc::make_mut(&mut app.dock).apply(Action::move_floating(PanelId::Toolbar, rect), false, permissions));
}

/// Home fits the localized tool list. An open document also needs room for the editing controls
/// that share this dock, so switching tools keeps both the controls and the page in place.
fn fit_tools_to_window(app: &mut HaloPdfApp, ui: &Ui) {
    let list_width = super::tools::all_tools_width(ui, app.all_tools_expanded);
    let width = if app.active.is_some() { list_width.max(TOOLS_WIDTH) } else { list_width };
    let previous = app.default_tools_width;
    if (width - previous).abs() < 1.0 {
        return;
    }
    let Some(edge) = edge_of(&app.dock, PanelId::Tools) else { return };
    let column_width = dock_columns(&app.dock, edge).iter().find(|col| col.panels().any(|p| *p == PanelId::Tools)).and_then(|col| col.width);
    if column_width.is_some_and(|current| (current - width).abs() < 1.0) {
        app.default_tools_width = width;
        return;
    }
    if column_width.is_some_and(|current| (current - previous).abs() >= 1.0) {
        return;
    }
    if Arc::make_mut(&mut app.dock).apply(Action::resize_column(PanelId::Tools, width), false, permissions).is_ok() {
        app.default_tools_width = width;
    }
}

/// The window edge whose dock holds `panel`, `None` when it is closed or floating.
fn edge_of(workspace: &Workspace<PanelId>, panel: PanelId) -> Option<DockEdge> {
    let mut pending: Vec<(&Node<PanelId>, usize)> = workspace.layout().root.iter().map(|node| (node, 0)).collect();
    while let Some((node, depth)) = pending.pop() {
        if depth > MAX_DEPTH {
            continue;
        }
        match node {
            Node::Split { first, second, .. } => {
                pending.push((&**first, depth + 1));
                pending.push((&**second, depth + 1));
            }
            Node::Dock { side, columns, .. } if columns.iter().any(|column| column.panels().any(|p| *p == panel)) => {
                return Some(*side);
            }
            _ => {}
        }
    }
    None
}

/// The columns of the dock at `edge`, from the window edge inward; empty when there is no such dock.
fn dock_columns(workspace: &Workspace<PanelId>, edge: DockEdge) -> &[Column<PanelId>] {
    let mut pending: Vec<(&Node<PanelId>, usize)> = workspace.layout().root.iter().map(|node| (node, 0)).collect();
    while let Some((node, depth)) = pending.pop() {
        if depth > MAX_DEPTH {
            continue;
        }
        match node {
            Node::Split { first, second, .. } => {
                pending.push((&**first, depth + 1));
                pending.push((&**second, depth + 1));
            }
            Node::Dock { side, columns, .. } if *side == edge => return columns,
            _ => {}
        }
    }
    &[]
}

/// `saved`, an arrangement of before the navigation pane, as it is now: the side panels, which were at the end edge, are the
/// navigation pane at the start edge, and the Tools pane, which was there, is at the end edge. What was open stays open, and
/// as wide. `None` for one the user arranged otherwise, which stays as it is.
pub(crate) fn with_navigation(saved: &Workspace<PanelId>) -> Option<Workspace<PanelId>> {
    let column = |edge, panel: PanelId| dock_columns(saved, edge).iter().find(|column| column.panels().any(|p| *p == panel));
    let side = column(DockEdge::End, PanelId::Pages)?;
    if side.panels().count() != SIDE.len() || !SIDE.iter().all(|panel| side.panels().any(|p| p == panel)) {
        return None;
    }
    let open = |panel| saved.layout().contains(&panel);
    let (tools, toolbar) = (column(DockEdge::Start, PanelId::Tools), toolbar_rect(saved));
    if open(PanelId::Tools) != tools.is_some() || open(PanelId::Toolbar) != toolbar.is_some() {
        return None;
    }
    let mut next = default_workspace(DockSide::Start);
    let front = side.groups.first().and_then(|group| group.panels.get(group.active)).copied();
    if let Some(front) = front {
        set_shown(&mut next, front, true).ok()?;
        if let Some(width) = side.width {
            next.apply(Action::resize_column(front, width), false, permissions).ok()?;
        }
        if open_side(saved).is_none() {
            set_shown(&mut next, front, false).ok()?;
        }
    }
    if let Some(tools) = tools {
        next.set_visible(PanelId::Tools, true, None, false, permissions).ok()?;
        if let Some(width) = tools.width {
            next.apply(Action::resize_column(PanelId::Tools, width), false, permissions).ok()?;
        }
    }
    if let Some(rect) = toolbar {
        next.set_visible(PanelId::Toolbar, true, None, false, permissions).ok()?;
        let room = tools.map_or(0.0, |tools| tools.width.unwrap_or(TOOLS_WIDTH));
        let at = rect.translate(egui::vec2(-room.min(rect.min.x), 0.0));
        next.apply(Action::move_floating(PanelId::Toolbar, at), false, permissions).ok()?;
    }
    Some(next)
}

/// The panel in front of the navigation pane, also while it is closed: the one it opens with.
pub(crate) fn front_of(workspace: &Workspace<PanelId>) -> Option<RightPanel> {
    let columns = [DockEdge::Start, DockEdge::End].into_iter().flat_map(|edge| dock_columns(workspace, edge));
    let mut groups = columns.flat_map(|column| &column.groups);
    let group = groups.find(|group| group.panels.contains(&PanelId::Pages))?;
    group.panels.get(group.active).and_then(|panel| panel.side())
}

/// Where a column moved to the `edge` dock goes: a dock holding columns takes it as a new column of its own (a new
/// dock is refused there), inward of the rail as in the default arrangement, else at the window edge.
fn edge_target(workspace: &Workspace<PanelId>, edge: DockEdge) -> Target<PanelId> {
    let columns = dock_columns(workspace, edge);
    if columns.iter().any(|column| column.panels().any(|p| *p == PanelId::Toolbar)) {
        return Target::at(PanelId::Toolbar, DockPlacement::column(true));
    }
    match columns.first().and_then(|column| column.panels().next()) {
        Some(outer) => Target::at(*outer, DockPlacement::column(false)),
        None => Target::new_dock(edge),
    }
}

fn edge_name(edge: Option<DockEdge>) -> &'static str {
    if edge == Some(DockEdge::End) { "right" } else { "left" }
}

/// The side panel that is open, if any: the front tab of the side panels' expanded column. Collapsed to its icons,
/// the column shows none.
fn open_side(workspace: &Workspace<PanelId>) -> Option<PanelId> {
    SIDE.into_iter().find(|panel| workspace.layout().panel_state(panel) == PanelState::Front)
}

/// The label of a side panel, which its icon in the collapsed column and its tab share: production's rail button name.
fn side_label(panel: RightPanel) -> String {
    let title = match panel {
        RightPanel::Comments => "Comments",
        RightPanel::Bookmarks => "Bookmarks",
        RightPanel::Pages => "Page thumbnails",
        RightPanel::Fields => "Form fields",
        RightPanel::Layers => "Layers",
        RightPanel::Attachments => "Attachments",
        RightPanel::Signatures => "Signatures",
        RightPanel::Accessibility => "Accessibility Checker",
        RightPanel::Tags => "Tags",
        RightPanel::Search => "Search",
        RightPanel::Compare => "Compare",
    };
    crate::i18n::t(title).to_owned()
}

/// The icon of a side panel in the switch of the navigation pane.
fn side_icon(panel: RightPanel) -> &'static str {
    match panel {
        RightPanel::Comments => "fluent-comment-multiple",
        RightPanel::Bookmarks => "fluent-bookmark",
        RightPanel::Pages => "fluent-document-copy",
        RightPanel::Fields => "fluent-form",
        RightPanel::Layers => "fluent-layer-diagonal",
        RightPanel::Attachments => "fluent-attach",
        RightPanel::Signatures => "fluent-signature",
        RightPanel::Accessibility => "fluent-accessibility-checkmark",
        RightPanel::Tags => "fluent-text-bullet-list",
        RightPanel::Search => "fluent-search",
        RightPanel::Compare => "fluent-split-vertical",
    }
}

/// What the dock reads of the panels: the app state their specs show, read from the app before each pass
/// ([`DockSpecs::of`]) and written to the app's [`Tracked`] only when it changed, so an idle pass reads no spec.
#[derive(Clone, Debug, Default, PartialEq, PlainData)]
pub(crate) struct DockSpecs {
    /// The side panels' labels, in [`SIDE`]'s order.
    side_labels: Vec<String>,
    /// The Comments panel's comment count, with a document open.
    comments: Option<usize>,
    /// The Comments panel's reply count caption, when the document has replies.
    replies: Option<String>,
    /// The Tools panel's heading: the tool's name, All tools or Calculation order.
    tools_title: String,
    /// Whether the Tools panel shows its footer bar.
    tools_footer: bool,
    /// The toolbar's title.
    toolbar_title: String,
    /// The number of cells of the toolbar's rail.
    toolbar_cells: usize,
    /// Maximum body height for a toolbar docked across the page. The dock adds its strip allowance.
    toolbar_body_height: Option<f32>,
    /// The page area's title.
    document_title: String,
}

impl DockSpecs {
    /// The specs' inputs as `app` stands.
    fn of(app: &HaloPdfApp) -> Self {
        let info = app.active_ids().and_then(|(_, id)| app.session.get(id)).map(|doc| &doc.info);
        let replies = info.map(crate::comments_panel::reply_count).filter(|replies| *replies > 0);
        let calc_order = app.left == LeftPanel::CalculationOrder;
        let tools_title = if calc_order {
            crate::i18n::t("Calculation order")
        } else {
            // The panel is headed by what it shows: the tool's name, or All tools (production's heading).
            match app.left {
                LeftPanel::Tool(id) => super::catalog::group(id).map_or_else(|| crate::i18n::t("All tools"), |g| crate::i18n::t(g.label)),
                _ => crate::i18n::t("All tools"),
            }
        };
        DockSpecs {
            side_labels: SIDE.into_iter().filter_map(PanelId::side).map(side_label).collect(),
            comments: info.map(crate::comments_panel::count),
            replies: replies.map(|replies| crate::i18n::trn(crate::i18n::current(), replies as u64, "{n} reply", "{n} replies")),
            tools_title: tools_title.to_owned(),
            tools_footer: !calc_order && super::tools::has_footer(app),
            toolbar_title: tl!("Toolbar").to_string(),
            toolbar_cells: crate::hotbar::rail_cells(app),
            toolbar_body_height: None,
            document_title: crate::i18n::t("Document").to_owned(),
        }
    }
}

impl PanelSpecs<PanelId> for DockSpecs {
    fn spec(&self, panel: &PanelId) -> PanelSpec {
        let command = CommandRef::with_params("view.panel", json!({ "panel": panel.name() }));
        match panel {
            PanelId::Toolbar => {
                let spec = crate::hotbar::panel_spec(&self.toolbar_title, self.toolbar_cells);
                match self.toolbar_body_height {
                    Some(height) => spec.limits(SizeLimits::at_most(egui::vec2(SizeLimits::BOUND, height))),
                    None => spec,
                }
            }
            PanelId::Document => PanelSpec::new(self.document_title.clone()).canvas(),
            PanelId::Tools => {
                let spec = PanelSpec::new(self.tools_title.clone()).command(command).limits(SizeLimits::at_least(egui::vec2(PANE_LEAST, 0.0)));
                if self.tools_footer { spec.footer() } else { spec }
            }
            side => {
                let label = SIDE.iter().position(|p| p == side).and_then(|i| self.side_labels.get(i)).cloned().unwrap_or_default();
                let icon = side.side().map_or("", side_icon);
                let mut spec = PanelSpec::new(label).icon(IconSpec::svg(IconId::new(icon))).command(command);
                spec = spec.limits(SizeLimits::at_least(egui::vec2(PANE_LEAST, 0.0)));
                if *side == PanelId::Comments {
                    if let Some(count) = self.comments {
                        spec = spec.count(count);
                    }
                    if let Some(replies) = &self.replies {
                        spec = spec.caption(replies.clone());
                    }
                }
                spec
            }
        }
    }

    fn permissions(&self, panel: &PanelId) -> Permissions {
        permissions(panel)
    }
}

/// Reads the specs' inputs from the app, moving the specs' revision only when one changed.
fn refresh_specs(app: &mut HaloPdfApp, ui: &Ui) {
    let mut specs = DockSpecs::of(app);
    let layout = app.dock.layout();
    if let Some(PanelPlace::Node(path)) = layout.place(&PanelId::Toolbar)
        && let Some((_, parent)) = path.split_last()
        && let Some(Node::Split { axis: Axis::Y, .. }) = layout.root.as_ref().and_then(|root| node_at(root, parent))
    {
        // A top/bottom edge drop starts with a quarter of the page. Cap that frame at the
        // height of the wrapped tools, footer and grip, including for already saved layouts.
        let width = app.hotbar.layout_width.unwrap_or(ui.available_width()).max(1.0);
        let sizes = DockSizes::of_scope(ui);
        let measured = crate::hotbar::measure_rail(app, ui, width);
        specs.toolbar_body_height = Some((measured + sizes.grip - sizes.strip).max(0.0));
    }
    if *app.dock_specs != specs {
        *app.dock_specs = specs;
    }
}

/// The dock's panels over the app in one pass.
struct Panels<'a> {
    app: &'a mut HaloPdfApp,
}

impl DockPanels<PanelId> for Panels<'_> {
    fn footer(&mut self, panel: &PanelId, ui: &mut Ui, _cx: &mut BodyCx<'_>) {
        if *panel == PanelId::Tools {
            super::tools::footer(self.app, ui);
        }
    }

    fn rail_footer(&mut self, _: &PanelId, ui: &mut Ui, _: &mut BodyCx<'_>) {
        crate::chrome::view_rail::show(self.app, ui);
    }

    fn body(&mut self, panel: &PanelId, ui: &mut Ui, cx: &mut BodyCx<'_>) {
        match panel {
            PanelId::Tools => crate::panels::left_panel(self.app, ui),
            // The rail and the page area are their groups' `group_view`.
            PanelId::Toolbar | PanelId::Document => {}
            side => {
                if let Some(side) = side.side() {
                    navigation::switch(self.app, ui, side);
                    super::right::panel_body(self.app, ui, cx, side);
                }
            }
        }
    }

    fn group_view(&mut self, panels: &[PanelId], _active: usize, ui: &mut Ui, at: GroupAt, _cx: &mut BodyCx<'_>) -> Option<f32> {
        match at {
            GroupAt::Measure(width) if panels.contains(&PanelId::Toolbar) => Some(crate::hotbar::measure_rail(self.app, ui, width)),
            GroupAt::Show(rect) if panels.contains(&PanelId::Toolbar) => {
                if self.app.hotbar.layout_width != Some(rect.width()) {
                    self.app.hotbar.layout_width = Some(rect.width());
                    ui.ctx().request_repaint();
                }
                crate::hotbar::show_rail(self.app, ui);
                Some(rect.height())
            }
            GroupAt::Show(rect) if panels.contains(&PanelId::Document) => {
                document_view(self.app, ui, rect);
                Some(rect.height())
            }
            _ => None,
        }
    }

    /// The way back before the Tools pane's title: from Calculation order to Prepare a form, and from a tool to the list
    /// of tools it was opened from.
    fn group_lead(&mut self, panels: &[PanelId], active: usize) -> Option<HeaderLead> {
        if panels.get(active) != Some(&PanelId::Tools) {
            return None;
        }
        let app = &*self.app;
        // A tool opened from All tools returns to its list; workspace tabs keep their own panels.
        let from_list =
            (app.left == LeftPanel::Tool("edit") && app.mode != Mode::Edit) || (app.mode == Mode::AllTools && matches!(app.left, LeftPanel::Tool(_)));
        let back = if app.left == LeftPanel::CalculationOrder {
            crate::calc_order_ui::BACK
        } else if crate::organize_panel::showing(app) || from_list {
            "tools.all"
        } else {
            return None;
        };
        Some(HeaderLead::new(IconId::new("chevron_left"), back, crate::commands::control_label(back)))
    }

    fn group_header(&mut self, panels: &[PanelId], active: usize, ui: &mut Ui, _cx: &mut BodyCx<'_>) {
        match panels.get(active) {
            Some(PanelId::Tools) if self.app.left == LeftPanel::AllTools && !crate::organize_panel::showing(self.app) => {
                IconButton::command(IconSpec::svg(IconId::new("maximize_2")), CommandRef::new("tools.expand"))
                    .glyphs(GlyphRole::ToolRail)
                    .label(crate::commands::control_label("tools.expand"))
                    .show(ui);
            }
            Some(PanelId::Bookmarks) => super::bookmarks::header(self.app, ui),
            Some(PanelId::Comments) => {
                let Some((index, id)) = self.app.active_ids() else { return };
                let Some(doc) = self.app.session.get(id) else { return };
                crate::comments_panel::header(ui, doc, &mut self.app.views[index], &self.app.comment_prefs);
            }
            _ => {}
        }
    }

    fn menu_items(&mut self, panel: &PanelId, ui: &mut Ui) {
        if *panel == PanelId::Comments {
            self.comments_rows(ui);
        }
    }

    fn panel_rows(&mut self, panel: &PanelId) -> Vec<PanelRow> {
        match panel {
            PanelId::Pages => super::pages::tools_menu(&*self.app),
            PanelId::Layers => super::layers::menu_rows(&*self.app),
            PanelId::Bookmarks => super::bookmarks::options_menu(&*self.app),
            _ => Vec::new(),
        }
    }
}

impl Panels<'_> {
    fn comments_rows(&mut self, ui: &mut Ui) {
        let Some((index, id)) = self.app.active_ids() else { return };
        let enabled: Vec<&str> = ["comment.hide_all", "comment.summarize", "comment.export", "comment.import", "comment.flatten"]
            .into_iter()
            .filter(|id| halopdf_engine::commands::command(id).is_some_and(|spec| self.app.command_enabled(spec)))
            .collect();
        let command = {
            let Some(doc) = self.app.session.get(id) else { return };
            crate::comments_panel::menu_items(ui, doc, &mut self.app.views[index], &self.app.comment_prefs, |id| enabled.contains(&id))
        };
        if let Some(command) = command {
            self.app.run_command(&ui.ctx().clone(), command);
        }
    }
}

/// The document panel's view in `rect`: the active document alone on black in full screen, the OCR Verify screen
/// (its four panes under the window's tabs, menus and toolbar, which stay, #6485), the expanded All tools view, or
/// the page area.
fn document_view(app: &mut HaloPdfApp, ui: &mut Ui, rect: egui::Rect) {
    app.settle_document_view();
    if app.full_screen_document() {
        ui.painter().rect_filled(rect, 0.0, egui::Color32::BLACK);
        if let Some(i) = app.active {
            match crate::compare_ui::side_by_side(app, i) {
                Some((old, new)) => crate::compare_ui::compare_area(app, old, new, ui),
                None => crate::canvas::document_area(app, i, ui),
            }
        }
    } else if app.ocr_verify.open {
        crate::ocr_verify::show(app, ui);
    } else if app.mode == Mode::AllTools && app.all_tools_full && !app.hidden_interface().window_ui {
        crate::all_tools_ui::show(app, ui);
    } else {
        crate::panes::page_area(app, ui);
    }
}

/// Draws the dock. Call after the top bars and before the central panel.
///
/// The area gets the app's workspace `Arc` and reports every change of the pass; they are applied to `app.dock` here,
/// the area's own actions first, then the ones the bodies requested. A pass applies only what it reported.
pub fn dock(app: &mut HaloPdfApp, ui: &mut Ui) {
    let active = app.active.is_some();
    let read = app.mode == Mode::Read;
    // The expanded All tools view covers the panels.
    let expanded = app.mode == Mode::AllTools && app.all_tools_full;
    // Full screen shows the document alone, and a document can hide the toolbars, the menu and the panels around it
    // in its tab (ISO 32000-2 Table 147); the tab strip stays, and F8 brings the rest back (`viewer_prefs`).
    let bare = app.full_screen_document() || app.hidden_interface().window_ui;
    let organizing = app.active_ids().and_then(|(index, _)| app.views.get(index)).is_some_and(|view| view.organize);
    let toolbar = active && !app.hotbar_hidden() && !organizing && !expanded;
    keep_toolbar_in_the_margin(app);
    fit_tools_to_window(app, ui);
    refresh_specs(app, ui);
    let workspace = Arc::clone(&app.dock);
    let inset = app.notice_inset;
    // The specs leave the app while its panels borrow it, and come back with their revision.
    // Home and Combine have no side panel and no toolbar, and Read mode hides the tools and the quick toolbar, not the
    // navigation panels. A document that hides the window controls keeps the quick toolbar on its pages; full screen
    // hides it (`hotbar_hidden`), and so does the expanded All tools view, which takes the pages' place.
    // Side panels show only while explicitly open (Word / Preview style), never as a permanent collapsed icon rail.
    let shown = |panel: &PanelId| match panel {
        PanelId::Document => true,
        PanelId::Toolbar => toolbar,
        _ if bare => false,
        PanelId::Tools => !read && !expanded,
        _ => active && !expanded && workspace.layout().panel_state(panel) == PanelState::Front,
    };
    // The panels shown, as the set the dock keeps; its revision moves only when the set changes.
    let keep: BTreeSet<PanelKey> =
        [PanelId::Tools, PanelId::Toolbar, PanelId::Document].iter().chain(SIDE.iter()).filter(|panel| shown(panel)).map(PanelKey::of).collect();
    if *app.dock_shown != keep {
        *app.dock_shown = keep;
    }
    let shown = std::mem::take(&mut app.dock_shown);
    let specs = std::mem::take(&mut app.dock_specs);
    let mut panels = Panels { app: &mut *app };
    // Each open pane is one title row over its content, as a task pane of Word: no bar over its column and no icon rail
    // beside it. A collapsed column shows nothing here (`shown`), so the menus offer no collapse: Close does the same.
    let config = DockConfig::default()
        .native_windows(false)
        .iconic_mode(IconicMode::Flyouts)
        .column_bars(false)
        .collapse_items(false)
        .titled_headers(true)
        .tab_close_buttons(true)
        .floating_grip(true)
        .floating_rounded_body(true);
    // The gaps the panes keep beside the page area belong to the canvas around the pages, so one edge parts a pane from it.
    if active {
        let [r, g, b, _] = Env::of(ui).tokens.color.surface.canvas.0;
        ui.painter().rect_filled(ui.max_rect(), 0.0, egui::Color32::from_rgb(r, g, b));
    }
    let area = DockArea::new(tl!("Dock"), Bind::given(workspace), &specs, &mut panels, config).hide(HidePanels::Except(&shown)).top_inset(inset);
    let output = area.show(ui);
    app.dock_specs = specs;
    app.dock_shown = shown;
    let before = right_of(&app.dock);
    let actions: Vec<_> = output.actions.into_iter().chain(output.requested).filter_map(keep_rail_icons).collect();
    if !actions.is_empty() {
        let dock = Arc::make_mut(&mut app.dock);
        for action in actions {
            // The area drops what the workspace refuses; one refused here is stale, not the user's mistake.
            drop(dock.apply(action, false, permissions));
        }
    }
    let after = right_of(&app.dock);
    if after != before {
        app.right_panel_chosen(before, after);
    }
    if let Some(panel) = open_side(&app.dock).and_then(PanelId::side) {
        app.last_right = panel;
    }
}

/// A side panel's close collapses the rail to its icons instead of taking panels out of the layout, which would drop
/// their rail icons and leave no way back to them; Close Others in the rail's group closes nothing.
fn keep_rail_icons(action: Action<PanelId>) -> Option<Action<PanelId>> {
    match action {
        Action::Close { panel, .. } | Action::CloseGroup { panel, .. } if SIDE.contains(&panel) => Some(Action::set_iconic(panel, true)),
        Action::CloseOthers { panel, .. } if SIDE.contains(&panel) => None,
        action => Some(action),
    }
}

/// Where each panel is and how wide, as the panel option reports it.
pub fn state(app: &HaloPdfApp) -> Value {
    let side = open_side(&app.dock);
    json!({
        "tools_side": edge_name(edge_of(&app.dock, PanelId::Tools)),
        "tools_open": app.dock.layout().contains(&PanelId::Tools),
        "rail_side": edge_name(Some(rail_edge(app.rail_side))),
        "side_open": side.is_some(),
        "side_panel": side.and_then(PanelId::side).map(|r| format!("{r:?}")),
    })
}

/// The reply when the dock does not allow a change to a panel.
fn refused() -> String {
    crate::i18n::t("The dock does not allow that change to this panel").to_owned()
}

/// Opens or closes `panel` in the workspace, the one write path for panel visibility.
fn show_panel(app: &mut HaloPdfApp, panel: PanelId, visible: bool) -> Result<(), String> {
    set_shown(Arc::make_mut(&mut app.dock), panel, visible).map_err(|_| refused())
}

/// Shows or hides `panel` in `workspace`. A side panel stays in the layout as an icon of its column: showing it
/// expands the column with it in front, hiding it collapses the column to its icons. One closed from its tab comes
/// back to its recorded place first.
fn set_shown(workspace: &mut Workspace<PanelId>, panel: PanelId, visible: bool) -> Result<(), DockError> {
    let fallback = (panel != PanelId::Toolbar && workspace.layout().contains(&PanelId::Toolbar)).then_some(PanelId::Toolbar);
    if panel.side().is_none() {
        return workspace.set_visible(panel, visible, fallback, false, permissions);
    }
    if visible {
        workspace.set_visible(panel, true, fallback, false, permissions)?;
        return workspace.apply(Action::set_iconic(panel, false), false, permissions).map(drop);
    }
    if workspace.layout().panel_state(&panel) != PanelState::Front {
        return Ok(());
    }
    workspace.apply(Action::set_iconic(panel, true), false, permissions).map(drop)
}

/// The side panel `workspace` has open, `None` when every side panel is closed.
pub(crate) fn right_of(workspace: &Workspace<PanelId>) -> Option<RightPanel> {
    open_side(workspace).and_then(PanelId::side)
}

/// Opens or closes `panel`, telling the user when the dock refuses.
pub(crate) fn set_panel_visible(app: &mut HaloPdfApp, panel: PanelId, visible: bool) {
    if let Err(error) = show_panel(app, panel, visible) {
        app.notify(error);
    }
}

/// Whether the left panel `panel` is the one the tool panels show and the dock has them open.
pub(crate) fn panel_visible(app: &HaloPdfApp, panel: LeftPanel) -> bool {
    app.left == panel && app.dock.layout().contains(&PanelId::Tools)
}

/// Moves the column holding `panel` to the `edge` dock.
fn move_to_edge(app: &mut HaloPdfApp, panel: PanelId, edge: DockEdge) -> Result<(), String> {
    if !app.dock.layout().contains(&panel) {
        return Err(format!("open the {} panel first", panel.name()));
    }
    if edge_of(&app.dock, panel) == Some(edge) {
        return Ok(());
    }
    let to = if SIDE.contains(&panel) && edge_of(&app.dock, PanelId::Toolbar) == Some(edge) {
        Target::at(PanelId::Toolbar, DockPlacement::column(false))
    } else {
        edge_target(&app.dock, edge)
    };
    Arc::make_mut(&mut app.dock).apply(Action::move_column(panel, to), false, permissions).map(drop).map_err(|_| refused())
}

/// Puts the rail, and the side panels that share its edge, on `side`.
pub(crate) fn set_rail_side(app: &mut HaloPdfApp, side: DockSide) -> Result<(), String> {
    let edge = rail_edge(side);
    for panel in [PanelId::Toolbar].into_iter().chain(SIDE) {
        if app.dock.layout().contains(&panel) {
            move_to_edge(app, panel, edge)?;
        }
    }
    app.rail_side = side;
    Ok(())
}

/// Whether the tools panel is docked at the end edge, or would open there.
pub(crate) fn tools_on_right(app: &HaloPdfApp) -> bool {
    if app.dock.layout().contains(&PanelId::Tools) {
        return edge_of(&app.dock, PanelId::Tools) == Some(DockEdge::End);
    }
    let mut opened = Workspace::clone(&app.dock);
    opened.set_visible(PanelId::Tools, true, None, false, permissions).is_ok() && edge_of(&opened, PanelId::Tools) == Some(DockEdge::End)
}

/// Docks the tools panel at the end (`on_right`) or the start edge. A closed one stays closed, and opens there.
pub(crate) fn set_tools_on_right(app: &mut HaloPdfApp, on_right: bool) -> Result<(), String> {
    if tools_on_right(app) == on_right {
        return Ok(());
    }
    let open = app.dock.layout().contains(&PanelId::Tools);
    show_panel(app, PanelId::Tools, true)?;
    let moved = move_to_edge(app, PanelId::Tools, if on_right { DockEdge::End } else { DockEdge::Start });
    show_panel(app, PanelId::Tools, open)?;
    moved
}

fn edge_param(value: &str, key: &str) -> Result<DockEdge, String> {
    match value {
        "left" => Ok(DockEdge::Start),
        "right" => Ok(DockEdge::End),
        _ => Err(format!("{key} must be left or right")),
    }
}

/// The `panel` option's request (`{panel, open?, edge?}` or `{rail_side}`) and the `ui.dock.reset` command (`reset`).
///
/// A request is checked whole before anything changes. Panel sizes are not parameters: they are the dock's, set by
/// dragging a divider.
pub fn command(app: &mut HaloPdfApp, reset: bool, params: &Value) -> Result<Value, String> {
    if reset {
        Arc::make_mut(&mut app.dock).replace(default_workspace(app.rail_side));
        return Ok(json!({ "side_panels": state(app) }));
    }
    if params.get("width").is_some_and(|width| !width.is_null()) {
        return Err("panel sizes are set by dragging a divider".into());
    }
    let rail = match params.get("rail_side") {
        None | Some(Value::Null) => None,
        Some(Value::String(side)) if side == "toggle" => {
            Some(if rail_edge(app.rail_side) == DockEdge::Start { DockSide::End } else { DockSide::Start })
        }
        Some(value) => {
            let edge = edge_param(value.as_str().unwrap_or_default(), "rail_side")?;
            Some(if edge == DockEdge::Start { DockSide::Start } else { DockSide::End })
        }
    };
    let panel = match params.get("panel") {
        None | Some(Value::Null) if rail.is_some() => None,
        value => {
            let name = value.and_then(Value::as_str).ok_or("panel must be \"tools\", \"toolbar\", \"side\" or a side panel's name")?;
            Some(if name == "side" {
                PanelId::from(app.last_right)
            } else {
                PanelId::parse(name).ok_or("panel must be \"tools\", \"toolbar\", \"side\" or a side panel's name")?
            })
        }
    };
    let open = match params.get("open") {
        None | Some(Value::Null) => None,
        Some(value) => Some(value.as_bool().ok_or("open must be a boolean")?),
    };
    let edge = match params.get("edge") {
        None | Some(Value::Null) => None,
        Some(value) => Some(edge_param(value.as_str().unwrap_or_default(), "edge")?),
    };
    if let Some(panel) = panel {
        if let Some(open) = open {
            show_panel(app, panel, open)?;
        }
        if let Some(edge) = edge {
            move_to_edge(app, panel, edge)?;
        }
    }
    if let Some(side) = rail {
        set_rail_side(app, side)?;
    }
    Ok(json!({ "side_panels": state(app) }))
}

/// What [`migrate`] read from settings written before the dock.
pub(crate) struct Migrated {
    /// The arrangement the old layout stood for.
    pub workspace: Workspace<PanelId>,
    /// The side the old rail was on.
    pub rail_side: DockSide,
}

/// The old layout's facts, from either old format.
struct Old {
    tools_right: bool,
    rail: DockSide,
    tools_open: bool,
    tools_width: Option<f64>,
    side_open: bool,
    side_width: Option<f64>,
}

/// Where the old docking tree held a panel.
struct Found {
    /// The panel's group held only it: a tab group or stack of its own.
    alone: bool,
    /// The innermost split around the panel's own group.
    split: Option<Split>,
}

struct Split {
    horizontal: bool,
    /// The panel is in the split's second (right or bottom) child.
    second: bool,
    /// The split's fixed size, when it is the panel's side.
    size: Option<f64>,
}

/// The pixel size of `size` (`{"FixedFirst": w}` or `{"FixedSecond": w}`) when it fixes the side
/// the panel is on.
fn fixed_size(size: Option<&Value>, second: bool) -> Option<f64> {
    let key = if second { "FixedSecond" } else { "FixedFirst" };
    size?.get(key)?.as_f64()
}

fn group_ids(node: &Value) -> Option<Vec<&str>> {
    if let Some(tabs) = node.get("Tabs") {
        return Some(tabs.get("panels")?.as_array()?.iter().filter_map(Value::as_str).collect());
    }
    let entries = node.get("Stack")?.get("entries")?.as_array()?;
    Some(entries.iter().filter_map(|entry| entry.get("panel")?.as_str()).collect())
}

fn find(node: &Value, panel: &str, depth: usize) -> Option<Found> {
    if depth > MAX_DEPTH {
        return None;
    }
    if let Some(ids) = group_ids(node) {
        return ids.contains(&panel).then(|| Found { alone: ids.iter().all(|id| *id == panel), split: None });
    }
    let split = node.get("Split")?;
    for (key, second) in [("first", false), ("second", true)] {
        if let Some(mut found) = split.get(key).and_then(|child| find(child, panel, depth + 1)) {
            // A panel sharing its group was placed by its group, not by a split.
            if found.alone && found.split.is_none() {
                let horizontal = split.get("axis").and_then(Value::as_str) == Some("Horizontal");
                found.split = Some(Split { horizontal, second, size: fixed_size(split.get("size"), second) });
            }
            return Some(found);
        }
    }
    None
}

/// Whether `node`'s splits nest deeper than [`find`] walks.
fn too_deep(node: &Value, depth: usize) -> bool {
    if depth > MAX_DEPTH {
        return true;
    }
    node.get("Split").is_some_and(|split| ["first", "second"].into_iter().any(|key| split.get(key).is_some_and(|child| too_deep(child, depth + 1))))
}

/// The old layout's saved place of a closed panel: whether it was on the right and its width.
fn hidden_place<'a>(old: &'a Value, panel: &str) -> Option<&'a Value> {
    old.get("hidden")?.as_array()?.iter().find_map(|entry| {
        let pair = entry.as_array()?;
        (pair.first()?.as_str()? == panel).then(|| pair.get(1)).flatten()
    })
}

fn floating_contains(old: &Value, panel: &str) -> bool {
    old.get("layout").and_then(|l| l.get("floating")).and_then(Value::as_array).is_some_and(|groups| {
        groups.iter().any(|group| group.get("panels").and_then(Value::as_array).is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(panel))))
    })
}

/// A panel of the old layout: on the right edge, open, and its width where the layout stated it
/// in points. A floating or tabbed panel counts as on the left, as the old Tools side reading did.
fn old_panel(old: &Value, panel: &str) -> (bool, bool, Option<f64>) {
    let root = old.get("layout").and_then(|l| l.get("root"));
    if let Some(found) = root.and_then(|root| find(root, panel, 0)) {
        return match found.split {
            Some(split) if split.horizontal => (split.second, true, split.size),
            _ => (false, true, None),
        };
    }
    if floating_contains(old, panel) {
        return (false, true, None);
    }
    let Some(place) = hidden_place(old, panel) else { return (false, false, None) };
    let right = place.get("placement").and_then(|p| p.get("Split")).and_then(Value::as_str) == Some("Right");
    let left = place.get("placement").and_then(|p| p.get("Split")).and_then(Value::as_str) == Some("Left");
    let size = if right || left { fixed_size(place.get("size"), right) } else { None };
    (right, false, size)
}

/// The `side_panels` value of version 1.
fn read_side_panels(value: &Value) -> Option<Old> {
    if value.get("version").and_then(Value::as_u64) != Some(1) {
        return None;
    }
    let text = |key: &str| value.get(key).and_then(Value::as_str);
    let width = |key: &str| value.get(key).and_then(Value::as_f64);
    Some(Old {
        tools_right: text("tools_side") == Some("right"),
        rail: if text("rail_side") == Some("left") { DockSide::Start } else { DockSide::End },
        tools_open: value.get("tools_open").and_then(Value::as_bool).unwrap_or(true),
        tools_width: width("tools_width"),
        side_open: true,
        side_width: width("side_width"),
    })
}

/// The old `docking` value (halopdf-ui's `Workspace`) as plain JSON. `None` when it has no document view, which the
/// old layout always held.
fn read_docking(saved: &Value) -> Option<Old> {
    let old = saved.get("docking")?;
    let root = old.get("layout")?.get("root")?;
    // A tree deeper than the walk reads is cut off whole, not read as one that lacks its panels.
    if too_deep(root, 0) {
        return None;
    }
    find(root, "canvas", 0)?;
    let (tools_right, tools_open, tools_width) = old_panel(old, "tools");
    let (_, side_open, side_width) = old_panel(old, "inspector");
    Some(Old {
        tools_right,
        rail: DockSide::End,
        tools_open: saved.get("docking_left_open").and_then(Value::as_bool).unwrap_or(tools_open),
        tools_width,
        side_open,
        side_width,
    })
}

/// The workspace `old` stands for, with its pixel widths when `widths`.
fn build(old: &Old, right: Option<RightPanel>, widths: bool) -> Option<Workspace<PanelId>> {
    let mut workspace = default_workspace(old.rail);
    let apply = |workspace: &mut Workspace<PanelId>, action| workspace.apply(action, false, permissions).ok();
    workspace.set_visible(PanelId::Tools, true, None, false, permissions).ok()?;
    let edge = if old.tools_right { DockEdge::End } else { DockEdge::Start };
    if edge_of(&workspace, PanelId::Tools) != Some(edge) {
        let to = edge_target(&workspace, edge);
        let moved = workspace.apply(Action::move_column(PanelId::Tools, to), false, permissions);
        moved.ok()?;
    }
    let side = right.filter(|_| old.side_open).map(PanelId::from);
    if let Some(side) = side {
        set_shown(&mut workspace, side, true).ok()?;
    }
    if !old.tools_open {
        workspace.set_visible(PanelId::Tools, false, None, false, permissions).ok()?;
    }
    if widths {
        if let (true, Some(width)) = (old.tools_open, old.tools_width) {
            apply(&mut workspace, Action::resize_column(PanelId::Tools, width as f32))?;
        }
        if let (Some(side), Some(width)) = (side, old.side_width) {
            apply(&mut workspace, Action::resize_column(side, width as f32))?;
        }
    }
    Some(workspace)
}

/// Reads the layout of settings written before the dock: `side_panels`, else the older `docking`, with the side panel
/// that was open in `docking_right`. Nothing in it is an error: a malformed or unknown value gives `None`, and the
/// caller takes [`default_workspace`]. A width the dock refuses is dropped and the rest kept.
pub(crate) fn migrate(saved: &Value) -> Option<Migrated> {
    let old = match saved.get("side_panels") {
        Some(value) => read_side_panels(value)?,
        None => read_docking(saved)?,
    };
    let right = saved.get("docking_right").and_then(|v| serde_json::from_value::<Option<RightPanel>>(v.clone()).ok()).flatten();
    let workspace = build(&old, right, true).or_else(|| build(&old, right, false))?;
    Some(Migrated { workspace, rail_side: old.rail })
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    #[test]
    fn new_workspace_floats_the_toolbar() {
        for side in [DockSide::Start, DockSide::End] {
            let mut workspace = default_workspace(side);
            assert!(workspace.layout().validate().is_ok());
            assert_eq!(edge_of(&workspace, PanelId::Toolbar), None);
            assert!(!workspace.layout().contains(&PanelId::Toolbar), "Office Fluent tucks away the floating hotbar initially");
            set_shown(&mut workspace, PanelId::Toolbar, true).unwrap();
            assert!(workspace.layout().floating.iter().any(|window| window.contains(&PanelId::Toolbar)));
        }
    }

    fn tabs(panels: &[&str]) -> Value {
        json!({"Tabs": {"panels": panels, "active": 0}})
    }

    fn split(size: Value, first: Value, second: Value) -> Value {
        json!({"Split": {"axis": "Horizontal", "size": size, "first": first, "second": second}})
    }

    fn workspace(root: Value, floating: Value, hidden: Value) -> Value {
        json!({"docking": {"layout": {"root": root, "floating": floating}, "hidden": hidden}})
    }

    fn with_side(mut saved: Value, panel: &str) -> Value {
        saved["docking_right"] = json!(panel);
        saved
    }

    /// An old layout migrates to the panels' edges and open state, whatever the old widths were.
    #[test]
    fn an_old_saved_layout_migrates_to_the_dock_workspace() {
        let hidden_place = |side: &str, size: f64| json!({"floating": null, "anchor": "canvas", "placement": {"Split": side}, "size": {"FixedSecond": size}, "stack": null, "sibling": ["canvas"]});
        // (case, saved, Tools open, Tools edge, side panel open)
        let cases = [
            (
                "docked default",
                with_side(
                    workspace(
                        split(
                            json!({"FixedFirst": 300.0}),
                            tabs(&["tools"]),
                            split(json!({"FixedSecond": 400.0}), tabs(&["canvas"]), tabs(&["inspector"])),
                        ),
                        json!([]),
                        json!([]),
                    ),
                    "Bookmarks",
                ),
                true,
                DockEdge::Start,
                true,
            ),
            (
                "tools on the right",
                workspace(
                    split(
                        json!({"FixedSecond": 330.0}),
                        tabs(&["canvas"]),
                        split(json!({"FixedSecond": 290.0}), tabs(&["inspector"]), tabs(&["tools"])),
                    ),
                    json!([]),
                    json!([]),
                ),
                true,
                DockEdge::End,
                false,
            ),
            (
                "floated tools",
                workspace(
                    split(json!({"FixedSecond": 360.0}), tabs(&["canvas"]), tabs(&["inspector"])),
                    json!([{"panels": ["tools"], "active": 0, "rect": [10.0, 20.0, 300.0, 400.0]}]),
                    json!([]),
                ),
                true,
                DockEdge::Start,
                false,
            ),
            (
                "tools tabbed with the inspector",
                with_side(
                    workspace(split(json!({"FixedSecond": 350.0}), tabs(&["canvas"]), tabs(&["inspector", "tools"])), json!([]), json!([])),
                    "Pages",
                ),
                true,
                DockEdge::Start,
                true,
            ),
            (
                "hidden inspector and tools",
                with_side(
                    workspace(
                        tabs(&["canvas"]),
                        json!([]),
                        json!([["inspector", hidden_place("Right", 380.0)], ["tools", hidden_place("Right", 300.0)]]),
                    ),
                    "Bookmarks",
                ),
                false,
                DockEdge::End,
                false,
            ),
            (
                "version 1 value",
                with_side(
                    json!({"side_panels": {"version": 1, "tools_side": "right", "tools_open": true, "tools_width": 300.0, "side_width": 400.0}}),
                    "Pages",
                ),
                true,
                DockEdge::End,
                true,
            ),
        ];
        for (name, saved, tools_open, edge, side_open) in cases {
            let migrated = migrate(&saved).unwrap_or_else(|| panic!("{name}: not migrated"));
            assert_eq!(migrated.workspace.layout().contains(&PanelId::Tools), tools_open, "{name}: Tools open");
            if tools_open {
                assert_eq!(edge_of(&migrated.workspace, PanelId::Tools), Some(edge), "{name}: Tools edge");
            }
            assert_eq!(open_side(&migrated.workspace).is_some(), side_open, "{name}: side panel open");
            assert_eq!(migrated.rail_side, DockSide::End, "{name}: rail side");
        }
        let left = migrate(&json!({"side_panels": {"version": 1, "rail_side": "left"}})).expect("migrates");
        assert_eq!(left.rail_side, DockSide::Start);
    }

    #[test]
    fn malformed_values_give_the_default_workspace() {
        let default = default_workspace(DockSide::End);
        let take = |saved: &Value| migrate(saved).map_or_else(|| default.clone(), |m| m.workspace);
        for saved in [
            json!({"docking": "not a layout"}),
            json!({"docking": {"layout": [1, 2]}}),
            json!({"docking": {"layout": {"root": {"Split": {"axis": 3, "size": {"FixedFirst": "wide"}, "first": null}}}}}),
            json!({"side_panels": {"version": 2, "tools_side": "right"}}),
            json!({"side_panels": "right"}),
        ] {
            assert_eq!(take(&saved), default, "{saved}");
        }
        // Deep trees are cut off rather than walked.
        let mut deep = tabs(&["tools"]);
        for _ in 0..200 {
            deep = split(json!({"Ratio": 0.5}), tabs(&["canvas"]), deep);
        }
        assert_eq!(take(&workspace(deep, json!([]), json!([]))), default);
    }

    fn harness(setup: impl FnOnce(&mut HaloPdfApp) + 'static) -> Harness<'static, HaloPdfApp> {
        let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
            crate::HaloPdfApp::install_runtime(&cc.egui_ctx);
            {
                let mut app = HaloPdfApp::for_unit_tests();
                app.set_option(&egui::Context::default(), "language", "en").unwrap();
                setup(&mut app);
                app
            }
        });
        h.run_steps(6);
        h
    }

    fn toolbar_x(h: &Harness<'static, HaloPdfApp>) -> f32 {
        h.state().dock.layout().floating.iter().find(|window| window.contains(&PanelId::Toolbar)).map_or(f32::NAN, |window| window.rect.min.x)
    }

    /// L-310: the floating quick toolbar stays in the page area's left margin: closing the Tools pane carries it to the
    /// window's start with the page area, and opening the pane puts it back beside the pane, never over the page text.
    #[test]
    fn the_toolbar_follows_the_page_areas_left_edge() {
        // With the Tools pane on the left, where it used to be.
        let on_the_left = |app: &mut HaloPdfApp| {
            set_panel_visible(app, PanelId::Toolbar, true);
            app.set_left_open(true);
            command(app, false, &json!({"panel": "tools", "edge": "left"})).unwrap();
        };
        let mut closed = harness(move |app| {
            on_the_left(app);
            app.set_left_open(false);
        });
        assert!(toolbar_x(&closed) < TOOLS_WIDTH * 0.5, "left closed: the toolbar at {}", toolbar_x(&closed));
        closed.state_mut().set_left_open(true);
        closed.run_steps(4);
        assert!(toolbar_x(&closed) > closed.state().default_tools_width, "left open again: the toolbar at {}", toolbar_x(&closed));
        let open = harness(on_the_left);
        assert!(toolbar_x(&open) > open.state().default_tools_width, "opening Tools keeps the toolbar beside the Tools pane");
        // It keeps clear of the navigation pane too, and stays where the user put it in the middle of the page.
        let mut h = harness(|app| {
            app.open_bytes(&egui::Context::default(), "doc.pdf", None, quiet_document()).unwrap();
            set_panel_visible(app, PanelId::Toolbar, true);
        });
        assert!(toolbar_x(&h) <= TOOLBAR_MARGIN);
        h.state_mut().choose_right_panel(Some(RightPanel::Pages));
        h.run_steps(4);
        assert!((toolbar_x(&h) - NAVIGATION_WIDTH - TOOLBAR_INSET).abs() < 1.0, "beside the navigation pane: {}", toolbar_x(&h));
        let rect = toolbar_rect(&h.state().dock).unwrap();
        move_toolbar(h.state_mut(), rect.translate(egui::vec2(300.0, 0.0)));
        h.state_mut().choose_right_panel(None);
        h.run_steps(4);
        assert!((toolbar_x(&h) - NAVIGATION_WIDTH - TOOLBAR_INSET - 300.0).abs() < 1.0, "where it was put: {}", toolbar_x(&h));
    }

    fn tools_x(h: &Harness<'static, HaloPdfApp>) -> f32 {
        h.get_by_label("Expand all tools").rect().center().x
    }

    /// A panel moved to the other edge is there again in a new app restored from the saved settings.
    #[test]
    fn saved_value_round_trips() {
        let default = harness(|app| app.set_left_open(true));
        assert!(tools_x(&default) > 700.0, "Tools start at the right");
        let mut moved = harness(|app| {
            app.set_left_open(true);
            command(app, false, &json!({"panel": "tools", "edge": "left"})).unwrap();
        });
        moved.run_steps(3);
        assert!(tools_x(&moved) < 700.0);
        let snapshot = moved.state().settings_snapshot();
        let restored = harness(move |app| app.apply_settings(&snapshot));
        assert!(tools_x(&restored) < 700.0);
    }

    /// The arrangement as it was saved before the navigation pane: Tools at the start, the side panels at the end.
    fn before_navigation(tools: bool, side: Option<RightPanel>) -> Workspace<PanelId> {
        let old = Old {
            tools_right: false,
            rail: DockSide::End,
            tools_open: tools,
            tools_width: Some(310.0),
            side_open: side.is_some(),
            side_width: Some(402.0),
        };
        build(&old, side, true).unwrap()
    }

    /// Settings of before the navigation pane open with it on the left, what was open open, and as wide.
    #[test]
    fn saved_side_panels_become_the_navigation_pane() {
        let width = |workspace: &Workspace<PanelId>, edge| dock_columns(workspace, edge).first().and_then(|column| column.width);
        for tools in [false, true] {
            let next = with_navigation(&before_navigation(tools, Some(RightPanel::Bookmarks))).unwrap();
            assert_eq!((edge_of(&next, PanelId::Bookmarks), open_side(&next)), (Some(DockEdge::Start), Some(PanelId::Bookmarks)));
            assert_eq!(edge_of(&next, PanelId::Tools), tools.then_some(DockEdge::End));
            assert_eq!(width(&next, DockEdge::Start), Some(402.0));
            assert_eq!(width(&next, DockEdge::End), tools.then_some(310.0));
        }
        let closed = with_navigation(&before_navigation(false, None)).unwrap();
        assert_eq!((open_side(&closed), edge_of(&closed, PanelId::Pages)), (None, Some(DockEdge::Start)));
        // One the user arranged stays: the Tools pane on the right, a panel in a window of its own.
        let mut own = before_navigation(true, None);
        let to = edge_target(&own, DockEdge::End);
        own.apply(Action::move_column(PanelId::Tools, to), false, permissions).unwrap();
        assert!(with_navigation(&own).is_none());
        assert!(with_navigation(&default_workspace(DockSide::Start)).is_none(), "it is as it is now");

        // Through the settings: read once, then kept as it is.
        let mut app = HaloPdfApp::for_unit_tests();
        let mut saved = app.settings_snapshot();
        saved.dock.dock = serde_json::to_string(&before_navigation(false, Some(RightPanel::Layers))).ok();
        (saved.dock.rail_side, saved.dock.arrangement) = (Some("End".into()), None);
        app.apply_settings(&saved);
        assert_eq!((app.rail_side, app.right(), app.last_right), (DockSide::Start, Some(RightPanel::Layers), RightPanel::Layers));
        command(&mut app, false, &json!({"rail_side": "right"})).unwrap();
        let mut again = HaloPdfApp::for_unit_tests();
        again.apply_settings(&app.settings_snapshot());
        assert_eq!((again.rail_side, edge_of(&again.dock, PanelId::Layers)), (DockSide::End, Some(DockEdge::End)), "the user's choice");
    }

    /// The pane opens with the panel it had, at its width, also after a restart.
    #[test]
    fn the_navigation_pane_opens_as_it_was_left() {
        let mut h = harness(|app| {
            app.open_bytes(&egui::Context::default(), "doc.pdf", None, FULL.to_vec()).unwrap();
        });
        h.state_mut().choose_right_panel(Some(RightPanel::Bookmarks));
        Arc::make_mut(&mut h.state_mut().dock).apply(Action::resize_column(PanelId::Bookmarks, 350.0), false, permissions).unwrap();
        h.state_mut().choose_right_panel(None);
        h.run_steps(2);
        let mut again = HaloPdfApp::for_unit_tests();
        again.apply_settings(&h.state().settings_snapshot());
        assert_eq!(again.right(), None);
        again.toggle_side_panel();
        assert_eq!(again.right(), Some(RightPanel::Bookmarks));
        assert_eq!(dock_columns(&again.dock, DockEdge::Start).first().and_then(|column| column.width), Some(350.0));
    }

    /// A side panel closed from its tab, its group's menu or Close Others keeps every rail icon to reopen it by.
    #[test]
    fn closing_a_side_panel_keeps_the_rail_icons() {
        for close in [Action::close(PanelId::Bookmarks), Action::close_group(PanelId::Bookmarks), Action::close_others(PanelId::Bookmarks)] {
            let mut workspace = default_workspace(DockSide::End);
            set_shown(&mut workspace, PanelId::Bookmarks, true).unwrap();
            if let Some(action) = keep_rail_icons(close.clone()) {
                workspace.apply(action, false, permissions).unwrap();
            }
            assert!(SIDE.iter().all(|panel| workspace.layout().contains(panel)), "{close:?} dropped a rail icon");
        }
    }

    /// The navigation pane is hidden while it is closed, with no icons left of it. The status bar opens it, its switch goes from
    /// panel to panel, the rest of them in a menu, and only one shows.
    #[test]
    fn the_navigation_pane_switches_between_its_panels() {
        use egui::accesskit::Role;
        let mut h = harness(|app| {
            app.open_bytes(&egui::Context::default(), "doc.pdf", None, quiet_document()).unwrap();
        });
        let shown = |h: &Harness<'static, HaloPdfApp>| -> Vec<PanelId> {
            SIDE.into_iter().filter(|panel| h.state().dock_shown.contains(&PanelKey::of(panel))).collect()
        };
        assert_eq!((open_side(&h.state().dock), shown(&h)), (None, Vec::new()));
        h.get_by_role_and_label(Role::Button, "Navigation pane").click();
        h.run_steps(4);
        assert_eq!(shown(&h), [PanelId::Pages], "it starts with the thumbnails");
        for (name, panel) in [("Bookmarks", PanelId::Bookmarks), ("Comments", PanelId::Comments), ("Page thumbnails", PanelId::Pages)] {
            h.get_by_role_and_label(Role::Button, name).click();
            h.run_steps(4);
            assert_eq!(shown(&h), [panel]);
            // The one in front stays when it is pressed again.
            h.get_by_role_and_label(Role::Button, name).click();
            h.run_steps(4);
            assert_eq!(shown(&h), [panel]);
        }
        h.get_by_role_and_label(Role::Button, "More panes").click();
        h.run_steps(4);
        for (_, _, title) in PANES.iter().filter(|(by, name, _)| *by == "panel" && !["pages", "bookmarks", "comments", "search"].contains(name)) {
            assert!(menu_row(&h, title), "{title} is in the menu");
        }
        h.get_by_role_and_label(Role::MenuItem, "Layers").click();
        h.run_steps(4);
        assert_eq!(shown(&h), [PanelId::Layers]);
        assert_eq!(edge_of(&h.state().dock, PanelId::Layers), Some(DockEdge::Start), "on the left");
        // The search starts with its field in hand.
        let searches = h.query_all_by_role_and_label(Role::Button, "Search").last().unwrap();
        searches.click();
        h.run_steps(4);
        assert_eq!(shown(&h), [PanelId::Search]);
        let field = h.query_all_by_role(Role::SearchInput).chain(h.query_all_by_role(Role::TextInput)).find(|field| field.is_focused());
        assert!(field.is_some_and(|field| field.rect().right() < NAVIGATION_WIDTH), "the pane's field has the keyboard");
        h.get_by_role_and_label(Role::Button, "Navigation pane").click();
        h.run_steps(4);
        assert_eq!((open_side(&h.state().dock), shown(&h)), (None, Vec::new()), "closed it leaves nothing");
    }

    /// A page with a bookmark, a comment, a layer, an attachment and a field, so every pane has content.
    const FULL: &[u8] = b"%PDF-1.7\n1 0 obj << /Type /Catalog /Pages 2 0 R /Outlines 4 0 R /OCProperties << /OCGs [6 0 R] /D << /ON [6 0 R] /Order [6 0 R] >> >> /Names << /EmbeddedFiles << /Names [(a) 7 0 R] >> >> /AcroForm << /Fields [9 0 R] >> >> endobj\n2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 400] /Annots [9 0 R 10 0 R] >> endobj\n4 0 obj << /Type /Outlines /First 5 0 R /Last 5 0 R /Count 1 >> endobj\n5 0 obj << /Title (Introduction) /Parent 4 0 R /Dest [3 0 R /Fit] >> endobj\n6 0 obj << /Type /OCG /Name (Draft) >> endobj\n7 0 obj << /Type /Filespec /F (notes.txt) /UF (notes.txt) /EF << /F 8 0 R >> >> endobj\n8 0 obj << /Type /EmbeddedFile /Length 5 >>\nstream\nhello\nendstream endobj\n9 0 obj << /Type /Annot /Subtype /Widget /FT /Tx /T (Name) /Rect [72 300 200 320] /P 3 0 R /F 4 >> endobj\n10 0 obj << /Type /Annot /Subtype /Text /Rect [200 350 220 370] /P 3 0 R /T (Reviewer) /Contents (Check this) >> endobj\ntrailer << /Root 1 0 R >>\n%%EOF";

    /// [`FULL`] without its comment and its bookmark, whose panel would open with the document.
    fn quiet_document() -> Vec<u8> {
        String::from_utf8_lossy(FULL).replace("[9 0 R 10 0 R]", "[9 0 R]").replace("/Outlines 4 0 R ", "").into_bytes()
    }

    /// The panes, by what opens each, with its title.
    const PANES: [(&str, &str, &str); 17] = [
        ("panel", "comments", "Comments"),
        ("panel", "bookmarks", "Bookmarks"),
        ("panel", "pages", "Page thumbnails"),
        ("panel", "fields", "Form fields"),
        ("panel", "layers", "Layers"),
        ("panel", "attachments", "Attachments"),
        ("panel", "signatures", "Signatures"),
        ("panel", "accessibility", "Accessibility Checker"),
        ("panel", "tags", "Tags"),
        ("panel", "search", "Search"),
        ("panel", "compare", "Compare"),
        ("left", "open", "All tools"),
        ("tool", "edit", "Edit a PDF"),
        ("tool", "organize", "Organize pages"),
        ("tool", "form", "Prepare a form"),
        ("tool", "stamp", "Add a stamp"),
        ("command", "form.calculation_order", "Calculation order"),
    ];

    /// The app with one pane open: `by` and `name` as in [`PANES`].
    fn pane(by: &'static str, name: &'static str) -> Harness<'static, HaloPdfApp> {
        let mut h = harness(move |app| {
            let ctx = egui::Context::default();
            app.open_bytes(&ctx, "doc.pdf", None, FULL.to_vec()).unwrap();
            if by != "command" {
                app.set_option(&ctx, by, name).unwrap();
            }
        });
        if by == "command" {
            let ctx = h.ctx.clone();
            assert!(h.state_mut().execute(&ctx, name), "{name} runs");
            h.run_steps(6);
        }
        h
    }

    /// The rect of `node`; `None` for one that has none (a row scrolled out of view).
    fn rect_of(node: &egui_kittest::Node<'_>) -> Option<egui::Rect> {
        use egui_kittest::kittest::NodeT as _;
        let bounds = node.accesskit_node().bounding_box()?;
        Some(egui::Rect::from_min_max(egui::pos2(bounds.x0 as f32, bounds.y0 as f32), egui::pos2(bounds.x1 as f32, bounds.y1 as f32)))
    }

    /// Presses the "…" of the pane `title`.
    fn open_menu(h: &mut Harness<'static, HaloPdfApp>, title: &str) {
        use egui::accesskit::Role;
        let pane = h.get_by_role_and_label(Role::TabPanel, title).rect();
        let inside = |button: &egui_kittest::Node<'_>| rect_of(button).is_some_and(|rect| pane.contains_rect(rect));
        h.query_all_by_role_and_label(Role::Button, "Panel Menu").find(inside).expect("the pane's menu button").click();
        h.run_steps(4);
    }

    /// What stands in the title row of the pane `title`, from the start: each name with its rect; the pane's own first.
    fn title_row(h: &Harness<'static, HaloPdfApp>, title: &str) -> (egui::Rect, Vec<(String, egui::Rect)>) {
        use egui::accesskit::Role;
        use egui_kittest::kittest::NodeT as _;
        let pane = h.get_by_role_and_label(Role::TabPanel, title).rect();
        let row = egui::Rect::from_min_size(pane.min, egui::vec2(pane.width(), 40.0));
        let shown = h.query_all_by(|node| matches!(node.role(), Role::Label | Role::Button));
        let named = |node: egui_kittest::Node<'_>| {
            let rect = rect_of(&node).filter(|rect| row.contains(rect.center()))?;
            Some((node.accesskit_node().label().or_else(|| node.accesskit_node().value()).unwrap_or_default(), rect))
        };
        let mut parts: Vec<_> = shown.filter_map(named).collect();
        parts.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
        (pane, parts)
    }

    /// Every pane is one title row over its content: no bar over it, the title (or the arrow back before it) in line with
    /// the content at the start, the close button last and in line with it at the end, every button of one size.
    #[test]
    fn every_pane_has_one_title_row_in_line_with_its_content() {
        const MARGIN: f32 = 20.0;
        for (by, name, title) in PANES {
            let h = pane(by, name);
            for gone in ["Collapse column to icons", "Move panel column", "Move tab group"] {
                assert!(h.query_by_label(gone).is_none(), "{title}: {gone} still shows");
            }
            let (pane, parts) = title_row(&h, title);
            let at = |wanted: &str| {
                parts.iter().position(|(part, _)| part.starts_with(wanted)).unwrap_or_else(|| panic!("{title}: no {wanted}: {parts:?}"))
            };
            let (label, menu, close) = (at(title), at("Panel Menu"), at("Close"));
            assert_eq!((menu + 2, close + 1), (parts.len(), parts.len()), "{title}: the menu and the close button come last: {parts:?}");
            // A button reaches six points past its icon, into the margin.
            let start = if label == 0 { parts[0].1.left() } else { parts[0].1.left() + 6.0 };
            assert!((start - pane.left() - MARGIN).abs() < 1.1, "{title}: starts at {start} in {pane:?}");
            let end = parts[close].1.right() - 6.0;
            assert!((pane.right() - end - MARGIN).abs() < 1.1, "{title}: ends at {end} in {pane:?}");
            for (part, rect) in &parts {
                assert!((rect.center().y - pane.top() - 20.0).abs() < 1.6, "{title}: {part} is off the row's middle: {rect:?}");
            }
            for (part, rect) in parts.iter().enumerate().filter(|(at, _)| *at > label && parts[*at].0.parse::<usize>().is_err()).map(|(_, part)| part)
            {
                assert!((rect.size() - egui::Vec2::splat(28.0)).length() < 0.6, "{title}: {part} is {:?}", rect.size());
            }
            // The body keeps the same margins: nothing of it stands outside them.
            let body = egui::Rect::from_min_max(pane.min + egui::vec2(0.0, 40.0), pane.max);
            let inside = h.query_all_by(|node| {
                use egui::accesskit::Role;
                matches!(node.role(), Role::Label | Role::Button | Role::TextInput | Role::CheckBox | Role::SearchInput | Role::Heading | Role::Link)
            });
            for rect in inside.filter_map(|node| rect_of(&node)).filter(|rect| body.contains(rect.center())) {
                assert!(
                    rect.left() >= pane.left() + MARGIN - 0.6 && rect.right() <= pane.right() - MARGIN + 0.6,
                    "{title}: {rect:?} is outside the margins of {pane:?}"
                );
            }
        }
    }

    /// At its narrowest every pane keeps all its buttons whole, inside it and apart; the title is what gives way.
    #[test]
    fn the_narrowest_panes_keep_their_buttons_apart() {
        for (by, name, title) in PANES {
            let mut h = pane(by, name);
            let wide = title_row(&h, title).1.len();
            let panel = if by == "panel" { PanelId::parse(name).unwrap() } else { PanelId::Tools };
            // The dock keeps the pane within its least width.
            let app = h.state_mut();
            Arc::make_mut(&mut app.dock).apply(Action::resize_column(panel, 1.0), false, permissions).unwrap();
            h.run_steps(6);
            let (pane, parts) = title_row(&h, title);
            assert!((pane.width() - PANE_LEAST).abs() < 1.1, "{title}: narrowed to {pane:?}");
            assert_eq!(parts.len(), wide, "{title}: every part is still there: {parts:?}");
            for pair in parts.windows(2) {
                assert!(pair[0].1.right() <= pair[1].1.left() + 0.6, "{title}: {} runs into {} in {pane:?}: {parts:?}", pair[0].0, pair[1].0);
            }
            assert!(parts.iter().all(|(_, rect)| pane.expand(0.6).contains_rect(*rect)), "{title}: inside {pane:?}: {parts:?}");
        }
    }

    /// In Chinese, whose text has no spaces, every pane wraps its text and keeps it within its margins, also at its narrowest.
    #[test]
    fn chinese_text_stays_inside_the_narrowest_panes() {
        use egui::accesskit::Role;
        if crate::i18n::Lang::from_code("zh-hans").is_none() {
            eprintln!("skipping: no Chinese catalog");
            return;
        }
        let tools = [
            ("tool", "measure", "Measure objects"),
            ("tool", "fill_sign", "Fill & Sign"),
            ("tool", "redact", "Redact a PDF"),
            ("tool", "export", "Export a PDF"),
        ];
        for (by, name, title) in PANES.into_iter().chain(tools) {
            let mut h = pane(by, name);
            let ctx = h.ctx.clone();
            h.state_mut().set_option(&ctx, "language", "zh-hans").unwrap();
            h.run_steps(4);
            let panel = if by == "panel" { PanelId::parse(name).unwrap() } else { PanelId::Tools };
            Arc::make_mut(&mut h.state_mut().dock).apply(Action::resize_column(panel, 1.0), false, permissions).unwrap();
            h.run_steps(6);
            let titled = crate::i18n::tr(crate::i18n::Lang::from_code("zh-hans").unwrap(), title);
            let pane = h.get_by_role_and_label(Role::TabPanel, titled).rect();
            let body = egui::Rect::from_min_max(pane.min + egui::vec2(0.0, 40.0), pane.max);
            let texts = h.query_all_by(|node| {
                matches!(node.role(), Role::Label | Role::Button | Role::CheckBox | Role::TextInput | Role::Link | Role::ComboBox | Role::RadioButton)
            });
            for rect in texts.filter_map(|node| rect_of(&node)).filter(|rect| body.contains(rect.left_center() + egui::vec2(1.0, 0.0))) {
                assert!(rect.right() <= pane.right() - 19.0, "{title}: {rect:?} is cut off by {pane:?}");
            }
            if name == "measure" {
                let units = h
                    .query_all_by_role(Role::ComboBox)
                    .filter(|node| node.value().is_some_and(|unit| ["pt", "in", "mm", "cm"].contains(&unit.as_str())));
                let widths: Vec<f32> = units.map(|node| node.rect().width()).collect();
                assert!(widths.iter().any(|width| *width > 50.0), "the unit stays whole: {widths:?}");
            }
        }
    }

    /// A tool's pane says of what can't be used now that it can't, by greying it, and says nothing of the rest.
    #[test]
    fn a_tool_pane_has_no_badges() {
        for name in ["organize", "form", "export", "redact", "fill_sign"] {
            let h = pane("tool", name);
            for badge in ["Ready", "Partial", "Planned", "M1", "M2", "M3"] {
                assert!(h.query_all_by_label(badge).next().is_none(), "{name} says {badge}");
            }
        }
    }

    /// A line of Chinese ends anywhere but before a closing mark and after an opening one.
    #[test]
    fn chinese_lines_break_by_the_rules_of_its_marks() {
        let h = harness(|_| {});
        let text = "请先（在“字段属性”里）给字段设置计算，再回到这里；计算顺序会显示出来。";
        for width in 40..160 {
            let galley = h.ctx.fonts_mut(|fonts| fonts.layout(text.into(), egui::FontId::proportional(13.0), egui::Color32::BLACK, width as f32));
            let rows: Vec<String> = galley.rows.iter().map(|row| row.text()).collect();
            assert!(rows.len() > 1 && rows.concat() == text, "{rows:?}");
            assert!(!rows.iter().any(|row| row.starts_with(['，', '；', '。', '）', '”'])), "{width}: {rows:?}");
            assert!(!rows.iter().any(|row| row.ends_with(['（', '“'])), "{width}: {rows:?}");
        }
        assert_eq!(halopdf_ui::primitives::whole_parts("打开 example.pdf 文件"), ["example.pdf", "打"]);
        assert_eq!(halopdf_ui::primitives::whole_parts("此表单（空）里没有字段"), ["（空）"]);
    }

    /// The "…" menu of every pane has what the bar over it and its drag did, and what the pane had in its menus before.
    #[test]
    fn every_pane_s_menu_has_its_commands() {
        use egui::accesskit::Role;
        for (by, name, title) in PANES {
            let mut h = pane(by, name);
            open_menu(&mut h, title);
            let own: &[&str] = match name {
                "comments" => {
                    &["Page", "Author", "Date", "Type", "Color", "Collapse all pages", "Expand all pages", "Hide all comments", "Flatten comments"]
                }
                _ => &[],
            };
            for row in own.iter().chain(&["Move to Other Side", "Float", "Close"]) {
                assert!(menu_row(&h, row), "{title}: {row} is not in the menu");
            }
            let hosted = match PanelId::parse(name) {
                Some(PanelId::Bookmarks) => super::super::bookmarks::options_menu(h.state()).len(),
                Some(PanelId::Pages) => super::super::pages::tools_menu(h.state()).len(),
                Some(PanelId::Layers) => super::super::layers::menu_rows(h.state()).len(),
                _ => 0,
            };
            let rows = h.query_all_by(|node| matches!(node.role(), Role::MenuItem | Role::MenuItemCheckBox | Role::MenuItemRadio)).count();
            assert!(rows >= hosted + 3, "{title}: {rows} rows for {hosted} of the pane's own");
        }
    }

    fn menu_row(h: &Harness<'static, HaloPdfApp>, name: &str) -> bool {
        use egui::accesskit::Role;
        use egui_kittest::kittest::NodeT as _;
        let mut rows = h.query_all_by(|node| matches!(node.role(), Role::MenuItem | Role::MenuItemCheckBox | Role::MenuItemRadio));
        rows.any(|node| node.accesskit_node().label().is_some_and(|label| label == name))
    }

    /// With the keyboard alone a pane goes to the other side and back: Enter on "…" opens its menu.
    #[test]
    fn a_pane_moves_to_the_other_side_from_the_keyboard() {
        use egui::accesskit::Role;
        let mut h = pane("panel", "bookmarks");
        for side in [DockEdge::End, DockEdge::Start] {
            h.get_by_role_and_label(Role::Button, "Panel Menu").focus();
            h.run_steps(2);
            h.key_press(egui::Key::Enter);
            h.run_steps(4);
            for _ in 0..30 {
                let there = h.query_all_by(|node| node.is_focused()).any(|node| {
                    use egui_kittest::kittest::NodeT as _;
                    node.accesskit_node().label().is_some_and(|label| label == "Move to Other Side")
                });
                if there {
                    break;
                }
                h.key_press(egui::Key::ArrowDown);
                h.run_steps(2);
            }
            h.key_press(egui::Key::Enter);
            h.run_steps(6);
            assert_eq!(edge_of(&h.state().dock, PanelId::Bookmarks), Some(side));
            assert_eq!(open_side(&h.state().dock), Some(PanelId::Bookmarks), "it stays open");
        }
    }
}
