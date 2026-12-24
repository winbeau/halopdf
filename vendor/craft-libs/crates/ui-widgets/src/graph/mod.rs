//! `NodeGraph`, `Node` and `NodeKind`.
//!
//! `NodeGraph` is a collection over a free layout: its items are `Node`s at positions the app stores, and it owns
//! the wires, which it draws under the nodes and registers as parts. Apps add kinds of node by implementing
//! `NodeKind`.

mod kind;
pub(crate) mod node;
#[cfg(feature = "suite")]
pub(crate) mod stories;

 /*G15*/
pub(in crate) use kind::NodeId; /*G15*/
 /*G15*/
 /*G15*/
 /*G15*/
 /*G15*/
pub(in crate) use node::Node; /*G16*/
 /*G16*/
 /*G16*/


