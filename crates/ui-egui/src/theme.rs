//! HaloPDF's visual system, "Crystal": one crimson accent over cool, quiet neutrals, in light and dark.
//!
//! The rules every surface follows:
//! - **One accent.** Crimson marks the current choice, the accepting button and focus; nothing else is red.
//!   Information is blue, success green and warnings amber, so red never reads as both "chosen" and "error".
//! - **Quiet chrome, bright page.** The title bar, ribbon tabs and status bar share one ground; panels and dialogs
//!   are white cards on it; the canvas around the pages is a shade darker so the page stands out.
//! - **Soft geometry.** 6-point controls, 10-point popups, 12-point windows; gentle shadows.
//! - **One frame.** A surface is framed once: dialogs and popups stand on their shadow, so the surface border is a
//!   whisper (`line.border` close to the panel) and an option group inside a dialog reads as a captioned block, not a
//!   box in a box. Fields keep their visible edge (`line.control_edge`).
//! - **Room to breathe.** Spacing steps (10 between controls, 20 inside dialogs, panels and cards, 20 between sections,
//!   28 roomy and screen insets) and a short type ramp (11.5 caption, 12.5 label, 13 body, 14 title, 16 heading,
//!   26 display).
//!
//! Colours go through `craft::theme::format::parse` and sizes through [`craft::theme::AppSizes::parse`], so every
//! `craft-ui` surface (ribbon, dialogs, panels, menus, the start screen) inherits them; app code draws with theme
//! tokens, never literal colours.

use std::sync::{Arc, OnceLock};

use craft::theme::{AppSizes, ThemeDef};

/// The root values every HaloPDF surface starts from in `mode`: the Crystal theme and sizes at the comfortable
/// density, and HaloPDF's looks over the framework's defaults. The app adds the language's direction, the interface
/// scale, the wheel and the day (`HaloPdfApp::root_env`); a component sample or test uses it as it is.
pub fn app_root_env(mode: craft::theme::ModeChoice) -> craft::ui::runtime::env::RootEnv {
    let mut root = craft::ui::runtime::env::RootEnv::new().mode(mode).density(craft::theme::Size::Comfortable);
    if let Some(crystal) = crystal_theme() {
        root = root.library_theme(crystal);
    } else if let Ok(theme) = craft::theme::ThemeId::parse("craft.graphite") {
        root.set_theme(theme);
    }
    root.sizes = crystal_sizes();
    // Every parameter dialog lays out as a document dialog: inline captions, shaded groups, buttons across the foot.
    root.values.set(craft::ui::patterns::form_dialogs::DialogLayout(craft::ui::patterns::form_dialogs::ParamLayout::Document));
    // HaloPDF's looks, opt-in over the framework's defaults: the filled dropdown triangle, shrinking document
    // tabs with the modified dot, quiet (ghost) Cancel and Don't Save, the theme's page insets and the note
    // pop-up's flat Reply button.
    root.values
        .set(craft::ui::controls::disclosure::DropdownArrow::Triangle)
        .set(craft::ui::tabs::DocumentTabLook::Shrinking)
        .set(craft::ui::sections::DialogButtonLook::Quiet)
        .set(craft::pages::ui::PageInsets::Theme)
        .set(craft::review::ui::thread::NoteReplyLook::Flat);
    root
}

