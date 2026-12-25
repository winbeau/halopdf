//! What fonts are called. A PDF names them for programs (`STSongti-SC-Bold`); people know a Chinese or Japanese one by the name
//! its file has for their language (宋体-简).

use halopdf_engine::strip_subset_tag;

use crate::HaloPdfApp;

/// Fonts of Chinese documents that this computer may not have, each by how its name for programs starts, spaces and hyphens
/// left out. The longer of two that start alike comes first.
const KNOWN: [(&str, &str); 26] = [
    ("stsongtisc", "宋体-简"),
    ("stsongtitc", "宋体-繁"),
    ("stheitisc", "黑体-简"),
    ("stheititc", "黑体-繁"),
    ("stkaitisc", "楷体-简"),
    ("stkaititc", "楷体-繁"),
    ("pingfangsc", "苹方-简"),
    ("pingfangtc", "苹方-繁"),
    ("pingfanghk", "苹方-港"),
    ("hiraginosansgb", "冬青黑体简体中文"),
    ("microsoftyahei", "微软雅黑"),
    ("simsunextb", "宋体-ExtB"),
    ("nsimsun", "新宋体"),
    ("simsun", "宋体"),
    ("simhei", "黑体"),
    ("simkai", "楷体"),
    ("kaitigb2312", "楷体_GB2312"),
    ("fangsonggb2312", "仿宋_GB2312"),
    ("fangsong", "仿宋"),
    ("kaiti", "楷体"),
    ("dengxian", "等线"),
    ("stfangsong", "华文仿宋"),
    ("stxihei", "华文细黑"),
    ("stzhongsong", "华文中宋"),
    ("stkaiti", "华文楷体"),
    ("stsong", "华文宋体"),
];

/// The families of the Mac that Chinese is usually set in, for the list of fonts: text in simplified characters is what a reader
/// of them writes.
const USUAL: [&str; 5] = ["Songti SC", "Heiti SC", "Kaiti SC", "STFangsong", "Hiragino Sans GB"];

/// Whether the interface is in simplified Chinese.
fn simplified() -> bool {
    crate::i18n::current().code().eq_ignore_ascii_case("zh-hans")
}

/// Which of a font's names `names`, each with its language, is in that of the interface.
fn in_interface<'n>(names: impl Iterator<Item = (Option<&'n str>, &'n str)> + Clone) -> Option<&'n str> {
    let code = crate::i18n::current().code().to_ascii_lowercase();
    let own: &[&str] = match code.as_str() {
        "zh-hans" => &["zh-hans", "zh-cn", "zh-sg"],
        "zh-hant" => &["zh-hant", "zh-tw", "zh-hk", "zh-mo"],
        "ja" => &["ja", "ja-jp"],
        "ko" => &["ko", "ko-kr"],
        _ => return None,
    };
    let tag = |language: Option<&str>| language.map(|l| l.replace('_', "-").to_ascii_lowercase());
    own.iter().find_map(|wanted| names.clone().find(|(language, _)| tag(*language).as_deref() == Some(*wanted))).map(|(_, name)| name)
}

