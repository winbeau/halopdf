//! Chinese in fields whose own font (Helvetica, WinAnsi) has none of it: drawn beside that font from the faces Add text
//! uses, so nothing shows as `?`, is marked, or is left to another viewer. A build without those faces keeps the text and
//! marks it, as the tests of characters no font has check.

use halopdf_fonts::pdf::Metrics;

use super::*;

/// Whether this build has the CJK faces.
fn faces() -> bool {
    let faces = halopdf_fonts::cjk_has('张');
    if !faces {
        eprintln!("skipping: built without craft-fonts (set CRAFT_FONTS_DIR)");
    }
    faces
}

/// A page with one widget per entry of `widgets` (its name, entries and rectangle), whose form has Helvetica and Times.
fn form_of(widgets: &[(&str, &str, [i32; 4])]) -> Document {
    let refs: String = (0..widgets.len()).map(|i| format!("{} 0 R ", 7 + i)).collect();
    let mut objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        format!("<< /Type /Page /Parent 2 0 R /Annots [{refs}] >>"),
        format!("<< /Fields [{refs}] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 5 0 R /TiRo 6 0 R >> >> >>"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman /Encoding /WinAnsiEncoding >>".into(),
    ];
    objs.extend(widgets.iter().map(|(name, entries, [x0, y0, x1, y1])| {
        format!("<< /Type /Annot /Subtype /Widget /T ({name}) {entries} /Rect [{x0} {y0} {x1} {y1}] /P 3 0 R >>")
    }));
    document(&objs)
}

/// What a widget's appearance shows: each piece of text with where it starts and its size, read back through its font's
/// own `/ToUnicode` or encoding.
fn shown(doc: &Document, w: &Widget) -> Vec<(f64, f64, f64, String)> {
    let wd = doc.get(w.obj).as_dict().cloned().unwrap();
    let n = wd.get(b"AP").unwrap().as_dict().unwrap().reference(b"N").expect("normal appearance stream");
    let Object::Stream(s) = &*doc.get(n) else { panic!() };
    let fonts = doc.dict(doc.dict(s.dict.get(b"Resources").unwrap()).unwrap().get(b"Font").unwrap()).unwrap();
    let (mut font, mut size, mut at, mut out) = (Metrics::fallback(), 0.0, (0.0, 0.0), Vec::new());
    for op in halopdf_content::parse(&s.decoded().unwrap()).ops {
        if op.is("Tf") {
            font = Metrics::from_dict(doc, &doc.dict(fonts.get(op.name(0).unwrap()).expect("a font of its own")).unwrap());
            size = op.num(1).unwrap();
        } else if op.is("Tm") {
            at = (op.num(4).unwrap(), op.num(5).unwrap());
        } else if op.is("Tj") {
            out.push((at.0, at.1, size, font.decode(&op.operands[0].as_string().unwrap().bytes)));
        }
    }
    out
}

/// The lines of [`shown`], each with where it starts, its baseline and its size.
fn lines(doc: &Document, name: &str) -> Vec<(f64, f64, f64, String)> {
    let mut out: Vec<(f64, f64, f64, String)> = Vec::new();
    for (x, y, size, text) in shown(doc, &field(&fields(doc), name).widgets[0]) {
        match out.last_mut().filter(|line| line.1 == y) {
            Some(line) => line.3.push_str(&text),
            None => out.push((x, y, size, text)),
        }
    }
    out
}

fn texts(doc: &Document, name: &str) -> Vec<String> {
    lines(doc, name).into_iter().map(|line| line.3).collect()
}

const TX: &str = "/FT /Tx /DA (/Helv 10 Tf 0 g)";