const CRYSTAL_JSON: &[u8] = br##"{
  "schema": "craft-design-theme",
  "schema_version": 1,
  "id": "halopdf.crystal",
  "name": "HaloPDF Crystal",
  "version": 2,
  "variants": "both",
  "contrast_intent": "standard",
  "seeds": {
    "accent": "#c8323c",
    "neutral": "#5b5d66",
    "status": {
      "bad": "#c8323c",
      "good": "#1f8a4c",
      "info": "#2f6fdb",
      "warn": "#c76a12"
    }
  },
  "shape": null,
  "light": {
    "accent.solid": "#c8323c",
    "accent.hover": "#b52b35",
    "accent.pressed": "#9f242d",
    "accent.text": "#b3262f",
    "accent.soft": "#fbeeef",
    "accent.border": "#ebbcc0",
    "accent.on_soft": "#9f1f2a",
    "caption.close_hover": "#c42b1c",
    "caption.close_text": "#ffffff",
    "line.border": "#ffffff",
    "line.control_edge": "#d3d3da",
    "line.divider": "#ebebef",
    "line.focus": "#c8323c",
    "state.hover": "#ededf1",
    "state.pressed": "#e3e3e8",
    "state.selected": "#f9e5e7",
    "state.selected_hover": "#f5d9dc",
    "surface.background": "#f4f4f6",
    "surface.canvas": "#e7e7eb",
    "surface.chrome": "#f4f4f6",
    "surface.panel": "#ffffff",
    "surface.raised": "#ffffff",
    "surface.sunken": "#f6f6f8",
    "surface.shadow": "#1c1c2629",
    "text.faint": "#71717b",
    "text.muted": "#55555f",
    "text.normal": "#1c1c21",
    "text.on_accent": "#ffffff"
  },
  "dark": {
    "accent.solid": "#d63c48",
    "accent.hover": "#e04b56",
    "accent.pressed": "#bf3340",
    "accent.text": "#ff9098",
    "accent.soft": "#3a2126",
    "accent.border": "#7a3a43",
    "accent.on_soft": "#ffb3b9",
    "caption.close_hover": "#c42b1c",
    "caption.close_text": "#ffffff",
    "line.border": "#252529",
    "line.control_edge": "#47474e",
    "line.divider": "#2e2e33",
    "line.focus": "#e04b56",
    "state.hover": "#313136",
    "state.pressed": "#3b3b41",
    "state.selected": "#45252b",
    "state.selected_hover": "#4f2a31",
    "surface.background": "#1c1c1f",
    "surface.canvas": "#141416",
    "surface.chrome": "#1c1c1f",
    "surface.panel": "#252529",
    "surface.raised": "#252529",
    "surface.sunken": "#202024",
    "surface.shadow": "#00000085",
    "text.faint": "#8d8d97",
    "text.muted": "#b4b4bd",
    "text.normal": "#ededf0",
    "text.on_accent": "#ffffff"
  }
}"##;

/// Crystal's sizes over the Comfortable set: soft radii, a short type ramp and a 4-point spacing rhythm.
const CRYSTAL_SIZES: &[u8] = br##"{
  "all": {},
  "compact": {},
  "comfortable": {
    "radius.button": 6.0,
    "radius.control": 6.0,
    "radius.surface": 10.0,
    "radius.window": 12.0,
    "typography.display.size": 26.0,
    "typography.display.line_height": 32.0,
    "typography.heading.size": 16.0,
    "typography.heading.line_height": 22.0,
    "typography.title.size": 14.0,
    "typography.title.line_height": 20.0,
    "typography.body.line_height": 19.0,
    "typography.label.size": 12.5,
    "typography.caption.size": 11.5,
    "space.gap.item": 10.0,
    "space.gap.section": 20.0,
    "space.gap.card_column": 16.0,
    "space.gap.card_row": 16.0,
    "space.pad.regular": 20.0,
    "space.pad.roomy": 28.0,
    "space.inset.screen": 28.0,
    "size.bar.title": 40.0,
    "size.bar.status": 28.0,
    "size.panel_header": 36.0,
    "size.dialog.button": 88.0,
    "size.dialog.wrap": 400.0
  }
}"##;

/// Parsed Crystal theme definition, cached once for the lifetime of the process.
pub(crate) fn crystal_theme() -> Option<Arc<ThemeDef>> {
    static THEME: OnceLock<Option<Arc<ThemeDef>>> = OnceLock::new();
    THEME
        .get_or_init(|| match craft::theme::format::parse(CRYSTAL_JSON) {
            Ok(file) => Some(Arc::new(file.theme)),
            Err(err) => {
                log::warn!("failed to parse the Crystal theme: {err:?}");
                None
            }
        })
        .clone()
}

/// Crystal's size overrides, parsed once; a block that fails to parse is logged and the size set applies as it is.
pub(crate) fn crystal_sizes() -> Arc<AppSizes> {
    static SIZES: OnceLock<Arc<AppSizes>> = OnceLock::new();
    Arc::clone(SIZES.get_or_init(|| Arc::new(AppSizes::parse_or_default(CRYSTAL_SIZES))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crystal_theme_and_sizes_parse_cleanly() {
        let def = crystal_theme().expect("the Crystal theme JSON must parse");
        assert_eq!(def.id.as_str(), "halopdf.crystal");
        let sizes = AppSizes::parse(CRYSTAL_SIZES).expect("every Crystal size path must name a base value");
        assert!(!sizes.is_empty());
    }
}
