//! HaloPDF's visual system, "Crystal": the look of Word for Mac in HaloPDF's own red, in light and dark
//! (docs/refactor/35-office-ui.md, "颜色与文字").
//!
//! The rules every surface follows:
//! - **One accent, where Word puts its blue.** Crimson marks the shown tab's underline, the default button, check marks
//!   and focus; nothing else is red. Information is blue, success green and warnings amber, so red never reads as both
//!   "chosen" and "error".
//! - **Light grey window, white cards.** The title bar, ribbon tabs and status bar share one light grey ground; the
//!   ribbon body, panels and dialogs are white cards on it with a light shadow and a 9-point round; the canvas around
//!   the pages is a shade darker so the page stands out. Dark mode keeps the same steps in dark greys.
//! - **Dialogs on an undimmed window.** Its edge (`line.dialog`) and a wide soft shadow (`surface.dialog_shadow`) set a
//!   dialog off from the page, from the panels and from another dialog under it.
//! - **Quiet controls.** A plain button is a light grey fill without an edge (`control.fill`), the default button the
//!   solid accent; a toggle that is on is the neutral selected grey (`state.selected`), never a pink tint. A field is a
//!   white well with an edge (`control.well`), so it stands out from the grey of its card. Disabled, a field takes that
//!   grey (`state.disabled_fill`) and every other fill goes half way to it.
//! - **Two-tone icons.** An icon's outline reads in its control's ink; its fill layer in `icon.fill` (pale blue) or the
//!   family's tint (`icon.fill_good`, `icon.fill_warm`, `icon.fill_bad`), `icon.fill_disabled` while disabled.
//! - **Compact metrics.** Controls are 24 points high and rows 22; dialogs keep a 20-point margin; the type ramp is
//!   11 caption (ribbon labels), 12.5 label, 13 body, 14 title, 16 heading, 26 display.
//!
//! Colours go through `halopdf_theme::format::parse` and sizes through [`halopdf_theme::AppSizes::parse`], so every
//! `halopdf-ui` surface (ribbon, dialogs, panels, menus, the start screen) inherits them; app code draws with theme
//! tokens, never literal colours. The ribbon's own metrics, which are no theme token, are [`RIBBON_LOOK`].

use std::sync::{Arc, OnceLock};

use halopdf_menu::ribbon::RibbonLook;
use halopdf_theme::{AppSizes, ThemeDef};
use halopdf_ui::docking::DockHeaderLook;

/// The ribbon's own metrics, which no theme token holds: large icons 26 points and small ones 16, menu arrows as small
/// triangles in 10 points, the shown tab's underline 2 points high, small buttons 20 points high (three rows on a
/// 20-point pitch, two on 28, `halopdf_menu::ribbon::small_rows`), and the body as a white card with untitled groups
/// whose large buttons keep two caption lines for their names.
pub const RIBBON_LOOK: RibbonLook = RibbonLook::new(26, 16).arrow(10).tabs(2).row(20).card(2);

/// The title bar's quick access buttons: flat, with icons 16 points square, the size their drawings are made for.
pub(crate) const QUICK_ACCESS_LOOK: RibbonLook = RibbonLook::new(0, 16);

/// The panes' title rows: 40 points high, as the title bar, their buttons 28 points square with icons of 16.
const PANE_LOOK: DockHeaderLook = DockHeaderLook::new(40, 28, 16);