/// The family of the font a PDF calls `name`, as the interface names it, and its style where it is not the plain one. `None` for
/// a font that has no name in that language.
fn named(app: &HaloPdfApp, name: &str) -> Option<(String, Option<String>)> {
    let name = strip_subset_tag(name);
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(face) = app.document_fonts.as_ref().and_then(|fonts| fonts.catalog.by_postscript_name(name)) {
        let names = face.localized_families.iter().map(|n| (n.language.as_deref(), n.name.as_str()));
        if let Some(family) = in_interface(names) {
            let plain = face.style.is_empty() || face.style.eq_ignore_ascii_case("Regular");
            return Some((family.to_owned(), (!plain).then(|| face.style.clone())));
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = app;
    if !simplified() {
        return None;
    }
    let key: String = name.chars().filter(|c| !matches!(c, ' ' | '-' | '_' | ',')).flat_map(char::to_lowercase).collect();
    let (start, family) = KNOWN.iter().find(|(start, _)| key.starts_with(start))?;
    let bold = key.get(start.len()..).is_some_and(|rest| rest.contains("bold"));
    Some(((*family).to_owned(), bold.then(|| "Bold".to_owned())))
}

/// What the font box calls the font `name`: its family.
pub(super) fn family(app: &HaloPdfApp, name: String) -> String {
    named(app, &name).map_or(name, |(family, _)| family)
}

/// What the list of a page's fonts calls the font `name`: its family, and its style, which tells two of one family apart.
pub(super) fn face(app: &HaloPdfApp, name: String) -> String {
    match named(app, &name) {
        Some((family, Some(style))) => format!("{family} {}", crate::i18n::t(&style)),
        Some((family, None)) => family,
        None => name,
    }
}

/// The families Chinese is usually set in that are installed, each with its name in the interface. They stand above the list of
/// all fonts, which goes by the names: there the font for traditional characters (黑体-繁) comes before the one for simplified
/// (黑体-简).
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn usual(installed: &crate::files::InstalledFonts) -> Vec<(String, String)> {
    usual_of(|family| {
        installed.files.iter().find(|file| file.family == family)?;
        Some(installed.catalog.styles(family).into_iter().flat_map(|face| face.localized_families).collect())
    })
}

/// [`usual`], where `installed` has the names of a family in other languages if the computer has it.
#[cfg(not(target_arch = "wasm32"))]
fn usual_of(installed: impl Fn(&str) -> Option<Vec<halopdf_font_catalog::LocalizedName>>) -> Vec<(String, String)> {
    if !simplified() {
        return Vec::new();
    }
    let named = |family: &&str| {
        let names = installed(family)?;
        let own = in_interface(names.iter().map(|n| (n.language.as_deref(), n.name.as_str()))).unwrap_or(family).to_owned();
        Some(((*family).to_owned(), own))
    };
    USUAL.iter().filter_map(named).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_font_goes_by_its_name_in_the_language_of_the_interface() {
        let app = HaloPdfApp::for_unit_tests();
        let names = ["ABCDEF+STSongti-SC-Regular", "STSongti-SC-Bold", "SimSun,Bold", "SimSun", "STHeitiSC-Medium", "Helvetica", "STSongti-SC"];
        let shown = |app: &HaloPdfApp| names.map(|name| (family(app, name.to_owned()), face(app, name.to_owned())));
        crate::i18n::set_current(crate::i18n::Lang::from_code("zh-hans").unwrap());
        let bold = crate::i18n::t("Bold").to_owned();
        let zh = shown(&app);
        crate::i18n::set_current(crate::i18n::Lang::EN);
        let own = |family: &str| (family.to_owned(), family.to_owned());
        let heavy = |family: &str| (family.to_owned(), format!("{family} {bold}"));
        assert_eq!(zh, [own("宋体-简"), heavy("宋体-简"), heavy("宋体"), own("宋体"), own("黑体-简"), own("Helvetica"), own("宋体-简")]);
        assert_eq!(shown(&app)[1], own("STSongti-SC-Bold"), "an interface in English says what the file does");
    }

    /// 黑体 typed into the font box offered the font for traditional characters, which comes first by its name.
    #[test]
    fn the_usual_chinese_fonts_are_those_for_simplified_characters() {
        let named = |language: &str, name: &str| halopdf_font_catalog::LocalizedName { language: Some(language.into()), name: name.into() };
        let installed = |family: &str| match family {
            "Heiti SC" => Some(vec![named("zh-TW", "黑體-簡"), named("zh-CN", "黑体-简")]),
            "Heiti TC" => Some(vec![named("zh-TW", "黑體-繁"), named("zh-CN", "黑体-繁")]),
            "STFangsong" => Some(Vec::new()),
            _ => None,
        };
        crate::i18n::set_current(crate::i18n::Lang::from_code("zh-hans").unwrap());
        let zh = usual_of(installed);
        crate::i18n::set_current(crate::i18n::Lang::EN);
        assert_eq!(zh, [("Heiti SC".to_owned(), "黑体-简".to_owned()), ("STFangsong".to_owned(), "STFangsong".to_owned())]);
        assert!(usual_of(installed).is_empty(), "only for an interface in Chinese");
    }
}
