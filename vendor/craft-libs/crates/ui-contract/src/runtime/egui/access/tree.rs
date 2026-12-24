//! A finished AccessKit tree update, read by trials without naming AccessKit.

use super::{NodeRole, node_key};
use crate::runtime::access::{GridPlace, Numeric, Politeness, PopupKind, Role};
use accesskit::{Action, Node, NodeId, TreeUpdate};
use egui::Id;
use std::collections::{HashMap, HashSet};

/// A node's number in the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate) struct NodeKey(u64);

impl NodeKey {
    /// The AccessKit node number.
    pub(in crate) fn raw(self) -> u64 {
        self.0
    }

    /// The key of the node with AccessKit number `raw`.
    pub(in crate) fn from_raw(raw: u64) -> NodeKey {
        NodeKey(raw)
    }

    /// The key of the node of `id`.
    pub(in crate) fn of(id: Id) -> NodeKey {
        NodeKey(node_key(id))
    }
}

impl From<NodeKey> for NodeId {
    /// The AccessKit id of the node, for lookups that take what a host test holds (`testing::pointer::part_rect_of_node`).
    fn from(key: NodeKey) -> NodeId {
        NodeId(key.0)
    }
}

/// An action a node declares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub(in crate) enum Declared {
    /// Focus.
    Focus,
    /// Click.
    Click,
    /// Open the node's context menu.
    ContextMenu,
    /// Increment.
    Increment,
    /// Decrement.
    Decrement,
    /// Set a value.
    SetValue,
    /// Set the text selection.
    SetTextSelection,
    /// Expand.
    Expand,
    /// Collapse.
    Collapse,
    /// A custom action.
    Custom,
    /// Scroll up by a page.
    ScrollUp,
    /// Scroll down by a page.
    ScrollDown,
    /// Scroll left by a page.
    ScrollLeft,
    /// Scroll right by a page.
    ScrollRight,
}

impl Declared {
    pub(crate) fn action(self) -> Action {
        match self {
            Declared::Focus => Action::Focus,
            Declared::Click => Action::Click,
            Declared::Increment => Action::Increment,
            Declared::Decrement => Action::Decrement,
            Declared::SetValue => Action::SetValue,
            Declared::SetTextSelection => Action::SetTextSelection,
            Declared::Expand => Action::Expand,
            Declared::Collapse => Action::Collapse,
            Declared::Custom => Action::CustomAction,
            Declared::ContextMenu => Action::ShowContextMenu,
            Declared::ScrollUp => Action::ScrollUp,
            Declared::ScrollDown => Action::ScrollDown,
            Declared::ScrollLeft => Action::ScrollLeft,
            Declared::ScrollRight => Action::ScrollRight,
        }
    }
}

/// Every node that has a hidden node among its ancestors.
fn nodes_below_hidden(update: &TreeUpdate) -> HashSet<NodeId> {
    let by_id: HashMap<NodeId, &Node> = update.nodes.iter().map(|(id, node)| (*id, node)).collect();
    let mut below = HashSet::new();
    let mut pending: Vec<NodeId> = update.nodes.iter().filter(|(_, node)| node.is_hidden()).map(|(id, _)| *id).collect();
    while let Some(id) = pending.pop() {
        let Some(node) = by_id.get(&id) else { continue };
        for child in node.children() {
            if below.insert(*child) {
                pending.push(*child);
            }
        }
    }
    below
}

/// The AccessKit tree update of one frame.
#[non_exhaustive]
pub(in crate) struct AccessTree {
    update: TreeUpdate,
    /// The nodes below a hidden node: assistive technology does not report them, so no lookup finds them.
    below_hidden: HashSet<NodeId>,
}

impl AccessTree {
    pub(crate) fn new(update: TreeUpdate) -> Self {
        let below_hidden = nodes_below_hidden(&update);
        AccessTree { update, below_hidden }
    }

    /// The tree of a frame that made none.
    pub(crate) fn none() -> Self {
        AccessTree::new(TreeUpdate { nodes: Vec::new(), tree: None, tree_id: accesskit::TreeId::ROOT, focus: NodeId(0) })
    }

    fn node(&self, id: Id) -> Option<&Node> {
        self.lookup(NodeId(node_key(id)))
    }

    fn lookup(&self, id: NodeId) -> Option<&Node> {
        if self.below_hidden.contains(&id) {
            return None;
        }
        self.update.nodes.iter().find(|(node, _)| *node == id).map(|(_, node)| node)
    }

