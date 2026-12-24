//! `PaneArea`: task panes around a document. Docked panes are shell panes on the area's edges, floating panes are
//! floating frames, and the app keeps which panes are open and where they are.
//!
//! Drops. A pane area has no dock `Layout`, so it does not register `DockTargets` spots: a spot resolves to a layout
//! `Action`, and the area's drops resolve to [`PaneRequest`]s on the app's own pane list. The area's edge bands are
//! the one `craft_behavior::dock::zones` function over the area at the docking `edge_band` size (the dock's own
//! `frame::edge_bands` additionally follows the layout's groups), and the drop marks and the drop-over-a-pane halves
//! follow the pane order the app keeps.

use crate::contract::Props as _;
use crate::runtime::commands::CommandSet as _;
use std::fmt::Debug;

#[cfg(feature = "suite")]
pub(crate) mod stories;

/// The commands that act on the pane that holds focus. Every item of the pane menu is one of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, craft_ui_macros::CommandSet)]
#[command(prefix = "pane", scope = "pane")]
#[non_exhaustive]
pub enum PaneCommands {
    /// Dock the pane outermost at the start edge.
    #[command(label = "Move to Start")]
    MoveToStart,
    /// Dock the pane outermost at the end edge.
    #[command(label = "Move to End")]
    MoveToEnd,
    /// Dock the pane outermost at the top edge.
    #[command(label = "Move to Top")]
    MoveToTop,
    /// Dock the pane outermost at the bottom edge.
    #[command(label = "Move to Bottom")]
    MoveToBottom,
    /// Float the pane.
    #[command(label = "Float")]
    Float,
    /// Close the pane.
    #[command(label = "Close")]
    Close,
}
