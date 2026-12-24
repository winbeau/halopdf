//! What the accessibility trials read: the AccessKit tree a frame produced, and the label scope a container opens.

pub use crate::runtime::egui::access::{AccessTree, NodeKey};

/// The accessible name of the node, when it has a non-empty one: its own, else the first non-empty name of the nodes
/// that label it (`labelled_by`).
pub fn name(tree: &AccessTree, key: NodeKey) -> Option<&str> {
    let named = |key: NodeKey| tree.name_of(key).filter(|name| !name.trim().is_empty());
    named(key).or_else(|| tree.labelled_by_key(key).into_iter().find_map(named))
}
