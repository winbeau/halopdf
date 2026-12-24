//! macOS writes a justified row of Chinese in many text objects, some of which begin right where the one before them ends. The
//! row is one all the same: it is opened, changed and laid out again as a whole.

use std::sync::Arc;

use halopdf_cos::Document;
use halopdf_edit::{BlockStyle, RangeStyle, rewrite_block, text_blocks, text_lines};

/// The rows as macOS writes them: each piece with where it starts beyond the end of the one before, in points.
const ROWS: [&[(f64, &str)]; 3] = [
    &[(0.0, "（1）各馆按"), (0.0, "月"), (0.44, "报送数据，由总馆汇总后公布。数据"), (0.0, "口"), (0.44, "径与上"), (0.0, "一")],
    &[(0.0, "年度"), (0.0, "一"), (0.7, "致，个别项"), (0.0, "目"), (0.7, "因统计范围调整"), (0.0, "而"), (0.7, "有出入的，在附注中说")],
    &[(0.0, "明。")],
];
const SIZE: f64 = 16.0;

/// A page of `rows`, whose letters are all as wide as they are high.
fn page(rows: &[&[(f64, &str)]]) -> Vec<u8> {
    let mut letters: Vec<char> = rows.iter().flat_map(|row| row.iter()).flat_map(|(_, text)| text.chars()).collect();
    letters.sort_unstable();
    letters.dedup();
    let code = |c: char| letters.iter().position(|own| *own == c).unwrap() + 1;
    let mut content = String::new();
    for (n, row) in rows.iter().enumerate() {
        let mut x = 72.0;
        for (apart, text) in *row {
            x += apart;
            let codes: String = text.chars().map(|c| format!("{:04X}", code(c))).collect();
            content += &format!("BT {SIZE} 0 0 {SIZE} {x} {} Tm /F1 1 Tf <{codes}> Tj ET\n", 530.0 - 22.0 * n as f64);
            x += text.chars().count() as f64 * SIZE;
        }
    }
    let unicode: String = letters.iter().map(|c| format!("<{:04X}> <{:04X}>\n", code(*c), u32::from(*c))).collect();
    let cmap = format!(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n{} beginbfchar\n{unicode}endbfchar\nendcmap\nend\nend",
        letters.len()
    );
    halopdf_testkit::Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>")
        .stream("", content)
        .obj("<< /Type /Font /Subtype /Type0 /BaseFont /AAAAAE+STSongti-SC-Regular /Encoding /Identity-H /DescendantFonts [6 0 R] /ToUnicode 7 0 R >>")
        .obj("<< /Type /Font /Subtype /CIDFontType2 /BaseFont /AAAAAE+STSongti-SC-Regular /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /DW 1000 >>")
        .stream("", cmap)
        .build()
}

fn text(rows: &[&[(f64, &str)]]) -> String {
    rows.iter().map(|row| row.iter().map(|(_, text)| *text).collect::<String>()).collect::<Vec<_>>().join("\n")
}

#[test]
fn a_justified_row_in_many_pieces_is_one() {
    let doc = Document::open(Arc::new(page(&ROWS))).unwrap();
    let blocks = text_blocks(&doc, 0).unwrap();
    assert_eq!(blocks.iter().map(|b| b.editor_text.as_str()).collect::<Vec<_>>(), [text(&ROWS)]);
    // Letters in the middle of it are changed where they are, and those of the other pieces stay.
    let was = text_lines(&doc, 0).unwrap();
    let mut changed = doc.clone();
    let draft = blocks[0].editor_text.replace("统计范围", "范围统计");
    rewrite_block(&mut changed, 0, 0, Some(&draft), &BlockStyle::default()).unwrap();
    assert_eq!(text_blocks(&changed, 0).unwrap()[0].editor_text, draft);
    let now = text_lines(&changed, 0).unwrap();
    assert_eq!(
        now.iter().map(|l| l.rect.map(|v| (v * 10.0).round())).collect::<Vec<_>>(),
        was.iter().map(|l| l.rect.map(|v| (v * 10.0).round())).collect::<Vec<_>>()
    );
}

/// Larger letters take the paragraph on to further rows, none over another one: cut in pieces, each grew over the next.
#[test]
fn larger_letters_share_the_row_out_anew() {
    let mut doc = Document::open(Arc::new(page(&ROWS))).unwrap();
    let own = text_blocks(&doc, 0).unwrap().remove(0);
    let ranges = vec![RangeStyle { range: 0..own.editor_text.len(), size: Some(24.0), ..Default::default() }];
    rewrite_block(&mut doc, 0, 0, Some(&own.editor_text), &BlockStyle { ranges, ..Default::default() }).unwrap();
    let blocks = text_blocks(&doc, 0).unwrap();
    let letters = |text: &str| text.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    assert_eq!(blocks.iter().map(|b| letters(&b.editor_text)).collect::<Vec<_>>(), [letters(&own.editor_text)]);
    let lines = text_lines(&doc, 0).unwrap();
    for (n, a) in lines.iter().enumerate() {
        for b in lines.iter().skip(n + 1) {
            let (wide, high) = (a.rect[2].min(b.rect[2]) - a.rect[0].max(b.rect[0]), a.rect[3].min(b.rect[3]) - a.rect[1].max(b.rect[1]));
            assert!(wide < 0.5 || high < 0.4 * SIZE, "{:?} {:?} and {:?} {:?}", a.text, a.rect, b.text, b.rect);
        }
    }
    assert!(blocks[0].rows.len() > 3 && blocks[0].rect[2] <= own.rect[2] + 1.0);
}

/// Two labels that touch stay two where the writing has spaces: a row that went on would have one (#594).
#[test]
fn labels_that_touch_stay_apart() {
    let content = "BT /F1 12 Tf 60 220 Td (Alpha) Tj ET BT /F1 12 Tf 90.684 220 Td (Alpha) Tj ET";
    let bytes = halopdf_testkit::Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 400 500] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>")
        .stream("", content)
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        .build();
    let doc = Document::open(Arc::new(bytes)).unwrap();
    assert_eq!(text_blocks(&doc, 0).unwrap().len(), 2);
}
