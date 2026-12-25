//! The switch at the top of the navigation pane: thumbnails, bookmarks, comments and search, and the other panels in a menu.

use egui::Ui;
use halopdf_behavior::IconId;
use halopdf_ui::buttons::ToggleButton;
use halopdf_ui::contract::{Bind, Entry, Gap, Show as _, ShowContainer as _, Trigger};
use halopdf_ui::layout_components::Row;
use halopdf_ui::menu::Menu;

use super::{IN_VIEW, PanelId, SIDE, side_icon, side_label};
use crate::{HaloPdfApp, RightPanel};

/// The room under the switch, besides the gap between the parts of a pane.
const SWITCH_ROOM: f32 = 4.0;

/// Shows the switch over the panel in `front`. A panel in a window of its own has none.
pub(super) fn switch(app: &mut HaloPdfApp, ui: &mut Ui, front: RightPanel) {
    if app.dock.layout().floating.iter().any(|window| window.contains(&PanelId::from(front))) {
        return;
    }
    let (shown, rest) = SIDE.split_at(IN_VIEW);
    let mut chosen = None;
    Row::new().gap(Gap::Item).show(ui, |ui, _| {
        for panel in shown.iter().filter_map(|panel| panel.side()) {
            let button = ToggleButton::new(side_label(panel), Bind::given(front == panel)).icon(IconId::new(side_icon(panel))).icon_only();
            if button.show(ui).events.committed().is_some() {
                chosen = Some(panel);
            }
        }
        let rest: Vec<RightPanel> = rest.iter().filter_map(|panel| panel.side()).collect();
        let more = ToggleButton::new(tl!("More panes"), Bind::given(rest.contains(&front))).icon(IconId::new("fluent-more")).icon_only().show(ui);
        let entries: Vec<Entry<RightPanel>> =
            rest.iter().map(|panel| Entry::new(*panel, side_label(*panel)).icon(IconId::new(side_icon(*panel)))).collect();
        chosen = chosen.or(Menu::new(tl!("More panes")).opened_by(&more.response, Trigger::Click).pick(ui, &entries).picked);
    });
    // The switch belongs to the pane, not to what is under it.
    ui.add_space(SWITCH_ROOM);
    let Some(panel) = chosen.filter(|panel| *panel != front) else { return };
    let ctx = ui.ctx().clone();
    if panel == RightPanel::Search {
        // The search starts with its field in hand.
        app.run_command(&ctx, "edit.advanced_search");
    } else {
        app.choose_right_panel(Some(panel));
    }
}
