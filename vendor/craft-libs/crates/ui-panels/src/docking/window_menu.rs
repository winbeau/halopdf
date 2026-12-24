//! `WindowMenuRows`: the Window menu's check row for every panel of an app.

use super::SpecSource;
use crate::contract::Show as _;
use craft_behavior::dock::Layout;
use std::hash::Hash;

/// One check row per panel in the order the app gives, for a Window menu. A row is checked while its panel is in the
/// layout (closed panels are not), and its label and icon come from the panels' specs ([`PanelSpecs::spec`](super::PanelSpecs::spec)). A pick returns the action
/// that shows the panel (open a closed one, bring a panel behind another tab to the front) or closes it (a panel
/// showing); the app applies it through the same path as the actions of a `DockArea`. A Hidden pick's `Action::open`
/// restores the panel's last place through `Workspace::apply_all`.
///
/// A panel in a column collapsed to icons ([`Layout::opens_in_flyout`]) shows in its flyout: its row is checked
/// while its flyout is open ([`flyout`](WindowMenuRows::flyout)), and a pick opens the flyout, or closes it when it is
/// open, through [`WindowMenuRowsOutput::flyout`], which the app writes to the binding it gives `DockArea::flyout`.
#[derive(crate::contract::Pattern)]
#[pattern(probe(WindowMenuRows<'static, u32>))]
pub(in crate) struct WindowMenuRows<'a, P> {
    layout: &'a Layout<P>,
    specs: &'a dyn SpecSource<P>,
    order: &'a [P],
    flyout: Option<&'a P>,
}
