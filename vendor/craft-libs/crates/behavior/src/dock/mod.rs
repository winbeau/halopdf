//! The dock model: the tree of splits over panel frames, the side of a group a drop lands on (20.6), and the rules
//! that edit it.
//!
//! The tree and its rects are in reading order: a split's first child is its start (or top) child. A caller under
//! right-to-left maps each rect with `Flow::to_physical`, which mirrors the workspace.
//!
//! The panel layout of a dock ([`Layout`]) is the persisted model: docked tree, floating windows, the actions that
//! edit it and the rules that validate it.
//!
//! The query surface a renderer reads: [`Layout::place`] and `Layout::places` (where each panel sits),
//! [`Layout::node_of`], [`Layout::column`] and [`Layout::group`] (the container at a place), [`Layout::dock_path`],
//! [`Layout::edge_path`], [`Layout::edge_narrows`] and [`Layout::edge_anchor`] (the outer-edge frames),
//! `Layout::shape` and [`Layout::same_arrangement`] (the structure without sizes), and the tree functions
//! [`node_at`], [`first_active`] and [`tree_panels`]. Everything else in the editing files is private to the model.

mod action;
mod edit;
mod groups;
mod inner;
mod layout;
mod limits;
mod node;
mod policy;
mod split;
mod zones;

mod apply;
mod arrange;
mod rect_serde;
mod windows;
mod workspace;
mod workspaces;

pub use action::Action; /*G2*/
pub use action::DockPlacement; /*G2*/
#[allow(dead_code, unused_imports)]/*K*/ pub use action::Location; /*G2*/
pub use edit::node_at;
pub use groups::Column; /*G3*/
pub use groups::DockEdge; /*G3*/
pub use groups::Group; /*G3*/
pub use groups::PanelPlace; /*G3*/
pub use groups::PanelState; /*G3*/
pub use groups::Target; /*G3*/
pub use layout::Layout;
pub use node::Floating; /*G4*/
pub use node::Node; /*G4*/
pub use policy::DockError; /*G5*/
pub use policy::Permissions; /*G5*/
pub use split::SplitSize;
pub use zones::SIDE_ZONE_DEPTH_SHARE; /*G6*/
pub use zones::SIDE_ZONE_FRACTION; /*G6*/
pub use zones::ZoneSize; /*G6*/
pub use zones::zones; /*G6*/

pub use arrange::Arrangement; /*G7*/
pub use arrange::arrange_rects; /*G7*/
pub use windows::DocumentWindows;
pub use workspace::Workspace;
pub(in crate) use workspaces::NamedWorkspace; /*G8*/
pub(in crate) use workspaces::WorkspaceChrome; /*G8*/
pub(in crate) use workspaces::WorkspaceError; /*G8*/
pub(in crate) use workspaces::WorkspaceKeeps; /*G8*/
pub(in crate) use workspaces::WorkspaceSet; /*G8*/

/// The side of a group a dropped panel docks on, in reading order: `Start` is the left half in a left-to-right
/// window and the right half in a right-to-left one. Saved layouts and actions written with the physical names
/// `Left` and `Right` load as `Start` and `End`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub enum DockSide {
    /// Before the group along the reading direction.
    #[serde(alias = "Left", alias = "left")]
    Start,
    /// After the group along the reading direction.
    #[serde(alias = "Right", alias = "right")]
    End,
    /// Above the group.
    Top,
    /// Below the group.
    Bottom,
    /// Into the group's tabs.
    Center,
}