#[test]
fn chinese_a_field_font_lacks_is_drawn_and_read_back_whole() {
    if !faces() {
        return;
    }
    let mut doc = form_of(&[
        ("name", TX, [50, 700, 250, 720]),
        ("auto", "/FT /Tx /DA (/Helv 0 Tf 0 g)", [50, 660, 250, 680]),
        ("right", &format!("{TX} /Q 2"), [50, 620, 250, 640]),
        ("middle", &format!("{TX} /Q 1"), [50, 580, 250, 600]),
        ("turned", &format!("{TX} /MK << /R 90 >>"), [300, 500, 320, 700]),
        ("song", "/FT /Tx /DA (/TiRo 10 Tf 0 g)", [50, 540, 250, 560]),
    ]);
    let text = "合同编号：甲方（张三）2026 年";
    for name in ["name", "auto", "right", "middle", "turned", "song"] {
        set_value(&mut doc, name, &FieldValue::Text(text.into())).unwrap();
    }
    let doc = reopen(&doc);
    assert!(undrawn_fields(&doc).is_empty() && !need_appearances(&doc));
    for name in ["name", "auto", "right", "middle", "turned", "song"] {
        assert_eq!(field(&fields(&doc), name).value, [text]);
        assert_eq!(texts(&doc, name), [text], "{name}");
    }
    // Every Chinese character is an em wide, so where the line starts says how it is aligned.
    let start = |name: &str| lines(&doc, name)[0].0;
    let width = 198.0 - start("right");
    assert!(width > 130.0 && width < 150.0, "{width}");
    assert!((start("name") - 2.0).abs() < 1e-3 && (start("middle") - (200.0 - width) / 2.0).abs() < 1e-2);
    // The ink of a line is as far from the top of its box as from the bottom.
    for name in ["name", "auto", "turned"] {
        let (_, y, size, _) = lines(&doc, name)[0];
        let (below, above) = (y - 0.207 * size, 20.0 - (y + 0.88 * size));
        assert!((below - above).abs() < 1e-2 && below > 0.0, "{name}: {below} {above}");
    }
    let turned = doc.get(field(&fields(&doc), "turned").widgets[0].obj).as_dict().unwrap().get(b"AP").unwrap().as_dict().unwrap().reference(b"N");
    assert!(doc.get(turned.unwrap()).as_dict().unwrap().contains(b"Matrix"));
}

#[test]
fn chinese_wraps_between_characters_and_punctuation_never_starts_a_line() {
    if !faces() {
        return;
    }
    let mut doc =
        form_of(&[("note", &format!("{TX} /Ff 4096"), [50, 600, 154, 700]), ("auto", "/FT /Tx /DA (/Helv 0 Tf 0 g) /Ff 4096", [50, 500, 154, 540])]);
    // 100 pt inside: ten characters to a line.
    let text = "Name 甲方应当在合同签订之日起的三十日内，向乙方支付（人民币）全部款项。\n完";
    set_value(&mut doc, "note", &FieldValue::Text(text.into())).unwrap();
    set_value(&mut doc, "auto", &FieldValue::Text(text.into())).unwrap();
    let doc = reopen(&doc);
    let note = texts(&doc, "note");
    assert_eq!(note, ["Name 甲方应当在合同", "签订之日起的三十日", "内，向乙方支付（人民", "币）全部款项。", "完"]);
    let auto = lines(&doc, "auto");
    assert_eq!(auto.iter().map(|l| l.3.replace(' ', "")).collect::<String>(), text.replace([' ', '\n'], ""));
    assert!(auto[0].2 < 10.0 && auto.iter().all(|l| l.1 - 0.207 * l.2 > 0.0), "shrunk until its lines fit: {auto:?}");
}

#[test]
fn each_comb_cell_holds_one_chinese_character() {
    if !faces() {
        return;
    }
    let mut doc = form_of(&[
        ("comb", "/FT /Tx /DA (/Helv 0 Tf 0 g) /Ff 16777216 /MaxLen 10", [50, 700, 150, 725]),
        ("wide", "/FT /Tx /DA (/Helv 0 Tf 0 g) /Ff 16777216 /MaxLen 4", [50, 600, 150, 625]),
    ]);
    set_value(&mut doc, "comb", &FieldValue::Text("张三A1，北京".into())).unwrap();
    set_value(&mut doc, "wide", &FieldValue::Text("张三".into())).unwrap();
    let doc = reopen(&doc);
    let cells = shown(&doc, &field(&fields(&doc), "comb").widgets[0]);
    assert_eq!(cells.iter().map(|c| c.3.as_str()).collect::<Vec<_>>(), ["张", "三", "A", "1", "，", "北", "京"]);
    // The cells are 10 pt wide, so the automatic size, 12 pt by the height, is 10.
    for (i, (x, _, size, text)) in cells.iter().enumerate() {
        let cell = 10.0 * i as f64;
        assert!(*size <= 10.0 && *x >= cell - 1e-3 && *x < cell + 5.0, "{text} at {x}, {size} pt, in the cell from {cell}");
    }
    let (x, _, size, _) = shown(&doc, &field(&fields(&doc), "wide").widgets[0])[0].clone();
    assert!((size - 12.0).abs() < 1e-9 && (x - 6.5).abs() < 0.01, "as large as other text, in the middle of 25 pt: {x} {size}");
}

