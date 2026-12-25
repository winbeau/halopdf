//! Built-in words of the list family.

halopdf_ui::words! {
    /// The words of the list family's built-in states and parts.
    pub struct ListWords {
        clipped: "listRow.clipped" = "Clipped to the layer below";
        toggle_visibility: "toggleCell.visibility" = "Visibility {row}";
        toggle_lock: "toggleCell.lock" = "Lock {row}";
        expand: "listRow.expand" = "Expand {row}";
        collapse: "listRow.collapse" = "Collapse {row}";
        expand_tip: "listRow.expandTip" = "Expand (Alt-click: all groups)";
        collapse_tip: "listRow.collapseTip" = "Collapse (Alt-click: all groups)";
        more: "listRow.more" = "More ({row})";
    }
}
