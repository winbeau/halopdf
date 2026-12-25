//! The interface fonts: HaloPDF's own faces and the craft-fonts input, handed to the framework's
//! font stack, which orders the scripts, installs the faces and loads installed system fonts on
//! demand.

use std::sync::{Arc, LazyLock};

use craft::ui::fonts::{CjkRows, Emoji, Family, FontCandidates, FontRef, I18nScripts, NoCandidates, SEMIBOLD, SystemCandidates, UiFonts, noto_emoji};
use egui::epaint::text::{FallbackAlign, FontData, FontTweak, HintingTarget, SmoothHinting};

use crate::i18n::{LANGUAGES, Lang};

/// The family of the medium-weight interface face.
const MEDIUM: &str = "medium";

/// Maps a language to the scripts it is written in, from halopdf-i18n's table.
static SCRIPTS: I18nScripts = I18nScripts;

/// The platform whose font rules apply; a parameter so a test can compare them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FontPolicyPlatform {
    Windows,
    Other,
}

fn current_platform() -> FontPolicyPlatform {
    if cfg!(target_os = "windows") { FontPolicyPlatform::Windows } else { FontPolicyPlatform::Other }
}

/// The tweak of the app's own face `name`: on Windows JetBrains Mono renders without symmetric
/// smoothing, which keeps its vertical stems sharp at low pixel densities.
fn primary_tweak(platform: FontPolicyPlatform, name: &str) -> FontTweak {
    let mut tweak = FontTweak::default();
    if platform == FontPolicyPlatform::Windows && name == "JetBrainsMono" {
        tweak.hinting_target = HintingTarget::Smooth(SmoothHinting { symmetric_rendering: false, ..SmoothHinting::default() });
    }
    tweak
}

/// `data` with its glyphs placed on the row's baseline (#1676). epaint otherwise centres a
/// fallback face's line box on the primary's, so a face with different metrics sits higher or
/// lower than the Latin beside it. `FallbackAlign::Baseline` positions every face's glyphs from
/// the primary face's ascent.
pub fn on_interface_baseline(mut data: FontData) -> FontData {
    data.tweak.fallback_align = FallbackAlign::Baseline;
    data
}

fn own_face(platform: FontPolicyPlatform, name: &str, bytes: &'static [u8]) -> FontData {
    FontData::from_static(bytes).tweak(primary_tweak(platform, name))
}

/// The interface font stack for `lang`: Inter and JetBrains Mono first, then the craft-fonts faces
/// (none without `CRAFT_FONTS_DIR`) and installed system fonts on demand, unless
/// `HALOPDF_SYSTEM_FONTS=0`. Install it with [`UiFonts::install`] when the language changes.
pub fn ui_fonts(lang: Lang) -> UiFonts<'static> {
    let platform = current_platform();
    let proportional = FontRef::proportional();
    let monospace = FontRef::monospace();
    let medium = FontRef::named(MEDIUM);
    let semibold = FontRef::named(SEMIBOLD);
    // Typed signatures in the pad and the lists: in the fonts they are placed in, in the same order.
    let signature = FontRef::signature();
    let codes: Vec<&str> = LANGUAGES.iter().map(|l| l.code).collect();
    let system_fonts_off = std::env::var_os("HALOPDF_SYSTEM_FONTS").is_some_and(|v| v == "0");
    let mut emoji = Emoji::default();
    emoji.monochrome = noto_emoji();
    let mut fonts = UiFonts::new(&SCRIPTS)
        .app_face("JetBrainsMono", own_face(platform, "JetBrainsMono", JETBRAINS_MONO), std::slice::from_ref(&monospace))
        .app_face("DancingScript", FontData::from_static(halopdf_fonts::DANCING_SCRIPT), std::slice::from_ref(&signature))
        .app_face("Inter", own_face(platform, "Inter", halopdf_fonts::INTER_REGULAR), &[proportional.clone(), monospace.clone(), signature.clone()])
        .app_face("Inter-Medium", own_face(platform, "Inter-Medium", INTER_MEDIUM), std::slice::from_ref(&medium))
        .app_face("Inter-SemiBold", own_face(platform, "Inter-SemiBold", INTER_SEMIBOLD), std::slice::from_ref(&semibold))
        .family(Family::named(MEDIUM).weight(500))
        .family(Family::named(SEMIBOLD).weight(600))
        // As production's default fonts, with no system face: Hack draws the triangles and arrows (▸, ⇧) that
        // Inter and JetBrains Mono lack in every family, the weighted ones included, and Noto Emoji the check mark
        // and other text symbols.
        .egui_face("Hack", &[proportional.clone(), monospace.clone(), medium.clone(), semibold.clone()])
        .emoji(emoji)
        .craft_faces(halopdf_fonts::CRAFT_FONTS)
        .languages(&codes)
        .ui_language(lang.code())
        .cjk_rows(CjkRows::Grow);
    if let Some(kai) = halopdf_fonts::signature_kai() {
        let mut data = on_interface_baseline(FontData::from_static(kai.bytes));
        data.index = kai.index;
        fonts = fonts.app_face("SignatureKai", data, std::slice::from_ref(&signature));
    }
    #[cfg(target_os = "macos")]
    if !system_fonts_off {
        for preload in macos_eager_ui_faces() {
            let targets: Vec<FontRef> = if preload.bold {
                vec![medium.clone(), semibold.clone()]
            } else {
                vec![proportional.clone(), monospace.clone(), medium.clone(), semibold.clone()]
            };
            let mut data = on_interface_baseline(FontData::from_static(preload.bytes));
            data.index = preload.index;
            fonts = fonts.app_face(preload.name, data, &targets);
        }
    }
    let fonts = match os_locale() {
        Some(locale) => fonts.os_locale(&locale),
        None => fonts,
    };
    if system_fonts_off { fonts.on_demand(Arc::new(NoCandidates)) } else { fonts.on_demand(Arc::new(MacAwareSystemCandidates)) }
}

