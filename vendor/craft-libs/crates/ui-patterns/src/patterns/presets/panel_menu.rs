//! `PresetPanelMenu`: the rows every preset panel adds to its panel menu: Grid View, List View, New Group… and the
//! file entries.


/// The commands of a preset panel's menu. They are app commands: the host gates them with the states
/// [`PresetPanelMenu::states`] returns, and runs them with [`PresetPanelMenu::run_command`] when they fire.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, craft_ui_macros::CommandSet)]
#[command(prefix = "presets")]
#[non_exhaustive]
pub(in crate) enum PresetCommands {
    /// Show the presets as a grid of thumbnails.
    #[command(label = "Grid View", kind = "radio", group = "presets.view")]
    GridView,
    /// Show the presets as a list of rows.
    #[command(label = "List View", kind = "radio", group = "presets.view")]
    ListView,
    /// Make a group and open its rename.
    #[command(label = "New Group…")]
    NewGroup,
    /// Add the presets of a file.
    #[command(label = "Load…")]
    Load,
    /// Replace the presets with those of a file.
    #[command(label = "Replace…")]
    Replace,
    /// Save the presets, or the selected one, to a file.
    #[command(label = "Save…")]
    Save,
}