    /// Whether the node of `id` exists.
    pub fn has(&self, id: Id) -> bool {
        self.node(id).is_some()
    }

    /// The role of the node of `id`.
    pub(in crate) fn role(&self, id: Id) -> Option<Role> {
        self.node(id).map(|node| Role::Node(node.role()))
    }

    /// The name of the node of `id`.
    pub fn name(&self, id: Id) -> Option<&str> {
        self.node(id)?.label()
    }

    /// The description of the node of `id`.
    pub fn description(&self, id: Id) -> Option<&str> {
        self.node(id)?.description()
    }

    // End of fwk-subnode.

    /// The text value of a node by key.
    pub(in crate) fn value_of(&self, key: NodeKey) -> Option<&str> {
        self.lookup(NodeId(key.0))?.value()
    }

    /// The text value of the node of `id`.
    pub fn value(&self, id: Id) -> Option<&str> {
        self.node(id)?.value()
    }

    /// The numeric value and range of the node of `id`.
    pub(in crate) fn numeric(&self, id: Id) -> Option<Numeric> {
        self.numeric_of(NodeKey::of(id))
    }

    /// The numeric value and range of a node by key.
    pub(in crate) fn numeric_of(&self, key: NodeKey) -> Option<Numeric> {
        let node = self.lookup(NodeId(key.0))?;
        let range = node.min_numeric_value()?..=node.max_numeric_value()?;
        Some(Numeric { value: node.numeric_value(), range, step: node.numeric_value_step(), wraps: false, text: node.value().map(str::to_owned) })
    }

    /// Whether the node of `id` is reported as disabled.
    pub(in crate) fn is_disabled(&self, id: Id) -> bool {
        self.node(id).is_some_and(Node::is_disabled)
    }

    /// Whether the node of `id` declares `action`.
    pub(in crate) fn declares(&self, id: Id, action: Declared) -> bool {
        self.node(id).is_some_and(|node| node.supports_action(action.action()))
    }

    /// [`AccessTree::labelled_by`] for a node by key.
    pub(in crate) fn labelled_by_key(&self, key: NodeKey) -> Vec<NodeKey> {
        self.lookup(NodeId(key.0)).map_or_else(Vec::new, |node| node.labelled_by().iter().map(|key| NodeKey(key.0)).collect())
    }

    /// The place of the node of `id` in its set: its zero-based index and the size of the set.
    pub fn position(&self, id: Id) -> Option<(usize, usize)> {
        let node = self.node(id)?;
        Some((node.position_in_set()?, node.size_of_set()?))
    }

    /// The row and column indexes and counts of a node by key.
    pub(in crate) fn grid_of(&self, key: NodeKey) -> GridPlace {
        self.lookup(NodeId(key.0)).map_or_else(GridPlace::default, |node| GridPlace {
            row_index: node.row_index(),
            row_count: node.row_count(),
            column_index: node.column_index(),
            column_count: node.column_count(),
        })
    }

    /// The expanded state of the node of `id`.
    pub fn expanded(&self, id: Id) -> Option<bool> {
        self.node(id)?.is_expanded()
    }

    /// The kind of popup the node of `id` opens.
    pub(in crate) fn has_popup(&self, id: Id) -> Option<PopupKind> {
        match self.node(id)?.has_popup()? {
            accesskit::HasPopup::Menu => Some(PopupKind::Menu),
            accesskit::HasPopup::Listbox => Some(PopupKind::Listbox),
            accesskit::HasPopup::Tree => Some(PopupKind::Tree),
            accesskit::HasPopup::Grid => Some(PopupKind::Grid),
            accesskit::HasPopup::Dialog => Some(PopupKind::Dialog),
        }
    }

    /// The nodes the node of `id` controls.
    pub fn controls(&self, id: Id) -> Vec<NodeKey> {
        self.node(id).map_or_else(Vec::new, |node| node.controls().iter().map(|key| NodeKey(key.0)).collect())
    }

    /// Whether the node of `key` is modal.
    pub(in crate) fn is_modal(&self, key: NodeKey) -> bool {
        self.lookup(NodeId(key.0)).is_some_and(Node::is_modal)
    }

    /// The live politeness of the node of `id`.
    pub fn live(&self, id: Id) -> Option<Politeness> {
        match self.node(id)?.live()? {
            accesskit::Live::Assertive => Some(Politeness::Assertive),
            accesskit::Live::Polite => Some(Politeness::Polite),
            accesskit::Live::Off => None,
        }
    }

