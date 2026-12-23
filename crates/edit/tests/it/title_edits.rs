//! Changing a title changes the title only: the characters that stay keep the font they were in,
//! and the longer title stays off the text below it while there is room beside it.

use std::sync::Arc;

use halopdf_content::Op;
use halopdf_cos::{Document, Object};
use halopdf_edit::{Align, BlockStyle, rewrite_block, text::text_edit_layout, text_blocks, text_lines};

/// A Type 3 font named `name` that shows `chars` with the codes from 1, every one a square.
fn type3(name: &str, chars: &str) -> Vec<Vec<u8>> {
    let n = chars.chars().count();
    let square = "1000 0 100 0 900 800 d1 100 0 800 800 re f";
    let differences: String = (1..=n).map(|i| format!("/g{i} ")).collect();
    let procs: String = (1..=n).map(|i| format!("/g{i} {{glyph}} 0 R ")).collect();
    let unicode: String = chars.chars().enumerate().map(|(i, c)| format!("<{:02X}> <{:04X}>\n", i + 1, u32::from(c))).collect();
    let cmap = format!("begincmap\n1 begincodespacerange\n<00> <FF>\nendcodespacerange\n{n} beginbfchar\n{unicode}endbfchar\nendcmap");
    vec![
        format!(
            "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] /FontMatrix [0.001 0 0 0.001 0 0] /FirstChar 1 /LastChar {n} /Widths [{}] /Encoding << /Differences [1 {differences}] >> /CharProcs << {procs} >> /FontDescriptor {{descriptor}} 0 R /ToUnicode {{unicode}} 0 R >>",
            "1000 ".repeat(n)
        )
        .into_bytes(),
        format!("<< /Type /FontDescriptor /FontName /{name} /Flags 4 /ItalicAngle 0 >>").into_bytes(),
        stream(&cmap),
        stream(square),
    ]
}

fn stream(data: &str) -> Vec<u8> {
    format!("<< /Length {} >>\nstream\n{data}\nendstream", data.len()).into_bytes()
}

/// A 600 by 800 page showing `content`, with Helvetica as `/F1` and each of `fonts` (a name and
/// its characters) as `/T0`, `/T1`, …
pub(crate) fn page(content: &str, fonts: &[(&str, &str)]) -> Document {
    let first = 6;
    let listed: String = (0..fonts.len()).map(|i| format!("/T{i} {} 0 R ", first + i * 4)).collect();
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Contents 4 0 R /Resources << /Font << /F1 5 0 R {listed}>> >> >>")
            .into_bytes(),
        stream(content),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec(),
    ];
    for (name, chars) in fonts {
        let at = objects.len() + 1;
        for body in type3(name, chars) {
            let body = String::from_utf8(body).unwrap();
            let body = body.replace("{descriptor}", &(at + 1).to_string()).replace("{unicode}", &(at + 2).to_string());
            objects.push(body.replace("{glyph}", &(at + 3).to_string()).into_bytes());
        }
    }
    let (mut out, mut offsets) = (b"%PDF-1.7\n".to_vec(), Vec::new());
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    offsets.iter().for_each(|o| out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes()));
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
    Document::open(Arc::new(out)).unwrap()
}

/// What the page shows, as (font resource, bytes) in drawing order, neighbours in one font joined.
fn shown(doc: &Document) -> Vec<(String, Vec<u8>)> {
    let page = halopdf_model::pages(doc).swap_remove(0);
    let contents = page.dict.get(b"Contents").unwrap();
    let listed = match &*doc.resolve(contents) {
        Object::Array(list) => list.clone(),
        _ => vec![contents.clone()],
    };
    let mut data = Vec::new();
    for piece in &listed {
        if let Object::Stream(s) = &*doc.resolve(piece) {
            data.extend_from_slice(&s.decoded().unwrap());
            data.push(b'\n');
        }
    }
    let mut out: Vec<(String, Vec<u8>)> = Vec::new();
    let (mut font, mut saved) = (String::new(), Vec::new());
    for op in &halopdf_content::parse(&data).ops {
        match op.op.as_slice() {
            b"q" => saved.push(font.clone()),
            b"Q" => font = saved.pop().unwrap_or_default(),
            b"Tf" => font = String::from_utf8_lossy(op.name(0).unwrap()).into_owned(),
            b"Tj" | b"TJ" => {
                let bytes = strings(op);
                match out.last_mut() {
                    Some((last, all)) if *last == font => all.extend(bytes),
                    _ => out.push((font.clone(), bytes)),
                }
            }
            _ => {}
        }
    }
    out
}

fn strings(op: &Op) -> Vec<u8> {
    let of = |o: &Object| if let Object::String(s) = o { s.bytes.clone() } else { Vec::new() };
    op.operands.iter().flat_map(|o| if let Object::Array(list) = o { list.iter().flat_map(of).collect() } else { of(o) }).collect()
}

/// A heading as Chrome writes one: a font's characters in two resources, both under its name.
const HEADING: &str = "BT /T0 24 Tf 1 0 0 1 72 700 Tm <01020304> Tj /T1 24 Tf <010203> Tj ET";
const SPLIT: [(&str, &str); 2] = [("AAAAAA+Heading", "城市公共"), ("AAAAAA+Heading", "图书馆")];

