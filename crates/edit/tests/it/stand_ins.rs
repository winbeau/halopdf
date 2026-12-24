//! The font new Chinese characters are drawn in: the paragraph's own if it is installed, else one
//! that looks like it, else a bundled Chinese one.

use std::path::Path;
use std::process::Command;

use halopdf_cos::{Document, Object};
use halopdf_edit::{BlockStyle, rewrite_block};

use crate::title_edits::page;

const TITLE: &str = "BT /T0 24 Tf 1 0 0 1 72 700 Tm <0102> Tj ET";

/// What an edit of a title in `font`, which has the characters 城市 only, to `text` says it used,
/// and the names of the fonts it added.
fn retitled(font: &str, text: &str) -> (Option<String>, Vec<String>) {
    let mut doc = page(TITLE, &[(font, "城市")]);
    let told = rewrite_block(&mut doc, 0, 0, Some(text), &BlockStyle::default()).unwrap().substituted;
    (told, added(&doc))
}

fn added(doc: &Document) -> Vec<String> {
    let page = halopdf_model::pages(doc).swap_remove(0);
    let within = |object: &Object, key: &[u8]| match &*doc.resolve(object) {
        Object::Dict(dict) => dict.get(key).cloned(),
        _ => None,
    };
    let fonts = within(page.dict.get(b"Resources").unwrap(), b"Font").unwrap();
    let Object::Dict(fonts) = &*doc.resolve(&fonts) else { panic!("no fonts") };
    let mut names = Vec::new();
    for (name, font) in fonts.iter() {
        if name.starts_with(b"PC") {
            let descriptor = within(font, b"FontDescriptor").unwrap();
            let Object::Name(name) = within(&descriptor, b"FontName").unwrap() else { panic!("no font name") };
            names.push(String::from_utf8_lossy(&name).into_owned());
        }
    }
    names
}

/// Letters a bold title's font hasn't got are as bold as the others, also from a face that has no bold: they came in its
/// regular one. Those of a title that isn't bold stay as they are.
#[test]
fn letters_typed_into_a_bold_title_are_bold() {
    if no_bundled_fonts() {
        return;
    }
    for (font, name, bold) in [
        ("AAAAAA+STSongti-SC-Bold", "LXGWWenKaiLite-Bold", true),
        ("AAAAAA+SimHei,Bold", "LXGWWenKaiLite-Bold", true),
        ("AAAAAA+STSongti-SC-Regular", "LXGWWenKaiLite-Regular", false),
    ] {
        for text in ["城市年报", "城年市"] {
            let (_, fonts) = retitled(font, text);
            assert_eq!(fonts, [name], "{font} {text}");
            let mut doc = page(TITLE, &[(font, "城市")]);
            rewrite_block(&mut doc, 0, 0, Some(text), &BlockStyle::default()).unwrap();
            let lines = halopdf_edit::text_lines(&doc, 0).unwrap();
            assert_eq!(lines.iter().map(|line| line.text.as_str()).collect::<String>().trim(), text);
            assert!(lines.iter().all(|line| line.bold == bold), "{font} {text}: {:?}", lines.iter().map(|l| (&l.text, l.bold)).collect::<Vec<_>>());
        }
    }
}

fn no_bundled_fonts() -> bool {
    let none = halopdf_fonts::CRAFT_FONTS.is_empty();
    if none {
        eprintln!("skipping: built without craft-fonts (set CRAFT_FONTS_DIR)");
    }
    none
}

#[test]
fn text_in_a_chinese_font_takes_the_bundled_chinese_face() {
    if no_bundled_fonts() {
        return;
    }
    // 年 is in the Japanese faces too, so it came in one of those, and 年报 in the Chinese one.
    let (told, fonts) = retitled("AAAAAA+STHeitiSC-Medium", "城市年");
    assert_eq!((told.is_some(), fonts), (true, vec!["LXGWWenKaiLite-Regular".to_owned()]));
    let (told, fonts) = retitled("AAAAAA+STHeitiSC-Medium", "城市年报");
    assert_eq!((told.is_some(), fonts), (true, vec!["LXGWWenKaiLite-Regular".to_owned()]));
    // With kana the text is Japanese, whatever its font.
    let (_, fonts) = retitled("AAAAAA+STHeitiSC-Medium", "城市の年");
    assert_eq!(fonts, ["BIZUDPGothic-Regular"]);
    let (_, fonts) = retitled("AAAAAA+RyuminPro-Light", "城市年");
    assert_eq!(fonts, ["BIZUDPGothic-Regular"], "and a Japanese font keeps to the Japanese faces");
}