#[test]
fn chinese_choices_and_captions_are_drawn() {
    if !faces() {
        return;
    }
    let mut doc = form_of(&[
        ("city", "/FT /Ch /Ff 131072 /DA (/Helv 10 Tf 0 g) /Opt [[(bj) <FEFF53174EAC>] [(sh) <FEFF4E0A6D77>]]", [50, 700, 250, 720]),
        ("list", "/FT /Ch /DA (/Helv 10 Tf 0 g) /Opt [<FEFF53174EAC> (Paris) <FEFF4E0A6D77>]", [50, 600, 250, 680]),
    ]);
    set_value(&mut doc, "city", &FieldValue::Text("北京".into())).unwrap();
    set_value(&mut doc, "list", &FieldValue::Text("上海".into())).unwrap();
    let go = add_field(&mut doc, 0, [50.0, 50.0, 150.0, 80.0], &NewField::Button { caption: "提交 Send".into() }, Some("go")).unwrap();
    let doc = reopen(&doc);
    assert_eq!(field(&fields(&doc), "city").value, ["bj"]);
    assert_eq!(texts(&doc, "city"), ["北京"]);
    assert_eq!(texts(&doc, "list"), ["北京", "Paris", "上海"]);
    assert_eq!(texts(&doc, &go), ["提交 Send"]);
    assert!(undrawn_fields(&doc).is_empty() && !need_appearances(&doc));
    // The caption is in the middle of its button.
    let caption = &lines(&doc, &go)[0];
    let width = 2.0 * caption.2 + halopdf_fonts::helvetica_width(" Send", caption.2);
    assert!((caption.0 - (100.0 - width) / 2.0).abs() < 0.01, "{caption:?}");
}

/// A composite font of the form's own keeps the characters it has, and the faces draw only one its encoding can't name.
#[test]
fn a_forms_own_chinese_font_keeps_its_text() {
    if !faces() || !halopdf_fonts::cjk_has('𠀋') {
        return;
    }
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R] >>".into(),
        "<< /Fields [6 0 R] /DR << /Font << /CN 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type0 /BaseFont /STSong-Light /Encoding /UniGB-UCS2-H /DescendantFonts [<< /Type /Font /Subtype /CIDFontType0 /BaseFont /STSong-Light /CIDSystemInfo << /Registry (Adobe) /Ordering (GB1) /Supplement 4 >> >>] >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (cn) /DA (/CN 10 Tf 0 g) /Rect [50 600 200 615] /P 3 0 R >>".into(),
    ];
    let mut doc = document(&objs);
    let content = |doc: &Document| ap(doc, &field(&fields(doc), "cn").widgets[0]);
    set_value(&mut doc, "cn", &FieldValue::Text("签名".into())).unwrap();
    assert!(!content(&doc).contains("PCLa"), "{}", content(&doc));
    set_value(&mut doc, "cn", &FieldValue::Text("签𠀋名".into())).unwrap();
    let mixed = content(&doc);
    assert_eq!((mixed.matches("/CN 10 Tf").count(), mixed.matches("/PCLa1 10 Tf").count(), mixed.matches(" Tj").count()), (2, 1, 3), "{mixed}");
    assert!(undrawn_fields(&doc).is_empty());
}

/// The numbers of the streams that draw a widget's glyphs.
fn glyphs(doc: &Document, w: &Widget) -> Vec<u32> {
    let wd = doc.get(w.obj).as_dict().cloned().unwrap();
    let look = doc.dict(&Object::Ref(wd.get(b"AP").unwrap().as_dict().unwrap().reference(b"N").unwrap())).unwrap();
    let fonts = doc.dict(doc.dict(look.get(b"Resources").unwrap()).unwrap().get(b"Font").unwrap()).unwrap();
    let procs = fonts.iter().filter_map(|(_, font)| doc.dict(doc.dict(font)?.get(b"CharProcs")?));
    procs.flat_map(|procs| procs.iter().filter_map(|(_, glyph)| glyph.as_ref().map(|r| r.num)).collect::<Vec<_>>()).collect()
}

