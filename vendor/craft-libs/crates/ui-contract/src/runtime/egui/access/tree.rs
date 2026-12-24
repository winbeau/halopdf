//! A finished AccessKit tree update, read by trials without naming AccessKit.

use super::node_key;
use crate::runtime::access::Role;
use accesskit::{Node, NodeId, TreeUpdate};
use egui::Id;
use std::collections::{HashMap, HashSet};

/// A node's number in the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeKey(u64);

impl NodeKey {
    /// The AccessKit node number.
    pub fn raw(self) -> u64 {
        self.0
    }

    /// The key of the node of `id`.
    pub fn of(id: Id) -> NodeKey {
        NodeKey(node_key(id))
    }
}

impl From<NodeKey> for NodeId {
    /// The AccessKit id of the node, for lookups that take what a host test holds (`testing::pointer::part_rect_of_node`).
    fn from(key: NodeKey) -> NodeId {
        NodeId(key.0)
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
pub struct AccessTree {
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

    fn lookup(&self, id: NodeId) -> Option<&Node> {
        if self.below_hidden.contains(&id) {
            return None;
        }
        self.update.nodes.iter().find(|(node, _)| *node == id).map(|(_, node)| node)
    }

    // End of fwk-subnode.

    /// [`AccessTree::labelled_by`] for a node by key.
    pub fn labelled_by_key(&self, key: NodeKey) -> Vec<NodeKey> {
        self.lookup(NodeId(key.0)).map_or_else(Vec::new, |node| node.labelled_by().iter().map(|key| NodeKey(key.0)).collect())
    }

    /// The nodes of `role` that assistive technology reports: not hidden, and not below a hidden node.
    pub fn with_role(&self, role: Role) -> Vec<NodeKey> {
        let Role::Node(role) = role else { return Vec::new() };
        self.update
            .nodes
            .iter()
            .filter(|(key, node)| node.role() == role && !node.is_hidden() && !self.below_hidden.contains(key))
            .map(|(key, _)| NodeKey(key.0))
            .collect()
    }

    /// The name of a node by key.
    pub fn name_of(&self, key: NodeKey) -> Option<&str> {
        self.lookup(NodeId(key.0))?.label()
    }
}

impl AccessTree {
    /// The root node, when the frame made a tree.
    pub fn root_key(&self) -> Option<NodeKey> {
        self.update.tree.as_ref().map(|tree| NodeKey(tree.root.0))
    }

    fn reported(&self) -> impl Iterator<Item = NodeKey> + '_ {
        self.update.nodes.iter().filter(|(key, node)| !node.is_hidden() && !self.below_hidden.contains(key)).map(|(key, _)| NodeKey(key.0))
    }

    /// The number of nodes that assistive technology reports.
    pub fn node_count(&self) -> usize {
        self.reported().count()
    }

    /// The bounds of a node by key, in points.
    pub fn bounds_of(&self, key: NodeKey) -> Option<egui::Rect> {
        let bounds = self.lookup(NodeId(key.0))?.bounds()?;
        Some(egui::Rect::from_min_max(egui::pos2(bounds.x0 as f32, bounds.y0 as f32), egui::pos2(bounds.x1 as f32, bounds.y1 as f32)))
    }

    /// The children of a node by key.
    pub fn children_of(&self, key: NodeKey) -> Vec<NodeKey> {
        self.lookup(NodeId(key.0)).map_or_else(Vec::new, |node| node.children().iter().map(|child| NodeKey(child.0)).collect())
    }
}