const CHILD: &str = "HALOPDF_TEST_INSTALLED_FONTS";

/// What is installed is looked up once for the whole process, so this runs in one of its own, with
/// a home folder that has the font.
#[test]
fn an_installed_font_draws_what_is_added_to_text_set_in_it() {
    if no_bundled_fonts() || !cfg!(target_os = "macos") {
        return;
    }
    let home = std::env::temp_dir().join(format!("halopdf-stand-ins-{}", std::process::id()));
    std::fs::create_dir_all(home.join("Library/Fonts")).unwrap();
    install(&home.join("Library/Fonts/test.ttf"), "HalopdfTestHei-Regular");
    for allowed in ["1", "0"] {
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "stand_ins::with_the_font_installed", "--nocapture"])
            .env(CHILD, allowed)
            .env("HALOPDF_SYSTEM_FONTS", allowed)
            .env("HOME", &home)
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&child.stdout);
        assert!(child.status.success() && out.contains("1 passed"), "{allowed}: {out}{}", String::from_utf8_lossy(&child.stderr));
    }
    std::fs::remove_dir_all(home).unwrap();
}

/// The bundled Chinese face under another name of the same length.
fn install(path: &Path, name: &str) {
    const OWN: &str = "LXGWWenKaiLite-Regular";
    let face = halopdf_fonts::CRAFT_FONTS.iter().find(|f| f.has_script("Hans")).unwrap();
    let mut bytes = face.bytes.to_vec();
    assert_eq!(OWN.len(), name.len());
    let wide = |s: &str| s.encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<u8>>();
    for (own, new) in [(wide(OWN), wide(name)), (OWN.as_bytes().to_vec(), name.as_bytes().to_vec())] {
        while let Some(at) = bytes.windows(own.len()).position(|w| w == own) {
            bytes[at..at + own.len()].copy_from_slice(&new);
        }
    }
    std::fs::write(path, bytes).unwrap();
}

/// The part of [`an_installed_font_draws_what_is_added_to_text_set_in_it`] in its own process;
/// started by itself it has nothing to do.
#[test]
fn with_the_font_installed() {
    let Some(allowed) = std::env::var_os(CHILD) else { return };
    let own = "HalopdfTestHei-Regular";
    assert_ne!(retitled("AAAAAA+HalopdfTestHei-Regular", "城市年报").1, [own], "not before the application asks for it");
    halopdf_fonts::installed::allow();
    let (told, fonts) = retitled("AAAAAA+HalopdfTestHei-Regular", "城市年报");
    if allowed == "1" {
        assert_eq!((told, fonts), (None, vec![own.to_owned()]), "its own font, so there is nothing to tell");
    } else {
        assert!(told.is_some() && fonts != [own], "HALOPDF_SYSTEM_FONTS=0: {told:?} {fonts:?}");
    }

    // Text of its own (an added text, a comment) has no font to match: an installed Hei face, which
    // every Mac has, or the bundled one.
    let hei = halopdf_fonts::installed::stand_ins("", false, false).first().map(|f| f.name());
    assert_eq!(hei.is_some(), allowed == "1", "{hei:?}");
    let drawn_by = |text: &str, c: char| {
        let plan = halopdf_fonts::CjkPlan::new(text, false, false);
        let cluster = plan.shape(&c.to_string()).unwrap().swap_remove(0);
        assert!(!halopdf_fonts::shaped_glyph(cluster.script, cluster.glyphs[0].0).unwrap().contours.is_empty(), "{c}");
        plan.face_of(c).and_then(halopdf_fonts::CjkFace::font).unwrap().name()
    };
    assert_eq!(drawn_by("欢迎", '欢'), hei.unwrap_or_else(|| "LXGW WenKai Lite Regular".into()));
    assert_eq!(drawn_by("日本の", '日'), "BIZ UDPGothic Regular", "with kana the text is Japanese");
}