fn t(font: &str, bytes: &[u8]) -> (String, Vec<u8>) {
    (font.to_owned(), bytes.to_vec())
}

#[test]
fn characters_that_stay_keep_the_part_of_a_split_font_they_are_in() {
    let mut doc = page(HEADING, &SPLIT);
    assert_eq!(text_blocks(&doc, 0).unwrap()[0].text, "城市公共图书馆", "one line, though in two resources");
    // Nothing here is missing from the font, only from the resource the line starts in.
    let edit = rewrite_block(&mut doc, 0, 0, Some("公共图书馆城市"), &BlockStyle::default()).unwrap();
    assert_eq!(edit.substituted, None, "no other font is needed");
    assert_eq!(shown(&doc), [t("T0", &[3, 4]), t("T1", &[1, 2, 3]), t("T0", &[1, 2])]);

    let mut doc = page(HEADING, &SPLIT);
    let edit = rewrite_block(&mut doc, 0, 0, Some("城市公共图书馆年报"), &BlockStyle::default()).unwrap();
    assert!(edit.substituted.is_some(), "the font has neither of the new characters, and that is told");
    let shown = shown(&doc);
    assert_eq!(shown[..2], [t("T0", &[1, 2, 3, 4]), t("T1", &[1, 2, 3])], "what was there");
    assert!(shown[2..].iter().all(|(font, _)| font.starts_with("PC")), "only the new characters are in fonts added for them: {shown:?}");
    assert_eq!(shown[2..].iter().map(|(_, bytes)| bytes.len()).sum::<usize>(), 2, "{shown:?}");
    assert_eq!(text_blocks(&doc, 0).unwrap()[0].text, "城市公共图书馆年报");
}

#[test]
fn a_new_size_or_colour_keeps_a_split_font() {
    let mut doc = page(HEADING, &SPLIT);
    let style = BlockStyle { size: Some(30.0), color: Some([1.0, 0.0, 0.0]), ..Default::default() };
    assert_eq!(rewrite_block(&mut doc, 0, 0, None, &style).unwrap().substituted, None);
    assert_eq!(shown(&doc), [t("T0", &[1, 2, 3, 4]), t("T1", &[1, 2, 3])]);
}

/// Only a font of the same name is taken for another part of the line's font.
#[test]
fn a_font_of_another_name_or_of_none_lends_no_characters() {
    for other in ["BBBBBB+Body", ""] {
        let own = if other.is_empty() { "" } else { "AAAAAA+Heading" };
        let mut doc = page("BT /T0 24 Tf 1 0 0 1 72 700 Tm <01020304> Tj ET", &[(own, "城市公共"), (other, "图书馆")]);
        rewrite_block(&mut doc, 0, 0, Some("城市公共图"), &BlockStyle::default()).unwrap();
        let shown = shown(&doc);
        assert_eq!(shown[0], t("T0", &[1, 2, 3, 4]), "{other:?}");
        assert!(shown.iter().all(|(font, _)| font != "T1"), "{other:?}: {shown:?}");
    }
}

/// Justifying a paragraph in a split font was never refused, and still isn't.
#[test]
fn a_line_in_a_split_font_can_be_justified() {
    let mut doc = page(HEADING, &SPLIT);
    let style = BlockStyle { align: Some(Align::Justify), ..Default::default() };
    rewrite_block(&mut doc, 0, 0, None, &style).unwrap();
    assert_eq!(text_blocks(&doc, 0).unwrap()[0].text, "城市公共图书馆");
    assert_eq!(shown(&doc), [t("T0", &[1, 2, 3, 4]), t("T1", &[1, 2, 3])], "each in the part of the font it was in");
}

/// Two rows of a split font, the page turned by `turned`.
fn two_rows(turned: &str) -> String {
    format!(
        "q {turned} cm BT /T0 24 Tf 1 0 0 1 72 700 Tm <01020304> Tj /T1 24 Tf <010203> Tj ET\n\
         BT /T1 24 Tf 1 0 0 1 72 670 Tm <030201> Tj /T0 24 Tf <04030201> Tj ET Q"
    )
}

