//! `AlignBar`: the Align and Distribute controls of the Move tool's options bar. A pattern over `BarItems`: two
//! sections of four buttons ([`AlignAction::BAR`]), then the six edge and centre distribute commands, which sit in
//! the "More" menu only. The menu lists every item in item order with a rule between sections.

use crate::contract::Props as _;

#[cfg(feature = "suite")]
pub(crate) mod stories;

/// One align or distribute command. The commands are app commands: the app gates them with command state and takes
/// them when they run, from a button, the menu or a chord.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, craft_ui_macros::CommandSet)]
#[command(prefix = "align")]
#[non_exhaustive]
pub enum AlignAction {
    /// Align the layers' left edges.
    #[command(label = "Align Left Edges", icon = "align_edge_left")]
    AlignLeftEdges,
    /// Align the layers' horizontal centres.
    #[command(label = "Align Horizontal Centers", icon = "align_edge_hcenter")]
    AlignHorizontalCenters,
    /// Align the layers' right edges.
    #[command(label = "Align Right Edges", icon = "align_edge_right")]
    AlignRightEdges,
    /// Align the layers' top edges.
    #[command(label = "Align Top Edges", icon = "align_edge_top")]
    AlignTopEdges,
    /// Align the layers' vertical centres.
    #[command(label = "Align Vertical Centers", icon = "align_edge_vcenter")]
    AlignVerticalCenters,
    /// Align the layers' bottom edges.
    #[command(label = "Align Bottom Edges", icon = "align_edge_bottom")]
    AlignBottomEdges,
    /// Space the layers' top edges evenly.
    #[command(label = "Distribute Top Edges", icon = "distribute_top")]
    DistributeTopEdges,
    /// Space the layers' vertical centres evenly.
    #[command(label = "Distribute Vertical Centers", icon = "distribute_vcenter")]
    DistributeVerticalCenters,
    /// Space the layers' bottom edges evenly.
    #[command(label = "Distribute Bottom Edges", icon = "distribute_bottom")]
    DistributeBottomEdges,
    /// Space the layers' left edges evenly.
    #[command(label = "Distribute Left Edges", icon = "distribute_left")]
    DistributeLeftEdges,
    /// Space the layers' horizontal centres evenly.
    #[command(label = "Distribute Horizontal Centers", icon = "distribute_hcenter")]
    DistributeHorizontalCenters,
    /// Space the layers' right edges evenly.
    #[command(label = "Distribute Right Edges", icon = "distribute_right")]
    DistributeRightEdges,
    /// Equal gaps between the layers, left to right.
    #[command(label = "Distribute Horizontally", icon = "distribute_horizontal")]
    DistributeHorizontally,
    /// Equal gaps between the layers, top to bottom.
    #[command(label = "Distribute Vertically", icon = "distribute_vertical")]
    DistributeVertically,
}