/// System-font candidate provider that augments `halopdf-ui`'s `SystemCandidates` with modern macOS
/// font locations (including `FontServices.framework/.../Reserved/PingFangUI.ttc`, `STHeiti Medium.ttc`,
/// `Supplemental/Songti.ttc`, `CJKSymbolsFallback.ttc`, and user `~/Library/Fonts`).
struct MacAwareSystemCandidates;

impl FontCandidates for MacAwareSystemCandidates {
    fn files(&self, script: &str, han: Option<craft::i18n::Han>) -> Vec<std::path::PathBuf> {
        let mut out = Vec::new();
        #[cfg(target_os = "macos")]
        {
            use std::path::PathBuf;
            let mut push_if_file = |p: PathBuf| {
                if p.is_file() && !out.contains(&p) {
                    out.push(p);
                }
            };
            if matches!(script, "Hani" | "Kana" | "Hang" | "Bopo") {
                push_if_file(PathBuf::from("/System/Library/Fonts/Hiragino Sans GB.ttc"));
                push_if_file(PathBuf::from("/System/Library/Fonts/STHeiti Medium.ttc"));
                push_if_file(PathBuf::from("/System/Library/Fonts/STHeiti Light.ttc"));
                push_if_file(PathBuf::from("/System/Library/Fonts/Supplemental/Songti.ttc"));
                push_if_file(PathBuf::from("/System/Library/PrivateFrameworks/FontServices.framework/Versions/A/Resources/Reserved/PingFangUI.ttc"));
                push_if_file(PathBuf::from("/System/Library/Fonts/CJKSymbolsFallback.ttc"));
                push_if_file(PathBuf::from("/System/Library/Fonts/Supplemental/Arial Unicode.ttf"));
                if let Some(home) = std::env::var_os("HOME") {
                    let user_dir = PathBuf::from(home).join("Library/Fonts");
                    for name in ["方正黑体_GBK.TTF", "方正仿宋_GBK.TTF", "方正小标宋_GBK.TTF", "方正楷体_GBK.TTF"] {
                        push_if_file(user_dir.join(name));
                    }
                }
            }
        }
        for path in SystemCandidates.files(script, han) {
            if !out.contains(&path) {
                out.push(path);
            }
        }
        out
    }

    fn covers(&self, data: &[u8], c: char) -> Option<u32> {
        SystemCandidates.covers(data, c)
    }

    fn pending(&self) -> bool {
        SystemCandidates.pending()
    }

    fn wake_when_ready(&self, wake: craft::host::Wake) {
        SystemCandidates.wake_when_ready(wake);
    }
}

#[cfg(target_os = "macos")]
struct EagerMacFace {
    name: &'static str,
    bytes: &'static [u8],
    index: u32,
    bold: bool,
}