    /// Whether the node of `id` is marked invalid.
    pub(in crate) fn invalid(&self, id: Id) -> bool {
        self.node(id).is_some_and(|node| node.invalid().is_some())
    }

    /// The selection of the text node `id` as the run node and character index of its anchor and focus.
    pub(in crate) fn text_selection(&self, id: Id) -> Option<((NodeKey, usize), (NodeKey, usize))> {
        let selection = self.node(id)?.text_selection()?;
        let end = |position: accesskit::TextPosition| (NodeKey(position.node.0), position.character_index);
        Some((end(selection.anchor), end(selection.focus)))
    }

    /// The nodes of `role` that assistive technology reports: not hidden, and not below a hidden node.
    pub(in crate) fn with_role(&self, role: Role) -> Vec<NodeKey> {
        let Role::Node(role) = role else { return Vec::new() };
        self.update
            .nodes
            .iter()
            .filter(|(key, node)| node.role() == role && !node.is_hidden() && !self.below_hidden.contains(key))
            .map(|(key, _)| NodeKey(key.0))
            .collect()
    }

    /// The name of a node by key.
    pub(in crate) fn name_of(&self, key: NodeKey) -> Option<&str> {
        self.lookup(NodeId(key.0))?.label()
    }

    /// The level a node by key states: a heading's outline level, a list item's list level, a tree item's depth.
    pub(in crate) fn level_of(&self, key: NodeKey) -> Option<usize> {
        self.lookup(NodeId(key.0))?.level()
    }

    /// The nearest ancestor of `id` that screen readers see: AccessKit's consumer drops generic containers.
    pub(in crate) fn parent_of(&self, id: Id) -> Option<NodeKey> {
        self.parent_of_key(NodeKey::of(id))
    }

    /// [`AccessTree::parent_of`] for a node by key.
    pub(in crate) fn parent_of_key(&self, key: NodeKey) -> Option<NodeKey> {
        let mut at = NodeId(key.0);
        loop {
            let (parent, _) = self.update.nodes.iter().find(|(_, node)| node.children().contains(&at))?;
            if self.lookup(*parent)?.role() != NodeRole::GenericContainer {
                return Some(NodeKey(parent.0));
            }
            at = *parent;
        }
    }
}

impl AccessTree {
    /// The root node, when the frame made a tree.
    pub(in crate) fn root_key(&self) -> Option<NodeKey> {
        self.update.tree.as_ref().map(|tree| NodeKey(tree.root.0))
    }

    /// The node AccessKit reports as focused.
    pub(in crate) fn focused_key(&self) -> NodeKey {
        NodeKey(self.update.focus.0)
    }

    fn reported(&self) -> impl Iterator<Item = NodeKey> + '_ {
        self.update.nodes.iter().filter(|(key, node)| !node.is_hidden() && !self.below_hidden.contains(key)).map(|(key, _)| NodeKey(key.0))
    }

    /// Every node that assistive technology reports.
    pub fn keys(&self) -> Vec<NodeKey> {
        self.reported().collect()
    }

    /// The number of nodes that assistive technology reports.
    pub(in crate) fn node_count(&self) -> usize {
        self.reported().count()
    }

    /// The role of a node by key.
    pub(in crate) fn role_of(&self, key: NodeKey) -> Option<Role> {
        self.lookup(NodeId(key.0)).map(|node| Role::Node(node.role()))
    }

    /// The bounds of a node by key, in points.
    pub(in crate) fn bounds_of(&self, key: NodeKey) -> Option<egui::Rect> {
        let bounds = self.lookup(NodeId(key.0))?.bounds()?;
        Some(egui::Rect::from_min_max(egui::pos2(bounds.x0 as f32, bounds.y0 as f32), egui::pos2(bounds.x1 as f32, bounds.y1 as f32)))
    }

    /// Whether a node by key is hidden from assistive technology.
    pub(in crate) fn is_hidden(&self, key: NodeKey) -> bool {
        self.lookup(NodeId(key.0)).is_some_and(|node| node.is_hidden())
    }

    /// Whether a node by key declares `action`.
    pub(in crate) fn declares_key(&self, key: NodeKey, action: Declared) -> bool {
        self.lookup(NodeId(key.0)).is_some_and(|node| node.supports_action(action.action()))
    }

    /// The children of a node by key.
    pub(in crate) fn children_of(&self, key: NodeKey) -> Vec<NodeKey> {
        self.lookup(NodeId(key.0)).map_or_else(Vec::new, |node| node.children().iter().map(|child| NodeKey(child.0)).collect())
    }

}