/// However many fields show a character, one at a time or together, before a save or after it, the file has its glyph once.
#[test]
fn fields_share_the_glyphs_they_draw() {
    if !faces() {
        return;
    }
    let names: Vec<String> = (0..60).map(|i| format!("f{i}")).collect();
    let widgets: Vec<(&str, &str, [i32; 4])> =
        names.iter().enumerate().map(|(i, name)| (name.as_str(), TX, [50, 10 * i as i32, 250, 10 * i as i32 + 12])).collect();
    let mut doc = form_of(&widgets);
    // Three characters each, of twenty in all, which one face has.
    let alphabet: Vec<char> = "山川日月水火木金土人大小中天地田西南北石".chars().collect();
    let value = |i: usize| -> String { (0..3).map(|k| alphabet[(i * 3 + k) % 20]).collect() };
    let filled = |range: std::ops::Range<usize>| range.map(|i| (names[i].clone(), FieldValue::Text(value(i)))).collect::<Vec<_>>();
    assert!(set_values(&mut doc, &filled(0..20)).unwrap().iter().all(Result::is_ok));
    for (name, value) in filled(20..40) {
        set_value(&mut doc, &name, &value).unwrap();
    }
    let mut doc = reopen(&doc);
    for (name, value) in filled(40..60) {
        set_value(&mut doc, &name, &value).unwrap();
    }
    let doc = reopen(&doc);
    let all = fields(&doc);
    let used: std::collections::BTreeSet<u32> = names.iter().flat_map(|name| glyphs(&doc, &field(&all, name).widgets[0])).collect();
    assert_eq!(used.len(), 20);
    for (i, name) in names.iter().enumerate() {
        assert_eq!(texts(&doc, name), [value(i)]);
    }
}

/// What a field that doesn't scroll takes while typing is what its appearance then shows without cutting it off.
#[test]
fn a_full_field_takes_as_much_chinese_as_it_draws() {
    if !faces() {
        return;
    }
    let doc = form_of(&[
        ("one", TX, [50, 700, 150, 720]),
        ("many", &format!("{TX} /Ff 4096"), [50, 640, 150, 680]),
        ("auto", "/FT /Tx /DA (/Helv 0 Tf 0 g) /Ff 4096", [50, 600, 150, 630]),
    ]);
    for name in ["one", "many", "auto"] {
        let mut doc = doc.clone();
        let f = field(&fields(&doc), name).clone();
        let room = appearance::text_box(&doc, &f, &f.widgets[0]);
        let pasted = "编号A：甲方（张三）与乙方签订本合同，双方各执一份。".repeat(40);
        let (kept, caret) = room.fitted_edit("", &pasted);
        assert_eq!(caret, kept.chars().count());
        assert!(caret > 6 && pasted.starts_with(&kept), "{name}: {kept}");
        let more: String = pasted.chars().take(caret + 1).collect();
        for (text, fits) in [(&kept, true), (&more, false)] {
            set_value(&mut doc, name, &FieldValue::Text(text.clone())).unwrap();
            let f = field(&fields(&doc), name).clone();
            assert_eq!(room.fits(text), fits, "{name}: {text}");
            assert_eq!(appearance::value_overflow(&doc, &f, &f.widgets[0]).is_none(), fits, "{name}: {text}");
        }
    }
}

/// A form that leaves its fields to the viewer (another program's, or one an earlier HaloPDF wrote question marks into)
/// shows their Chinese; a calculated value and a date with Chinese in its format do too.
#[test]
fn chinese_values_left_to_the_viewer_are_drawn() {
    if !faces() {
        return;
    }
    let mut doc = form_of(&[
        ("name", &format!("{TX} /V <FEFF5F204E09>"), [50, 700, 250, 720]),
        ("day", &format!("{TX} /AA << /F << /S /JavaScript /JS <FEFF{}> >> >>", utf16("AFDate_FormatEx(\"yyyy年m月d日\");")), [50, 660, 250, 680]),
    ]);
    set_value(&mut doc, "day", &FieldValue::Text("2026-12-24".into())).ok();
    ask_viewers_to_redraw(&mut doc).unwrap();
    let copy = with_field_appearances(&doc).expect("fields to draw");
    assert_eq!(texts(&copy, "name"), ["张三"]);
    if field(&fields(&doc), "day").value.is_empty() {
        return;
    }
    assert!(texts(&copy, "day").concat().contains('年'), "{:?}", texts(&copy, "day"));
}

fn utf16(text: &str) -> String {
    text.encode_utf16().map(|u| format!("{u:04X}")).collect()
}