/// Preload core static macOS CJK and symbol faces once so Chinese/Japanese/Korean UI text,
/// bookmarks, tabs, filenames, and the language picker render crisply on the very first frame
/// without hitting `OnDemandFonts`'s 256-char scan cap or single-face-per-`.ttc` limit.
#[cfg(target_os = "macos")]
fn macos_eager_ui_faces() -> &'static [EagerMacFace] {
    static LOADED: LazyLock<Vec<EagerMacFace>> = LazyLock::new(|| {
        let mut out = Vec::new();
        // Hiragino Sans GB: W6 (face 2) for the medium and semibold families, and W3 (face 0) as a fallback after
        // the regular face below. One leaked buffer serves both, so the 23 MiB file is read once.
        let mut hiragino: Option<&'static [u8]> = None;
        if let Ok(bytes) = std::fs::read("/System/Library/Fonts/Hiragino Sans GB.ttc") {
            let leaked: &'static [u8] = Box::leak(bytes.into_boxed_slice());
            if skrifa::FontRef::from_index(leaked, 2).is_ok() {
                out.push(EagerMacFace { name: "MacHiraginoGB-Bold", bytes: leaked, index: 2, bold: true });
            }
            hiragino = Some(leaked);
        }
        // A face file read once and kept for the process, when it holds face `index`.
        let load = |path: &str, index: u32| -> Option<&'static [u8]> {
            let meta = std::fs::metadata(path).ok()?;
            if !meta.is_file() || meta.len() > (96 << 20) {
                return None;
            }
            let bytes = std::fs::read(path).ok()?;
            skrifa::FontRef::from_index(&bytes, index).ok()?;
            Some(Box::leak(bytes.into_boxed_slice()))
        };
        let add = |out: &mut Vec<EagerMacFace>, name: &'static str, path: &str, index: u32, bold: bool| {
            if let Some(bytes) = load(path, index) {
                out.push(EagerMacFace { name, bytes, index, bold });
            }
        };
        // The regular face: Heiti SC Medium, a Regular (400) weight with sturdier stems than Hiragino's W3, which egui
        // draws too light beside Inter (it rasterises without the stem darkening macOS applies). It covers Simplified
        // and Traditional Chinese, U+3007 〇 and rare Han.
        add(&mut out, "MacSTHeiti-SC", "/System/Library/Fonts/STHeiti Medium.ttc", 1, false);
        if let Some(leaked) = hiragino.filter(|bytes| skrifa::FontRef::from_index(bytes, 0).is_ok()) {
            out.push(EagerMacFace { name: "MacHiraginoGB", bytes: leaked, index: 0, bold: false });
        }
        // Korean & Japanese kana/symbols coverage.
        add(&mut out, "MacAppleSDGothic", "/System/Library/Fonts/AppleSDGothicNeo.ttc", 0, false);
        add(&mut out, "MacCJKSymbols", "/System/Library/Fonts/CJKSymbolsFallback.ttc", 0, false);
        add(&mut out, "MacAppleSymbols", "/System/Library/Fonts/Apple Symbols.ttf", 0, false);
        out
    });
    LOADED.as_slice()
}

const INTER_MEDIUM: &[u8] = include_bytes!("../../../assets/fonts/Inter-Medium.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf");
const JETBRAINS_MONO: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf");

/// The OS locale tag, which orders the regional Han faces when the interface language has none.
#[cfg(not(target_arch = "wasm32"))]
fn os_locale() -> Option<String> {
    static LOCALE: LazyLock<Option<String>> = LazyLock::new(|| {
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()))
            .or_else(macos_apple_language)
    });
    LOCALE.clone()
}