/// The root values every HaloPDF surface starts from in `mode`: the Crystal theme and sizes at the comfortable
/// density, and HaloPDF's looks over the framework's defaults. The app adds the language's direction, the interface
/// scale, the wheel and the day (`HaloPdfApp::root_env`); a component sample or test uses it as it is.
pub fn app_root_env(mode: halopdf_theme::ModeChoice) -> halopdf_ui::runtime::env::RootEnv {
    let mut root = halopdf_ui::runtime::env::RootEnv::new().mode(mode).density(halopdf_theme::Size::Comfortable);
    if let Some(crystal) = crystal_theme() {
        root = root.library_theme(crystal);
    } else if let Ok(theme) = halopdf_theme::ThemeId::parse("craft.graphite") {
        root.set_theme(theme);
    }
    root.sizes = crystal_sizes();
    // Every parameter dialog lays out as a document dialog: inline captions, shaded groups, buttons across the foot.
    root.values.set(halopdf_ui::patterns::form_dialogs::DialogLayout(halopdf_ui::patterns::form_dialogs::ParamLayout::Document));
    // HaloPDF's looks, opt-in over the framework's defaults: the pop-up button's up and down arrows, shrinking document
    // tabs with the modified dot, the theme's page insets and the note pop-up's flat Reply button. Cancel keeps the
    // plain light grey button beside the accented default, as a document app's dialogs show it.
    root.values
        .set(halopdf_ui::controls::disclosure::DropdownArrow::UpDown)
        .set(halopdf_ui::tabs::DocumentTabLook::Shrinking)
        .set(halopdf_pages::ui::PageInsets::Theme)
        .set(halopdf_review::ui::thread::NoteReplyLook::Flat)
        .set(PANE_LOOK);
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
    "control.well": "#ffffff",
    "control.fill": "#e8e8eb",
    "control.fill_hover": "#dfdfe3",
    "control.fill_pressed": "#d4d4d9",
    "icon.fill": "#a9cbf2",
    "icon.fill_good": "#9fd6ab",
    "icon.fill_warm": "#f7c879",
    "icon.fill_bad": "#f3a7a7",
    "icon.fill_disabled": "#e4e4e8",
    "line.border": "#ffffff",
    "line.dialog": "#b9b9c2",
    "line.control_edge": "#c9c9d0",
    "line.divider": "#e1e1e6",
    "line.focus": "#c8323c",
    "state.hover": "#ededf0",
    "state.pressed": "#e2e2e6",
    "state.selected": "#d4d4da",
    "state.selected_hover": "#cacad1",
    "state.disabled_fill": "#f3f3f5",
    "surface.background": "#efeff1",
    "surface.canvas": "#e5e5e8",
    "surface.chrome": "#efeff1",
    "surface.panel": "#ffffff",
    "surface.raised": "#ffffff",
    "surface.sunken": "#f3f3f5",
    "surface.shadow": "#1c1c261a",
    "surface.dialog_shadow": "#1c1c2659",
    "text.faint": "#696973",
    "text.muted": "#55555f",
    "text.normal": "#1c1c21",
    "text.on_accent": "#ffffff",
    "text.on_selected": "#1c1c21"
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
    "control.well": "#38383d",
    "control.fill": "#3a3a3f",
    "control.fill_hover": "#444449",
    "control.fill_pressed": "#4f4f55",
    "icon.fill": "#2f5f97",
    "icon.fill_good": "#2f7a46",
    "icon.fill_warm": "#9a6a1e",
    "icon.fill_bad": "#9c3c40",
    "icon.fill_disabled": "#38383d",
    "line.border": "#2b2b2f",
    "line.dialog": "#686872",
    "line.control_edge": "#4a4a51",
    "line.divider": "#3a3a40",
    "line.focus": "#e04b56",
    "state.hover": "#36363b",
    "state.pressed": "#404046",
    "state.selected": "#56565e",
    "state.selected_hover": "#606068",
    "state.disabled_fill": "#2f2f33",
    "surface.background": "#1e1e21",
    "surface.canvas": "#151517",
    "surface.chrome": "#1e1e21",
    "surface.panel": "#2b2b2f",
    "surface.raised": "#2b2b2f",
    "surface.sunken": "#333337",
    "surface.shadow": "#00000070",
    "surface.dialog_shadow": "#00000078",
    "text.faint": "#a2a2ac",
    "text.muted": "#b4b4bd",
    "text.normal": "#ededf0",
    "text.on_accent": "#ffffff",
    "text.on_selected": "#ededf0"
  }
}"##;

