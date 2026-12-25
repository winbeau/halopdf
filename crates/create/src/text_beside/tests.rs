use std::sync::Arc;

use halopdf_cos::{Dict, Document, Object, SaveOptions, write_full};
use halopdf_fonts::pdf::Metrics;

use crate::{LETTER, decode_text, from_text, from_text_escaped};

fn faces() -> bool {
    let faces = halopdf_fonts::cjk_has('张');
    if !faces {
        eprintln!("skipping: built without craft-fonts (set CRAFT_FONTS_DIR)");
    }
    faces
}

/// A piece of text on a page: where it starts, its baseline, how wide it is and what it says.
struct Shown {
    x: f64,
    y: f64,
    width: f64,
    text: String,
}

/// What each page shows, read back through its fonts, after a save.
fn shown(doc: &Document) -> Vec<Vec<Shown>> {
    let doc = Document::open(Arc::new(write_full(doc, &SaveOptions::default()).unwrap())).unwrap();
    let mut fonts: std::collections::HashMap<Vec<u8>, Metrics> = std::collections::HashMap::new();
    let page = |page: &halopdf_model::Page| {
        let all: Dict = doc.dict(doc.dict(page.dict.get(b"Resources").unwrap()).unwrap().get(b"Font").unwrap()).unwrap();
        let Object::Stream(s) = &*doc.resolve(page.dict.get(b"Contents").unwrap()) else { panic!("no content stream") };
        let (mut font, mut size, mut at, mut out) = (Vec::new(), 0.0, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], Vec::new());
        for op in halopdf_content::parse(&s.decoded().unwrap()).ops {
            if op.is("Tf") {
                font = op.name(0).unwrap().to_vec();
                size = op.num(1).unwrap();
            } else if op.is("Tm") {
                at = op.nums().unwrap();
                // The lines of a table are stretched about the middle of their row.
                at[5] += (at[3] - 1.0) * 0.38 * size;
            } else if op.is("Tj") {
                let metrics = fonts.entry(font.clone()).or_insert_with(|| Metrics::from_dict(&doc, &doc.dict(all.get(&font).unwrap()).unwrap()));
                let bytes = &op.operands[0].as_string().unwrap().bytes;
                let width = metrics.codes(bytes).iter().map(|(code, _)| metrics.width(*code)).sum::<f64>() * size * at[0];
                out.push(Shown { x: at[4], y: at[5], width, text: metrics.decode(bytes) });
            }
        }
        out
    };
    halopdf_model::pages(&doc).iter().map(page).collect()
}

/// The lines of a page.
fn lines(page: &[Shown]) -> Vec<String> {
    let mut out: Vec<(f64, String)> = Vec::new();
    for piece in page {
        match out.last_mut().filter(|line| (line.0 - piece.y).abs() < 0.01) {
            Some(line) => line.1.push_str(&piece.text),
            None => out.push((piece.y, piece.text.clone())),
        }
    }
    out.into_iter().map(|line| line.1).collect()
}

#[test]
fn chinese_text_is_set_whole_and_wraps_between_characters() {
    if !faces() {
        return;
    }
    let paragraph = "　　甲方应当在合同签订之日起三十日内，向乙方支付全部款项（人民币 12,000 元），逾期按 LPR 计息。";
    let text = format!("合同编号：甲方（张三）2026 年\n\n{}\u{c}第二页：Привет, 日本語", paragraph.repeat(3));
    let doc = from_text("合同", &text, LETTER, 12.0).unwrap();
    let pages = shown(&doc);
    assert_eq!(pages.len(), 2);
    let first = lines(&pages[0]);
    assert_eq!(first[0], "合同编号：甲方（张三）2026 年");
    let body: String = first[1..].concat();
    assert_eq!(body.replace(' ', ""), paragraph.repeat(3).replace(' ', ""), "nothing is left out");
    assert!(first.len() >= 5);
    for line in &first[1..] {
        assert!(!line.starts_with(['，', '。', '）']) && !line.ends_with('（'), "{line}");
    }
    let right = pages[0].iter().map(|s| s.x + s.width).fold(0.0, f64::max);
    assert!((500.0..=540.0 + 1e-6).contains(&right), "the lines are full, inside the margin: {right}");
    assert_eq!(lines(&pages[1]), ["第二页：Привет, 日本語"]);
}