#[cfg(target_os = "macos")]
fn macos_apple_language() -> Option<String> {
    let out = std::process::Command::new("/usr/bin/defaults").args(["read", "-g", "AppleLanguages"]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().find_map(|line| {
        let trimmed = line.trim().trim_end_matches(',').trim_matches('"');
        (!trimmed.is_empty() && trimmed != "(" && trimmed != ")").then(|| trimmed.to_owned())
    })
}

#[cfg(not(target_os = "macos"))]
#[cfg(not(target_arch = "wasm32"))]
fn macos_apple_language() -> Option<String> {
    None
}

#[cfg(target_arch = "wasm32")]
fn os_locale() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use egui::epaint::text::{FontDefinitions, Fonts, TextOptions};
    use egui::{Color32, FontFamily, FontId};

    use super::*;

    fn layout(defs: FontDefinitions, family: FontFamily, size: f32, ppp: f32, text: &str) -> Vec<(char, f32, f32)> {
        let mut fonts = Fonts::new(TextOptions::default(), defs);
        let galley = fonts.with_pixels_per_point(ppp).layout_no_wrap(text.to_owned(), FontId::new(size, family), Color32::WHITE);
        galley.rows.iter().flat_map(|row| row.glyphs.iter().map(|g| (g.chr, g.pos.x, g.pos.y))).collect()
    }

    fn baselines(fallback: FontData, size: f32, text: &str) -> Vec<f32> {
        let mut defs = FontDefinitions::empty();
        defs.font_data.insert("Inter".to_owned(), Arc::new(FontData::from_static(halopdf_fonts::INTER_REGULAR)));
        defs.font_data.insert("fallback".to_owned(), Arc::new(fallback));
        defs.families.insert(FontFamily::Proportional, vec!["Inter".to_owned(), "fallback".to_owned()]);
        layout(defs, FontFamily::Proportional, size, 1.0, text).into_iter().map(|(_, _, y)| y).collect()
    }

    fn mono_fonts(platform: FontPolicyPlatform) -> FontDefinitions {
        let mut defs = FontDefinitions::empty();
        defs.font_data.insert("JetBrainsMono".to_owned(), Arc::new(own_face(platform, "JetBrainsMono", JETBRAINS_MONO)));
        defs.families.insert(FontFamily::Monospace, vec!["JetBrainsMono".to_owned()]);
        defs
    }

    #[test]
    fn fallback_faces_share_the_interface_baseline() {
        // Dancing Script's metrics differ from Inter's the way a Chinese face's do (by 0.044 em),
        // and it has letters Inter doesn't (Ǆ), which egui then takes from it.
        let dancing: &'static [u8] = include_bytes!("../../../assets/fonts/DancingScript.ttf");
        let size = 100.0;
        // As egui lays it out by itself, Ǆ sits ~4 pt off H's baseline: the bug (#1676).
        let raw = baselines(FontData::from_static(dancing), size, "HǄ");
        assert!((raw[1] - raw[0]).abs() > 3.0, "the test fonts must differ: {raw:?}");
        let aligned = baselines(on_interface_baseline(FontData::from_static(dancing)), size, "HǄ");
        assert!((aligned[1] - aligned[0]).abs() <= 1.0, "{aligned:?}");
        assert_eq!(on_interface_baseline(FontData::from_static(dancing)).tweak.fallback_align, FallbackAlign::Baseline);
    }

    #[test]
    fn windows_hinting_changes_only_the_jetbrains_symmetric_rendering_field() {
        for name in ["Inter", "Inter-Medium", "Inter-SemiBold", "JetBrainsMono"] {
            assert_eq!(primary_tweak(FontPolicyPlatform::Other, name), FontTweak::default(), "non-Windows {name}");
            let windows = primary_tweak(FontPolicyPlatform::Windows, name);
            if name == "JetBrainsMono" {
                assert_eq!(
                    windows,
                    FontTweak {
                        hinting_target: HintingTarget::Smooth(SmoothHinting { symmetric_rendering: false, ..SmoothHinting::default() }),
                        ..FontTweak::default()
                    }
                );
            } else {
                assert_eq!(windows, FontTweak::default(), "Windows {name}");
            }
        }
    }

    #[test]
    #[ignore = "measurement probe against egui's rasteriser; run with --ignored when retuning the hinting"]
    fn windows_hinting_improves_low_dpi_mono_raster_without_changing_layout_or_coverage() {
        // The raster sharpness itself is a visual measure; what must hold is that the layout the
        // hinting leaves alone is identical, whatever the density.
        for ppp in [1.0, 1.25, 1.5, 2.0] {
            for size in [11.0, 13.0, 16.0] {
                for text in ["fn main() { 0Oo1lI }", "Ünïcode ѝ", "0123456789 {}[]()"] {
                    let a = layout(mono_fonts(FontPolicyPlatform::Other), FontFamily::Monospace, size, ppp, text);
                    let b = layout(mono_fonts(FontPolicyPlatform::Windows), FontFamily::Monospace, size, ppp, text);
                    assert_eq!(a, b, "{size} pt, {ppp} ppp, {text:?}");
                }
            }
        }
    }
}
