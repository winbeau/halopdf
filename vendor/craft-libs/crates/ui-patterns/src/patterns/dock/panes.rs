//! `PaneArea`: task panes around a document. Docked panes are shell panes on the area's edges, floating panes are
//! floating frames, and the app keeps which panes are open and where they are.
//!
//! Drops. A pane area has no dock `Layout`, so it does not register `DockTargets` spots: a spot resolves to a layout
//! `Action`, and the area's drops resolve to [`PaneRequest`]s on the app's own pane list. The area's edge bands are
//! the one `craft_behavior::dock::zones` function over the area at the docking `edge_band` size (the dock's own
//! `frame::edge_bands` additionally follows the layout's groups), and the drop marks and the drop-over-a-pane halves
//! follow the pane order the app keeps.

use crate::contract::SizeLimits;
use crate::contract::overlay::{PlacementChange, PlacementKind, Popup};
use crate::contract::{
    BodyCx, Common, Component, Container, ContainerProps, Cx, DropTarget, NoValue, Outcome, PaneEdge, Pointer as _, Props as _, Remember as _, Role,
    Show as _, ShowContainer as _, WordSetCx as _,
};
use crate::docking::DockWords;
use crate::runtime::commands::{CommandSet as _, Commands as _};
use crate::runtime::env::Label;
use crate::runtime::windows::ResizeEdge;
use crate::sections::{HeaderAction, HeaderStrength, MenuRows, TitleRow};
use crate::style::{ComponentStyle, StyleCx};
use craft_behavior::{GesturePhase, Metrics, Sense};
use egui::{Id, Rect, Response, Ui, Vec2};
use std::fmt::Debug;
use std::hash::Hash;

/// Where a pane is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PanePlace {
    /// Docked to an edge: `Start`, `End`, `Top` or `Bottom`. `Center` is not an edge of the area; such a pane is not
    /// shown.
    Docked(PaneEdge),
    /// In a floating frame.
    Floating,
}

/// The layout of one pane. The app keeps it where it keeps its preferences and gives it back through
/// [`PaneContent::state`].
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct PaneState {
    /// Docked to an edge or floating.
    pub place: PanePlace,
    /// The width of a start or end pane, or the height of a top or bottom pane. `None`: the pane keeps the size it
    /// first took.
    pub size: Option<f32>,
    /// The floating frame's rect, also kept while the pane is docked. `None`: the frame opens at the pane's float
    /// size.
    pub float_rect: Option<Rect>,
    /// A floating pane shows its title row only. Kept while the pane is docked, where it has no effect.
    pub minimized: bool,
}

impl PaneState {
    /// A pane docked to `edge`, `size` along the edge, with no remembered floating rect.
    pub const fn docked(edge: PaneEdge, size: f32) -> Self {
        PaneState { place: PanePlace::Docked(edge), size: Some(size), float_rect: None, minimized: false }
    }
}

/// How docked panes share an edge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum SidePolicy {
    /// Every pane on an edge shows, side by side in `panes` order, the first outermost. A drop over the outer half of
    /// a docked pane docks directly outside it, over its inner half directly inside it, and in the area's edge band
    /// outermost.
    #[default]
    Columns,
    /// One pane per edge: the last closable pane of the edge in `panes`. Panes that are not closable show beside it.
    /// A closable pane dropped on an edge takes the slot.
    OneSlot,
}

/// What the app says about a pane.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct PaneSpec {
    /// The title; it may follow the selection.
    pub title: Label,
    /// The state used when the app keeps none.
    pub default_state: PaneState,
    /// The limits of the pane's body: along the edge for a docked pane, both ways for a floating one.
    pub limits: SizeLimits,
    /// The size of the floating frame the first time the pane floats.
    pub float_size: Vec2,
    /// `false`: no Move or Float items and no title drag.
    pub movable: bool,
    /// `false`: no close action and no Close item (a context pane the app shows from its own state).
    pub closable: bool,
    /// `false`: a docked pane has no title row, for a body that draws its own header. A floating pane always has
    /// one, since it moves the frame.
    pub title_bar: bool,
    /// `true`: the body is one collection (a layers list, a bin) that owns the scroll. `false`: the pane scrolls its
    /// body.
    pub collection_body: bool,
    /// The edges the pane may dock at; a request for another edge is refused and its commands are left out.
    pub edges: PaneEdges,
}

/// The edges a pane may dock at: a set over `Start`, `End`, `Top` and `Bottom`. The centre is no edge of a pane area
/// and is in no set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaneEdges(u8);

impl PaneEdges {
    /// Every edge: start, end, top and bottom.
    pub const ALL: PaneEdges = PaneEdges(0b1111);
}

impl PaneSpec {
    /// A movable, closable pane titled `title` with a title row and no size limits.
    pub fn new(title: impl Into<Label>, default_state: PaneState, float_size: Vec2) -> Self {
        PaneSpec {
            title: title.into(),
            default_state,
            limits: SizeLimits::default(),
            float_size,
            movable: true,
            closable: true,
            title_bar: true,
            collection_body: false,
            edges: PaneEdges::ALL,
        }
    }
}

/// The app's side of a pane: its data and its contents.
pub trait PaneContent<P> {
    /// The pane's title, limits and defaults.
    fn spec(&self, pane: &P) -> PaneSpec;

