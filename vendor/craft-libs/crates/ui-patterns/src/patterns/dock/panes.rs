//! `PaneArea`: task panes around a document. Docked panes are shell panes on the area's edges, floating panes are
//! floating frames, and the app keeps which panes are open and where they are.
//!
//! Drops. A pane area has no dock `Layout`, so it does not register `DockTargets` spots: a spot resolves to a layout
//! `Action`, and the area's drops resolve to [`PaneRequest`]s on the app's own pane list. The area's edge bands are
//! the one `craft_behavior::dock::zones` function over the area at the docking `edge_band` size (the dock's own
//! `frame::edge_bands` additionally follows the layout's groups), and the drop marks and the drop-over-a-pane halves
//! follow the pane order the app keeps.

use crate::contract::SizeLimits;
use crate::contract::{PaneEdge, Props as _};
use crate::runtime::env::Label;
use egui::{Rect, Vec2};
use std::fmt::Debug;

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