/// Every page uses the same fonts, and a character has one glyph however often it is written.
#[test]
fn a_long_text_has_each_glyph_once() {
    if !faces() {
        return;
    }
    let text: String = (0..300).map(|i| format!("第{i}行：这是一份很长的合同文本\n")).collect();
    let doc = from_text("长文", &text, LETTER, 11.0).unwrap();
    let pages = shown(&doc);
    assert!(pages.len() > 5);
    assert_eq!(pages.iter().flat_map(|p| lines(p)).collect::<Vec<_>>(), text.lines().collect::<Vec<_>>());
    let glyphs = doc
        .scan_objects()
        .filter_map(|(_, o)| o.as_dict().and_then(|d| d.get(b"CharProcs")).and_then(Object::as_dict).map(|d| d.iter().count()))
        .sum::<usize>();
    let distinct: std::collections::HashSet<char> = text.chars().filter(|c| !c.is_ascii()).collect();
    assert_eq!(glyphs, distinct.len());
}

/// What stood in columns in the file does on the page: a Chinese character is as wide as two letters.
#[test]
fn a_table_keeps_its_columns() {
    if !faces() {
        return;
    }
    let text = "\
姓名        手机号         城市
张三        13812345678    北京
Li Lei      13900000000    Shanghai
欧阳娜娜    13711112222    乌鲁木齐
";
    // The same with tabs: the stops are eight columns apart.
    let tabs = "姓名\t\t手机号\t\t城市\n张三\t\t13812345678\t北京\nLi Lei\t\t13900000000\tShanghai\n欧阳娜娜\t13711112222\t乌鲁木齐\n";
    for text in [text, tabs] {
        let pages = shown(&from_text("表", text, LETTER, 11.0).unwrap());
        // Where the word that starts with `first` starts on the page.
        let start = |line: usize, word: &str| {
            let ys: Vec<f64> = pages[0].iter().map(|s| s.y).fold(Vec::new(), |mut ys, y| {
                if !ys.contains(&y) {
                    ys.push(y);
                }
                ys
            });
            pages[0]
                .iter()
                .filter(|s| s.y == ys[line])
                .find_map(|s| s.text.find(word).map(|at| s.x + s.width * s.text[..at].chars().count() as f64 / s.text.chars().count() as f64))
                .unwrap_or_else(|| panic!("no {word} on line {line}"))
        };
        for (column, words) in [["姓", "张", "Li", "欧"], ["手", "138", "139", "137"], ["城", "北", "Shang", "乌"]].iter().enumerate() {
            let starts: Vec<f64> = words.iter().enumerate().map(|(line, word)| start(line, word)).collect();
            assert!(starts.iter().all(|x| (x - starts[0]).abs() < 0.6), "column {column}: {starts:?}");
        }
        assert_eq!(lines(&pages[0])[2].split_whitespace().collect::<Vec<_>>(), ["Li", "Lei", "13900000000", "Shanghai"]);
    }
}

