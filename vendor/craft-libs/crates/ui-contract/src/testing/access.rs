//! What the accessibility trials read: the AccessKit tree a frame produced, and the label scope a container opens.

use egui::Context;

pub(in crate) use crate::runtime::egui::access::AccessTree; /*G111*/
pub(in crate) use crate::runtime::egui::access::Declared; /*G111*/
pub(in crate) use crate::runtime::egui::access::NodeKey; /*G111*/
 /*G111*/

/// Whether the node declares an action a user can take: focus, click or a value change.
pub(in crate) fn is_interactive(tree: &AccessTree, key: NodeKey) -> bool {
    [Declared::Focus, Declared::Click, Declared::Increment, Declared::Decrement, Declared::SetValue, Declared::Expand, Declared::Collapse]
        .into_iter()
        .any(|action| tree.declares_key(key, action))
}

/// The accessible name of the node, when it has a non-empty one: its own, else the first non-empty name of the nodes
/// that label it (`labelled_by`).
#[allow(dead_code, unused_imports)]/*K*/ #[allow(dead_code, unused_imports)]/*K*/ #[allow(dead_code, unused_imports)]/*K*/ pub(in crate) fn name(tree: &AccessTree, key: NodeKey) -> Option<&str> {
    let named = |key: NodeKey| tree.name_of(key).filter(|name| !name.trim().is_empty());
    named(key).or_else(|| tree.labelled_by_key(key).into_iter().find_map(named))
}

/// The rule violations of a frame: interactive nodes with no name, and every finding the runtime's role rules
/// reported on `ctx`.
pub(in crate) fn violations(ctx: &Context, tree: &AccessTree) -> Vec<String> {
    let mut found: Vec<String> = tree
        .keys()
        .into_iter()
        .filter(|key| !tree.is_hidden(*key) && is_interactive(tree, *key) && name(tree, *key).is_none())
        .map(|key| format!("an interactive node with no name: {:?}", tree.role_of(key)))
        .collect();
    found.extend(super::contract::findings(ctx).into_iter().map(|finding| format!("{}: {} {}", finding.rule, finding.component, finding.subject)));
    found
}