/// Crystal's sizes over the Comfortable set: soft radii, a short type ramp and a 4-point spacing rhythm.
const CRYSTAL_SIZES: &[u8] = br##"{
  "all": {},
  "compact": {},
  "comfortable": {
    "radius.button": 5.0,
    "radius.control": 5.0,
    "radius.surface": 9.0,
    "radius.window": 12.0,
    "typography.display.size": 26.0,
    "typography.display.line_height": 32.0,
    "typography.heading.size": 16.0,
    "typography.heading.line_height": 22.0,
    "typography.title.size": 14.0,
    "typography.title.line_height": 20.0,
    "typography.body.line_height": 19.0,
    "typography.label.size": 12.5,
    "typography.caption.size": 11.0,
    "typography.caption.line_height": 14.0,
    "space.gap.item": 10.0,
    "space.gap.section": 20.0,
    "space.gap.card_column": 16.0,
    "space.gap.card_row": 16.0,
    "space.pad.regular": 20.0,
    "space.pad.roomy": 28.0,
    "space.inset.screen": 28.0,
    "size.control.md": 24.0,
    "size.row.text": 22.0,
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
        .get_or_init(|| match halopdf_theme::format::parse(CRYSTAL_JSON) {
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

    /// Crystal's colours in light and dark at the standard contrast.
    fn crystal() -> [(halopdf_theme::Mode, halopdf_theme::Resolved); 2] {
        use halopdf_theme::{Appearance, Contrast, Mode, Size, TextSize};
        let def = crystal_theme().expect("the Crystal theme JSON must parse");
        [Mode::Light, Mode::Dark].map(|mode| {
            let appearance =
                Appearance { mode, contrast: Contrast::Standard, size: Size::Comfortable, text_size: TextSize::default(), reduced_motion: false };
            (mode, halopdf_theme::resolve_sized(&def, appearance, None, &crystal_sizes()))
        })
    }

    #[test]
    fn crystal_s_text_reads_on_every_ground_it_stands_on() {
        for (mode, resolved) in crystal() {
            let c = &resolved.tokens.color;
            let grounds = [
                ("background", c.surface.background),
                ("chrome", c.surface.chrome),
                ("panel", c.surface.panel),
                ("raised", c.surface.raised),
                ("sunken", c.surface.sunken),
                ("hover", c.state.hover),
                ("well", c.control.well),
            ];
            for (ink, color) in [("normal", c.text.normal), ("muted", c.text.muted), ("faint", c.text.faint)] {
                for (ground, fill) in grounds {
                    let ratio = halopdf_theme::contrast_ratio(color, fill);
                    assert!(ratio >= 4.5, "{mode:?}: {ink} text on {ground} is {ratio:.2}");
                }
            }
            for (name, ink, fill) in [
                ("a plain button", c.text.normal, c.control.fill),
                ("a pressed plain button", c.text.normal, c.control.fill_pressed),
                ("the default button", c.text.on_accent, c.accent.solid),
                ("a selected toggle", c.text.on_selected, c.state.selected),
                ("the shown tab", c.accent.text, c.surface.chrome),
            ] {
                let ratio = halopdf_theme::contrast_ratio(ink, fill);
                assert!(ratio >= 4.5, "{mode:?}: the text of {name} is {ratio:.2}");
            }
        }
    }

    /// A dialog can be told from what it covers, which is not dimmed: its edge from its own ground, from another dialog and
    /// from a page, and its shadow is darker than a menu's.
    #[test]
    fn a_dialog_stands_out_from_the_window_under_it() {
        for (mode, resolved) in crystal() {
            let c = &resolved.tokens.color;
            for (ground, under) in [("another dialog", c.surface.panel), ("a card of one", c.surface.sunken), ("the canvas", c.surface.canvas)] {
                let ratio = halopdf_theme::contrast_ratio(c.line.dialog, under);
                assert!(ratio >= 1.5, "{mode:?}: a dialog's edge on {ground} is {ratio:.2}");
            }
            let page = halopdf_theme::Rgba([255; 4]);
            let edge = [c.line.dialog, c.surface.panel].map(|side| halopdf_theme::contrast_ratio(side, page));
            assert!(edge.into_iter().fold(1.0, f64::max) >= 1.9, "{mode:?}: a dialog on a page: {edge:?}");
            assert!(c.surface.dialog_shadow.a() > c.surface.shadow.a(), "{mode:?}");
        }
    }

    /// A disabled control stands out less than an enabled one: its field from the window and from a dialog's grey card,
    /// its chosen segment or toggle from the window.
    #[test]
    fn a_disabled_control_is_fainter_than_an_enabled_one() {
        use halopdf_theme::contrast_ratio;
        for (mode, resolved) in crystal() {
            let tokens = &resolved.tokens;
            let c = &tokens.color;
            for (ground, under) in [("window", c.surface.background), ("card", c.surface.sunken)] {
                let (on, off) = (contrast_ratio(c.control.well, under), contrast_ratio(c.state.disabled_fill, under));
                assert!(off < on, "{mode:?}: on the {ground} a disabled field stands out {off:.3}, an enabled one {on:.3}");
            }
            let chosen = halopdf_theme::variant::disabled_fill_of(c.state.selected, tokens);
            let (on, off) = (contrast_ratio(c.state.selected, c.surface.background), contrast_ratio(chosen, c.surface.background));
            assert!(off < on && off > 1.05, "{mode:?}: a disabled chosen segment stands out {off:.3}, an enabled one {on:.3}");
        }
    }

    /// A disabled button's label is faint but still legible on its own fill, on the default button's too.
    #[test]
    fn a_disabled_button_s_label_can_still_be_read() {
        use halopdf_theme::variant::{Emphasis, Tone, VariantLook};
        for (mode, resolved) in crystal() {
            for (name, emphasis, tone) in [("plain", Emphasis::Plain, Tone::Neutral), ("default", Emphasis::Solid, Tone::Accent)] {
                let look = VariantLook::of(emphasis, tone, &resolved.tokens);
                let ratio = halopdf_theme::contrast_ratio(look.text.disabled, look.fill.disabled);
                assert!(ratio >= 2.5, "{mode:?}: the label of a disabled {name} button is {ratio:.2}");
            }
        }
    }
}