/// A table drawn with lines, whose lines are as wide as Chinese in some files and as letters in others.
#[test]
fn a_drawn_table_closes_on_the_right() {
    if !faces() {
        return;
    }
    let broad = "┌──┬──┐\n│姓名│城市│\n│张三│北京│\n└──┴──┘\n";
    let narrow = "┌────┬────┐\n│姓名│城市│\n│张三│北京│\n└────┴────┘\n";
    for text in [broad, narrow] {
        let pages = shown(&from_text("表", text, LETTER, 11.0).unwrap());
        assert_eq!(lines(&pages[0]), text.lines().collect::<Vec<_>>());
        let mut ends: Vec<f64> = Vec::new();
        for ends_line in ["┐", "┘"] {
            ends.extend(pages[0].iter().filter(|s| s.text == ends_line).map(|s| s.x + s.width));
        }
        let mut last: std::collections::BTreeMap<i64, f64> = std::collections::BTreeMap::new();
        for s in pages[0].iter().filter(|s| s.text == "│") {
            last.insert((s.y * 10.0) as i64, s.x + s.width);
        }
        ends.extend(last.values());
        assert_eq!(ends.len(), 4);
        assert!(ends.iter().all(|x| (x - ends[0]).abs() < 0.6), "{ends:?}");
    }
    // One wider than the page (85 columns) is made smaller, and stays a table; one wider still is broken into rows.
    let of = |cells: usize| format!("{}\n{}\n", vec!["甲乙"; cells].join("  "), vec!["abcd"; cells].join("  "));
    for (cells, rows) in [(20, 2), (40, 4)] {
        let pages = shown(&from_text("表", &of(cells), LETTER, 11.0).unwrap());
        assert_eq!(lines(&pages[0]).len(), rows, "{cells} cells");
        let right = pages[0].iter().map(|s| s.x + s.width).fold(0.0, f64::max);
        assert!((500.0..=540.0 + 1e-6).contains(&right), "{right}");
    }
}

#[test]
fn text_no_face_draws_is_refused_or_escaped_beside_chinese() {
    if !faces() {
        return;
    }
    let error = from_text("t", "第一行\n第二行 \u{fdd0}", LETTER, 11.0).unwrap_err().to_string();
    assert!(error.contains("(line 2)") && error.contains("(U+FDD0)"), "{error}");
    let (doc, escaped) = from_text_escaped("t", "批注：同意 \u{fdd0}", LETTER, 11.0).unwrap();
    assert_eq!((escaped, lines(&shown(&doc)[0]).last().map(String::as_str)), (1, Some("批注：同意 [U+FDD0]")));
    // Marks without a width, which web pages put between words, are not characters nothing draws.
    assert_eq!(lines(&shown(&from_text("t", "合同\u{200b}编号\u{feff}", LETTER, 11.0).unwrap())[0]), ["合同编号"]);
}

/// Chinese files in the encodings they are kept in, and others that must not be taken for them.
#[test]
fn encodings_of_text_files() {
    let text = "合同编号：甲方（张三）2026 年\r\n第二行，ABC 123。\n";
    let gb = encoding_rs::GB18030.encode(text).0.into_owned();
    let utf16 = |swap: bool| text.encode_utf16().flat_map(|u| if swap { u.to_be_bytes() } else { u.to_le_bytes() }).collect::<Vec<u8>>();
    assert_eq!(decode_text(&gb), text);
    assert_eq!(decode_text(text.as_bytes()), text);
    assert_eq!(decode_text(&[&b"\xEF\xBB\xBF"[..], text.as_bytes()].concat()), text);
    for (mark, swap) in [(&b"\xFF\xFE"[..], false), (&b"\xFE\xFF"[..], true)] {
        assert_eq!(decode_text(&[mark, &utf16(swap)].concat()), text);
        assert_eq!(decode_text(&utf16(swap)), text, "without its mark");
    }
    // Four-byte GB18030 for a character GBK lacks, and its extension characters among common ones.
    let rare = "这个人的名字是𠮷田，住在深圳镕城，电话号码未登记";
    assert_eq!(decode_text(&encoding_rs::GB18030.encode(rare).0), rare);
    // Western and other files stay as they were read.
    for western in [
        "Größe",
        "Café crème, déjà vu à l’hôtel",
        "Çok güzel bir gün, öğleden sonra ışık",
        "naïve façade – 5€",
        "Åse Ærø Øre",
        "ÀÉÎÕÜ ÇA VA ÊTRE ÉTÉ",
    ] {
        let encoding = if western.contains('ğ') { encoding_rs::WINDOWS_1254 } else { encoding_rs::WINDOWS_1252 };
        assert_eq!(decode_text(&encoding.encode(western).0), western);
    }
    assert_eq!(decode_text(b"one\0two"), "one\0two");
}