/// The rewrites that set a paragraph in one style know a split font as one, too: justified, turned,
/// wrapped or all of it, every character stays in the font, and only one it hasn't got is in another.
#[test]
fn a_split_font_is_kept_however_the_paragraph_is_written() {
    let turned = "0 1 -1 0 760 0";
    let justified = BlockStyle { align: Some(Align::Justify), ..Default::default() };
    let narrow = BlockStyle { width: Some(100.0), ..Default::default() };
    for (cm, style, text) in [
        ("1 0 0 1 0 0", &justified, "图城市公共图书馆\n馆书图共公市城"),
        (turned, &justified, "城市公共图书馆\n馆书图共公市城"),
        (turned, &narrow, "城市公共图书馆\n馆书图共公市城"),
        (turned, &BlockStyle::default(), "城市图公共图书馆\n馆书图共公市城"),
    ] {
        let mut doc = page(&two_rows(cm), &SPLIT);
        let edit = rewrite_block(&mut doc, 0, 0, Some(text), style).unwrap();
        assert_eq!(edit.substituted, None, "{cm} {text}");
        let shown = shown(&doc);
        assert!(shown.iter().all(|(font, _)| font == "T0" || font == "T1"), "{cm} {text}: {shown:?}");
        let count = |of: &str| shown.iter().filter(|(font, _)| font == of).map(|(_, bytes)| bytes.len()).sum::<usize>();
        let of = |chars: &str| text.chars().filter(|c| chars.contains(*c)).count();
        assert_eq!((count("T0"), count("T1")), (of("城市公共"), of("图书馆")), "{cm} {text}: {shown:?}");

        // A character the font hasn't got takes no other with it.
        let mut doc = page(&two_rows(cm), &SPLIT);
        let edit = rewrite_block(&mut doc, 0, 0, Some(&text.replacen('书', "B", 1)), style).unwrap();
        assert!(edit.substituted.is_some());
        let shown = self::shown(&doc);
        assert_eq!(shown.iter().filter(|(font, _)| font != "T0" && font != "T1").map(|(_, b)| b.len()).sum::<usize>(), 1, "{cm} {text}: {shown:?}");
    }
}

const TITLE: &str = "BT /F1 18 Tf 1 0 0 1 251.5 700 Tm (Centred title) Tj ET\n";
const BODY: &str = "BT /F1 12 Tf 1 0 0 1 72 680 Tm (Body text right below the heading, that starts here and runs on) Tj ET\n\
                    BT /F1 12 Tf 1 0 0 1 72 665 Tm (for a second row of ordinary words, and for a little more than that.) Tj ET\n";

/// The boxes of the rows the paragraph has after `text` was put in it.
fn rows_of(content: &str, text: &str) -> (f64, Vec<[f64; 4]>) {
    let mut doc = page(content, &[]);
    let at = text_blocks(&doc, 0).unwrap().iter().position(|b| b.text == "Centred title").unwrap();
    let was = text_blocks(&doc, 0).unwrap()[at].rect;
    rewrite_block(&mut doc, 0, at, Some(text), &BlockStyle::default()).unwrap();
    let all = text_lines(&doc, 0).unwrap();
    let rows = all.iter().filter(|l| l.size == 18.0).map(|l| l.rect).collect();
    ((was[0] + was[2]) / 2.0, rows)
}

#[test]
fn a_centred_title_grows_to_both_sides_before_it_wraps() {
    let longer = "Centred title with quite a few more words";
    let (centre, rows) = rows_of(&format!("{TITLE}{BODY}"), longer);
    assert_eq!(rows.len(), 1, "there is room for it on its row: {rows:?}");
    assert!(((rows[0][0] + rows[0][2]) / 2.0 - centre).abs() < 1.0, "{rows:?} around {centre}");
    // Longer than from margin to margin: it wraps there, still around its centre.
    let (centre, rows) = rows_of(&format!("{TITLE}{BODY}"), &format!("{longer} and then so many others that no row of this page can hold them all"));
    assert!(rows.len() > 1, "{rows:?}");
    for row in &rows {
        assert!(row[0] >= 35.0 && row[2] <= 565.0, "inside the margins: {row:?}");
        assert!(((row[0] + row[2]) / 2.0 - centre).abs() < 2.0, "{row:?} around {centre}");
    }
}

/// A heading between two others grows up to them, not over them.
#[test]
fn a_centred_title_stops_at_the_text_beside_it() {
    let beside = "BT /F1 12 Tf 1 0 0 1 72 700 Tm (Left) Tj ET\nBT /F1 12 Tf 1 0 0 1 420 700 Tm (Right) Tj ET\n";
    let (centre, rows) = rows_of(&format!("{beside}{TITLE}{BODY}"), "Centred title with quite a few more words");
    assert!(rows.len() > 1, "{rows:?}");
    for row in &rows {
        assert!(row[2] < 420.0 && row[0] > 95.0, "clear of both: {row:?}");
        assert!(((row[0] + row[2]) / 2.0 - centre).abs() < 2.0, "{row:?} around {centre}");
    }
    assert!(rows[0][2] - rows[0][0] > 150.0, "and it uses the room there is: {rows:?}");
}

/// A title that has to wrap comes to lie over the text below it, which the editor can tell while
/// the user types.
#[test]
fn a_draft_that_runs_over_other_text_is_told() {
    let doc = page(&format!("{TITLE}{BODY}"), &[]);
    let over = |text: &str| text_edit_layout(&doc, 0, 0, text, &BlockStyle::default()).unwrap().over_text;
    assert!(!over("Centred title"), "as it is");
    assert!(!over("Centred title with quite a few more words"), "on one row it touches nothing");
    assert!(over("Centred title with quite a few more words and then so many others that no row of this page can hold them all"));
    // Set close together, the rows of the body touch, and always did.
    let body = text_blocks(&doc, 0).unwrap().iter().position(|b| b.text.starts_with("Body")).unwrap();
    assert!(!text_edit_layout(&doc, 0, body, "Body text in fewer words", &BlockStyle::default()).unwrap().over_text);
}
