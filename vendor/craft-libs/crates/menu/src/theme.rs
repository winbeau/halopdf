//! The Appearance menu: "Sync with System", the light and dark themes as radio rows, and a row
//! that steps to the next mode.
//!
//! The Mac layout puts the submenu in the app menu ([`crate::ItemRole::Appearance`]); Windows and
//! Linux keep it where the app puts it. Choosing a row reports [`THEME_COMMAND`] with the choice;
//! the app stores it and installs the theme. The app passes the theme rows, so this crate needs
//! no theme store.

use craft_keymap::CommandRef;
use craft_theme::ThemeId;


/// The command every Appearance row runs: `{"mode":"system"}`, `{"mode":"next"}` or
/// `{"theme": "<id>", "dark": <bool>}`.
pub(in crate) const THEME_COMMAND: &str = "app.theme";

/// What an Appearance row chose.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub(in crate) enum ThemeChoice {
    /// Follow the system's light or dark mode.
    System,
    /// A theme in its light (`dark: false`) or dark mode.
    #[non_exhaustive]
    Theme {
        /// The theme.
        id: ThemeId,
        /// Whether its dark mode is chosen.
        dark: bool,
    },
    /// Step to the next mode.
    NextMode,
}

impl ThemeChoice {
    /// The theme `id` in its dark mode when `dark`, else its light mode.
    pub fn theme(id: ThemeId, dark: bool) -> Self {
        ThemeChoice::Theme { id, dark }
    }

    /// The choice a command made, `None` for any other command or an unknown parameter.
    pub(in crate) fn from_command(command: &CommandRef) -> Option<ThemeChoice> {
        if command.id != THEME_COMMAND {
            return None;
        }
        if let Some(mode) = command.params.get("mode") {
            return match mode.as_str()? {
                "system" => Some(ThemeChoice::System),
                "next" => Some(ThemeChoice::NextMode),
                _ => None,
            };
        }
        let id = ThemeId::parse(command.params.get("theme")?.as_str()?).ok()?;
        let dark = command.params.get("dark")?.as_bool()?;
        Some(ThemeChoice::Theme { id, dark })
    }

    /// The command that makes this choice.
    pub fn command(&self) -> CommandRef {
        let params = match self {
            ThemeChoice::System => serde_json::json!({ "mode": "system" }),
            ThemeChoice::NextMode => serde_json::json!({ "mode": "next" }),
            ThemeChoice::Theme { id, dark } => serde_json::json!({ "theme": id.as_str(), "dark": dark }),
        };
        CommandRef::with_params(THEME_COMMAND, params)
    }
}

craft_ui::words! {
    /// The Appearance menu's labels, English by default.
    #[non_exhaustive]
    pub struct ThemeLabels {
        theme: "theme.menu" = "Appearance";
        system: "theme.system" = "Sync with System";
        toggle: "theme.toggle" = "Next Mode";
        settings: "theme.settings" = "Appearance Settings…";
    }
}
