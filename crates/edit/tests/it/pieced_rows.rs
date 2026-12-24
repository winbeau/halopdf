//! macOS writes a justified row of Chinese in many text objects, some of which begin right where the one before them ends. The
//! row is one all the same: it is opened, changed and laid out again as a whole.

use std::sync::Arc;

use halopdf_cos::Document;
use halopdf_edit::{BlockStyle, RangeStyle, rewrite_block, text_blocks, text_lines};

/// The rows as macOS writes them: how far its letters are set apart to fill it, in ems, and its pieces. One letter by itself is
/// a piece that says in `/ActualText` which it is, as those do whose glyph the font has for two characters; its room comes
/// after it, where the others have it in `Tc`.
const ROWS: [(f64, &[&str]); 3] = [
    (0.0273, &["（1）各馆按", "月", "报送数据，由总馆汇总后公布。数据", "口", "径与上", "一"]),
    (0.0463, &["年度", "一", "致，个别项", "目", "因统计范围调整", "而", "有出入的，在附注中说"]),
    (0.0, &["明。"]),
];
const SIZE: f64 = 16.0;
const TITLE: &str = "数据汇总后公布";

/// A page of the rows, whose letters are all as wide as they are high.
fn page() -> Vec<u8> {
    let mut letters: Vec<char> = text().chars().filter(|c| *c != '\n').collect();
    letters.sort_unstable();
    letters.dedup();
    let code = |c: char| letters.iter().position(|own| *own == c).unwrap() + 1;
    // A title in the middle of the page, whose left side is by chance about where a piece of the second row starts.
    let title: String = TITLE.chars().map(|c| format!("{:04X}", code(c))).collect();
    let mut content = format!("BT 24 0 0 24 {} 600 Tm /F1 1 Tf <{title}> Tj ET\n", 306.0 - 12.0 * TITLE.chars().count() as f64);
    for (n, (apart, pieces)) in ROWS.iter().enumerate() {
        let (mut x, y) = (72.0, 530.0 - 22.0 * n as f64);
        for piece in *pieces {
            let codes: String = piece.chars().map(|c| format!("{:04X}", code(c))).collect();
            let shown = format!("{SIZE} 0 0 {SIZE} {x} {y} Tm /F1 1 Tf <{codes}> Tj");
            let mut own = piece.chars();
            content += &match (own.next(), own.next()) {
                (Some(c), None) => format!("/Span << /ActualText <FEFF{:04X}> >> BDC BT {shown} ET EMC\n", u32::from(c)),
                _ => format!("BT {apart} Tc {shown} 0 Tc ET\n"),
            };
            x += piece.chars().count() as f64 * (1.0 + apart) * SIZE;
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

fn text() -> String {
    ROWS.map(|(_, pieces)| pieces.concat()).join("\n")
}

#[test]
fn a_justified_row_in_many_pieces_is_one() {
    let doc = Document::open(Arc::new(page())).unwrap();
    let blocks = text_blocks(&doc, 0).unwrap();
    assert_eq!(blocks.iter().map(|b| b.editor_text.as_str()).collect::<Vec<_>>(), [TITLE, &text()]);
    // Letters in the middle of it are changed where they are, and those of the other pieces stay.
    let was = text_lines(&doc, 0).unwrap();
    let mut changed = doc.clone();
    let draft = blocks[1].editor_text.replace("统计范围", "范围统计");
    rewrite_block(&mut changed, 0, 1, Some(&draft), &BlockStyle::default()).unwrap();
    assert_eq!(text_blocks(&changed, 0).unwrap()[1].editor_text, draft);
    let now = text_lines(&changed, 0).unwrap();
    assert_eq!(
        now.iter().map(|l| l.rect.map(|v| (v * 10.0).round())).collect::<Vec<_>>(),
        was.iter().map(|l| l.rect.map(|v| (v * 10.0).round())).collect::<Vec<_>>()
    );
}

/// Larger letters take the paragraph on to further rows, none over another one: cut in pieces, each grew over the next.
#[test]
fn larger_letters_share_the_row_out_anew() {
    let mut doc = Document::open(Arc::new(page())).unwrap();
    let own = text_blocks(&doc, 0).unwrap().remove(1);
    let ranges = vec![RangeStyle { range: 0..own.editor_text.len(), size: Some(24.0), ..Default::default() }];
    rewrite_block(&mut doc, 0, 1, Some(&own.editor_text), &BlockStyle { ranges, ..Default::default() }).unwrap();
    let blocks = text_blocks(&doc, 0).unwrap().split_off(1);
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

/// A title in the middle of the page grows to both sides. It was held at its left side where a piece of a row further down
/// starts there, and its last letter went to a row of its own, over the heading below.
#[test]
fn a_centred_title_is_not_held_by_a_piece_of_a_row() {
    let mut doc = Document::open(Arc::new(page())).unwrap();
    let was = text_lines(&doc, 0).unwrap()[0].rect;
    rewrite_block(&mut doc, 0, 0, Some("数据汇总后年度公布"), &BlockStyle::default()).unwrap();
    assert_eq!(text_blocks(&doc, 0).unwrap()[0].editor_text, "数据汇总后年度公布");
    let title: Vec<[f64; 4]> = text_lines(&doc, 0).unwrap().iter().filter(|line| line.size > 20.0).map(|line| line.rect).collect();
    let (from, to) = title.iter().fold((f64::MAX, f64::MIN), |(from, to), r| (from.min(r[0]), to.max(r[2])));
    assert!((from - (was[0] - 24.0)).abs() < 1.0 && (to - (was[2] + 24.0)).abs() < 1.0, "{was:?} became {title:?}");
}