    /// The pane's layout as the app keeps it; `None` shows the pane at its default state.
    fn state(&self, _pane: &P) -> Option<PaneState> {
        None
    }

    /// Draws the pane's contents.
    fn body(&mut self, pane: &P, ui: &mut Ui, cx: &mut BodyCx<'_>);

    /// App rows of the pane menu, above the pane commands.
    fn menu(&mut self, _pane: &P, _ui: &mut Ui, _cx: &mut BodyCx<'_>) {}
}

/// The style of a pane: the surface and padding come from the container.
#[derive(Clone, Debug, Default, PartialEq, ComponentStyle)]
#[non_exhaustive]
pub struct PaneFrameStyle {
    #[style(metrics)]
    metrics: Metrics,
}

/// What a docked pane reports.
#[derive(Debug)]
#[non_exhaustive]
pub struct PaneFrameOutput {
    /// The pane's response.
    pub response: Response,
    /// The header action part taken this pass.
    pub action: Option<HeaderAction>,
    /// Whether the pane holds keyboard focus.
    pub focused: bool,
    /// The extent the user gave the pane by dragging its inner edge, in the pass the drag ends.
    pub resized: Option<f32>,
}

impl Outcome for PaneFrameOutput {
    type Value = NoValue;

    fn response(&self) -> &Response {
        &self.response
    }
}

/// Takes the drop released on a container.
type TakeDrop<'a, C> = Box<dyn for<'b, 'c> FnMut(&'b mut Cx<'c, C>) + 'a>;

/// A docked pane: a shell pane on one edge of the area, with a title row and a scrolling body.
#[derive(crate::contract::Component, crate::contract::Props)]
#[component(container)]
pub struct PaneFrame<'a> {
    #[common]
    common: Common,
    #[container]
    props: ContainerProps,
    actions: Vec<HeaderAction>,
    menu: Option<MenuRows<'a>>,
    take_drop: Option<TakeDrop<'a, PaneFrame<'a>>>,
    taken: Option<HeaderAction>,
    menu_opener: Option<Id>,
    focused: bool,
    resized: Option<f32>,
}

impl Component for PaneFrame<'_> {
    const ROLE: Role = Role::GROUP;
    const PARTS: bool = false;
    const STOPS: bool = false;
    type Style = PaneFrameStyle;
    type Output = PaneFrameOutput;

    fn style(_: &StyleCx<'_>, _: PaneFrameStyleKey) -> PaneFrameStyle {
        PaneFrameStyle::default()
    }

    fn sense(&self) -> Sense {
        Sense::empty()
    }

    fn update(&mut self, cx: &mut Cx<'_, Self>) {
        self.focused = cx.core.focus.focused;
        if let Some(mut take) = self.take_drop.take() {
            take(cx);
            self.take_drop = Some(take);
        }
    }

    fn finish(self, mut cx: Cx<'_, Self>) -> PaneFrameOutput {
        if let Some(opener) = self.menu_opener {
            Popup::toggle(opener, &mut cx);
        }
        PaneFrameOutput { response: cx.response.clone(), action: self.taken, focused: self.focused, resized: self.resized }
    }
}

impl Container for PaneFrame<'_> {
    fn header(&mut self, ui: &mut Ui, cx: &mut BodyCx<'_>) {
        let shown = TitleRow::new(cx.label()).strength(HeaderStrength::Strong).actions(self.actions.iter().copied()).show(ui);
        self.taken = shown.action.or(self.taken);
        if let Some(rows) = self.menu.as_mut() {
            self.menu_opener = rows.hang(ui, &shown, cx.words::<DockWords>().pane_menu.clone());
        }
    }

    /// The grip on the pane's inner edge ended a drag: the pane's extent along its edge.
    fn placement_changed(&mut self, change: &PlacementChange) {
        if let (GesturePhase::Commit, PlacementKind::Size(edge)) = (change.phase, change.kind) {
            self.resized = Some(match edge {
                ResizeEdge::Left | ResizeEdge::Right => change.rect.width(),
                _ => change.rect.height(),
            });
        }
    }
}

/// The app's side panes, bottom panes and floating panes around its document.
///
/// - **Docked panes** are shell panes on the area's edges, in `panes` order with the first outermost. Under
///   [`SidePolicy::OneSlot`] an edge shows its last closable pane and the panes that are not closable.
/// - **Floating panes** are floating frames inside the shell's float bounds. A move by the title docks the pane where
///   it is released over an edge band or a docked pane.
/// - **State.** The app owns which panes are open, where they are and how big. The area returns the user's changes as
///   [`PaneRequest`]s for the app to apply, and reads the states again through [`PaneContent::state`].
/// - **Menu.** Each pane's menu holds the app's rows, then the [`PaneCommands`] rows. Every row is also a command that
///   acts on the pane holding focus.
/// - **Edges.** A pane docks only at its [`PaneSpec::edges`]: its menu and commands leave out the other edges, and a
///   drop on one is refused and draws no mark.
/// - **Centre.** The closure given to `show` fills what the docked panes leave.
#[must_use = "show the pane area with `show`"]
#[derive(crate::contract::Pattern, crate::contract::Props)]
#[pattern(probe(PaneArea<'static, u32>))]
pub struct PaneArea<'a, P> {
    label: Label,
    panes: &'a [P],
    content: &'a mut dyn PaneContent<P>,
    /// How docked panes share an edge.
    #[prop]
    policy: SidePolicy,
}
