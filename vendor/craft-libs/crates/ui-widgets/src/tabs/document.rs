//! `DocumentTabs`: the tab strip of one document group. Tabs reorder within the strip, drop into another group's
//! strip through the drag session, and tear off when released over no strip; the host areas at both ends of the strip
//! are the caller's closures. Files from the OS drop between the tabs when the host takes them.

#[cfg(feature = "suite")]
pub(crate) mod stories;


