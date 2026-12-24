//! A paragraph whose rows are stretched to end at one edge, as justified text is, has them so again when a change fills its
//! rows anew: all but the last one of the paragraph. What is left of a row goes between its words, and between its letters in
//! writing that has none. The letters themselves are never stretched.

use halopdf_cos::Document;
use halopdf_edit::{Align, BlockStyle, RangeStyle, rewrite_block, text_blocks, text_lines};

use super::clipped_rows::{Cjk, all_text, open, page, saved};
use super::lines_along_text::content;

/// Rows of the letters the fonts here have; the first one is set in by two of them.
const CHINESE: [&str; 4] = [
    "委员会在星期一开会，读完了年度报告的",
    "全部内容。两位委员希望再有一些时间，把数",
    "字看清楚，然后才决定。全部时间再有一些数",
    "字，读完了年度报告。",
];
const LATIN: [&str; 4] = [
    "The committee met on Monday and read all",
    "of the yearly report. Two of its members",
    "had asked for more time before it was",
    "decided on Tuesday.",
];
const LEFT: f64 = 100.0;
/// Where the rows end, in Chinese and in Latin letters.
const EDGES: [f64; 2] = [384.0, 370.0];
const SIZE: f64 = 14.0;

/// How the rows of a page reach the edge.
#[derive(Clone, Copy, Debug, PartialEq)]
enum By {
    /// Moves between the letters or words.
    Moves,
    /// `Tw`, and `Tc` in Chinese.
    Spacing,
    /// They don't: every row ends where its text does.
    Nothing,
}

fn chinese(by: By, rows: &[&str], top: f64) -> String {
    let font = Cjk::of(&all_text());
    let last = rows.len() - 1;
    let row = |(i, row): (usize, &&str)| {
        let left = if i == 0 { LEFT + 2.0 * SIZE } else { LEFT };
        let count = row.chars().count() as f64;
        let each = if i == last { 0.0 } else { (EDGES[0] - left - count * SIZE) / (count - 1.0) };
        let place = format!("BT /F1 {SIZE} Tf {left} {} Td", top - 20.0 * i as f64);
        match by {
            By::Moves => {
                let codes: Vec<String> = row.chars().map(|c| format!("<{}>", font.codes(&c.to_string()))).collect();
                format!("{place} [{}] TJ ET\n", codes.join(&format!(" {:.4} ", -1000.0 * each / SIZE)))
            }
            By::Spacing => format!("{place} {each:.4} Tc <{}> Tj 0 Tc ET\n", font.codes(row)),
            By::Nothing => format!("{place} <{}> Tj ET\n", font.codes(row)),
        }
    };
    rows.iter().enumerate().map(row).collect()
}

fn latin_page(content: &str) -> Vec<u8> {
    halopdf_testkit::Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F3 5 0 R /F4 6 0 R >> >> >>")
        .stream("", content)
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>")
        .build()
}

fn latin(by: By, rows: &[&str], top: f64) -> String {
    let wide = |text: &str| {
        let doc = open(latin_page(&format!("BT /F3 {SIZE} Tf 0 700 Td ({text}) Tj ET")));
        text_lines(&doc, 0).unwrap()[0].rect[2]
    };
    let last = rows.len() - 1;
    let row = |(i, row): (usize, &&str)| {
        let each = if i == last { 0.0 } else { (EDGES[1] - LEFT - wide(row)) / row.matches(' ').count() as f64 };
        let place = format!("BT /F3 {SIZE} Tf {LEFT} {} Td", top - 18.0 * i as f64);
        match by {
            By::Moves => format!("{place} [({})] TJ ET\n", row.replace(' ', &format!(" ) {:.4} (", -1000.0 * each / SIZE))),
            By::Spacing => format!("{place} {each:.4} Tw ({row}) Tj 0 Tw ET\n"),
            By::Nothing => format!("{place} ({row}) Tj ET\n"),
        }
    };
    rows.iter().enumerate().map(row).collect()
}

/// A row of the page: its text, where its ink starts and ends, and its baseline.
#[derive(Clone, Debug)]
struct Row {
    text: String,
    left: f64,
    right: f64,
    baseline: f64,
}

/// The rows of paragraph `block`, from the top.
fn rows(doc: &Document, block: usize) -> Vec<Row> {
    let lines = text_lines(doc, 0).unwrap();
    let mut own: Vec<_> = text_blocks(doc, 0).unwrap()[block].lines.iter().map(|i| lines[*i].clone()).collect();
    own.sort_by(|a, b| b.baseline()[1].total_cmp(&a.baseline()[1]).then(a.rect[0].total_cmp(&b.rect[0])));
    let mut out: Vec<Row> = Vec::new();
    for line in own {
        let (y, left, right) = (line.baseline()[1], line.ink.first().unwrap()[0], line.ink.last().unwrap()[2]);
        match out.last_mut().filter(|row| (row.baseline - y).abs() < 1.0) {
            Some(row) => {
                row.text += &line.text;
                row.right = row.right.max(right);
            }
            None => out.push(Row { text: line.text.clone(), left, right, baseline: y }),
        }
    }
    out
}

/// Where the paragraph with `rows` ends.
fn edge(rows: &[Row]) -> f64 {
    EDGES[usize::from(rows[0].text.is_ascii())]
}

/// All rows but the last end at the edge, which ends before it, and no letter is stretched.
fn stretched(doc: &Document, block: usize, case: &str) -> Vec<Row> {
    let rows = rows(doc, block);
    let edge = edge(&rows);
    let (last, full) = rows.split_last().unwrap();
    assert!(full.iter().all(|row| (row.right - edge).abs() < 0.3), "{case}: the rows end at the edge: {rows:#?}");
    assert!(last.right < edge - 10.0, "{case}: the last one doesn't: {rows:#?}");
    let scales: Vec<String> = content(doc).into_iter().filter(|op| op.ends_with(" Tz") && op != "100 Tz").collect();
    assert!(scales.is_empty(), "{case}: {scales:?}");
    rows
}

fn of_word(doc: &Document, block: usize, word: &str, style: RangeStyle) -> (String, BlockStyle) {
    let text = text_blocks(doc, 0).unwrap()[block].editor_text.clone();
    let at = text.find(word).unwrap_or_else(|| panic!("{word:?} in {text:?}"));
    (text, BlockStyle { ranges: vec![RangeStyle { range: at..at + word.len(), ..style }], ..Default::default() })
}

fn letters(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// The documents, by how they reach the edge, each with a word of its second row and its text without spaces.
fn all(by: By) -> [(Document, &'static str, String); 2] {
    let chinese = open(page(&chinese(by, &CHINESE, 640.0)));
    let latin = open(latin_page(&latin(by, &LATIN, 640.0)));
    [(chinese, "两位委员", CHINESE.concat()), (latin, "yearly", letters(&LATIN.concat()))]
}

#[test]
fn rows_reach_the_edge_again_after_a_change_of_their_letters() {
    for by in [By::Moves, By::Spacing] {
        for (doc, word, text) in all(by) {
            for (name, style) in [
                ("larger", RangeStyle { size: Some(21.0), ..Default::default() }),
                ("smaller", RangeStyle { size: Some(9.0), ..Default::default() }),
                ("apart", RangeStyle { char_spacing: Some(3.0), ..Default::default() }),
                ("wider", RangeStyle { scale: Some(150.0), ..Default::default() }),
            ] {
                let case = format!("{by:?}, {word}, {name}");
                let mut doc = doc.clone();
                let was = rows(&doc, 0);
                let (draft, style) = of_word(&doc, 0, word, style);
                rewrite_block(&mut doc, 0, 0, Some(&draft), &style).unwrap();
                let doc = open(saved(&doc));
                let blocks = text_blocks(&doc, 0).unwrap();
                assert_eq!(blocks.len(), 1, "{case}: {:#?} {:#?}", blocks.iter().map(|b| &b.editor_text).collect::<Vec<_>>(), content(&doc));
                let is = if name == "wider" { rows(&doc, 0) } else { stretched(&doc, 0, &case) };
                assert!(is[..is.len() - 1].iter().all(|row| (row.right - edge(&is)).abs() < 0.3), "{case}: {is:#?}");
                assert_eq!(letters(&is.iter().map(|row| row.text.as_str()).collect::<String>()), text, "{case}");
                // No space comes between letters that had none.
                let spaces = |rows: &[Row]| rows.iter().map(|row| row.text.trim().matches(' ').count()).sum::<usize>();
                assert!(spaces(&is) <= spaces(&was) + 3, "{case}: {is:#?}");
                if word == "两位委员" {
                    assert_eq!(spaces(&is), 0, "{case}: {is:#?}");
                }
                let starts = |rows: &[Row]| rows.iter().map(|row| row.left).collect::<Vec<_>>();
                assert!((starts(&is)[0] - starts(&was)[0]).abs() < 0.05, "{case}: the first row stays set in: {is:#?}");
                assert!(starts(&is)[1..].iter().all(|left| (left - LEFT).abs() < 1.0), "{case}: {is:#?}");
            }
        }
    }
}

/// The rows a change of their letters doesn't reach stay as they are; larger and back again, and all rows are where they were.
#[test]
fn as_many_steps_back_bring_stretched_rows_back() {
    for by in [By::Moves, By::Spacing] {
        for (mut doc, word, _) in all(by) {
            let was = rows(&doc, 0);
            for size in [18.0, 24.0, 36.0, 24.0, 18.0, SIZE] {
                let (draft, style) = of_word(&doc, 0, word, RangeStyle { size: Some(size), ..Default::default() });
                rewrite_block(&mut doc, 0, 0, Some(&draft), &style).unwrap();
                doc = open(saved(&doc));
                stretched(&doc, 0, &format!("{by:?}, {word}, {size}"));
            }
            let is = rows(&doc, 0);
            let same = |a: &Row, b: &Row| {
                let near = |a: f64, b: f64| (a - b).abs() < 0.1;
                a.text.trim() == b.text.trim() && near(a.left, b.left) && near(a.right, b.right) && near(a.baseline, b.baseline)
            };
            assert!(is.len() == was.len() && is.iter().zip(&was).all(|(a, b)| same(a, b)), "{by:?}, {word}: {is:#?}, {was:#?}");
        }
    }
}

/// Letters set further apart, or wider, stay in their row and paragraph on any page: here one whose rows are tagged one by one.
#[test]
fn letters_set_apart_stay_in_their_paragraph() {
    let rows: String =
        chinese(By::Nothing, &CHINESE, 640.0).lines().enumerate().map(|(i, row)| format!("/Span <</MCID {i}>> BDC\n{row}\nEMC\n")).collect();
    for style in [RangeStyle { char_spacing: Some(3.0), ..Default::default() }, RangeStyle { scale: Some(120.0), ..Default::default() }] {
        let mut doc = open(page(&rows));
        let (draft, style) = of_word(&doc, 0, "两位委员", style);
        rewrite_block(&mut doc, 0, 0, Some(&draft), &style).unwrap();
        let blocks = text_blocks(&open(saved(&doc)), 0).unwrap();
        assert_eq!(blocks.iter().map(|b| b.editor_text.replace('\n', "")).collect::<Vec<_>>(), [CHINESE.concat()], "{style:?}");
    }
}

/// Letters typed among others, in a format of their own, push the ones after them on, and the rows are full again.
#[test]
fn rows_reach_the_edge_after_bold_letters_are_typed() {
    for (mut doc, word, text) in all(By::Moves) {
        let typed = if word == "yearly" { "short " } else { "数字" };
        let draft = text_blocks(&doc, 0).unwrap()[0].editor_text.clone();
        let at = draft.find(word).unwrap();
        let new = format!("{}{typed}{}", &draft[..at], &draft[at..]);
        let range = RangeStyle { range: at..at + typed.trim().len(), bold: Some(true), ..Default::default() };
        rewrite_block(&mut doc, 0, 0, Some(&new), &BlockStyle { ranges: vec![range], ..Default::default() }).unwrap();
        let is = stretched(&doc, 0, word);
        let shown = letters(&is.iter().map(|row| row.text.as_str()).collect::<String>());
        assert_eq!(shown, text.replacen(word, &format!("{}{word}", typed.trim()), 1));
        let block = &text_blocks(&doc, 0).unwrap()[0];
        let format = block.format_of(&text_lines(&doc, 0).unwrap(), &block.editor_text, at..at + typed.trim().len());
        assert_eq!(format.bold, Some(true), "{word}");
    }
}

/// Another line spacing, or another width, leaves the rows at the edge too.
#[test]
fn rows_stay_at_the_edge_when_the_paragraph_changes() {
    for by in [By::Moves, By::Spacing] {
        for (doc, word, _) in all(by) {
            let block = text_blocks(&doc, 0).unwrap().swap_remove(0);
            let mut spaced = doc.clone();
            rewrite_block(&mut spaced, 0, 0, Some(&block.editor_text), &BlockStyle { line_spacing: Some(2.0), ..Default::default() }).unwrap();
            let is = rows(&spaced, 0);
            assert!(is[..3].iter().all(|row| (row.right - edge(&is)).abs() < 0.3), "{by:?}, {word}: {is:#?}");
            assert!(is.iter().zip(rows(&doc, 0)).all(|(a, b)| (a.left - b.left).abs() < 0.1), "{by:?}, {word}: {is:#?}");
            assert!((is[0].baseline - is[1].baseline - 28.0).abs() < 0.01, "{by:?}, {word}: {is:#?}");

            let mut narrow = doc.clone();
            let style = BlockStyle { width: Some(200.0), ..Default::default() };
            rewrite_block(&mut narrow, 0, 0, Some(&block.reflow_text), &style).unwrap();
            let is = rows(&narrow, 0);
            assert!(is[..is.len() - 1].iter().all(|row| (row.right - LEFT - 200.0).abs() < 0.3), "{by:?}, {word}: {is:#?}");
        }
    }
}

/// Rows that end where their text does go on doing so. (Full rows of Chinese letters all end at one edge.)
#[test]
fn uneven_rows_stay_uneven() {
    let [_, (mut doc, word, _)] = all(By::Nothing);
    let (draft, style) = of_word(&doc, 0, word, RangeStyle { size: Some(20.0), ..Default::default() });
    rewrite_block(&mut doc, 0, 0, Some(&draft), &style).unwrap();
    let is = rows(&doc, 0);
    let ends = is[..is.len() - 1].iter().map(|row| row.right);
    let (low, high) = ends.fold((f64::MAX, f64::MIN), |(low, high), end| (low.min(end), high.max(end)));
    assert!(high - low > 3.0, "{is:#?}");
}

/// A paragraph of two rows has one full row, which doesn't tell; the paragraphs around it do. Once an edit has stretched it, it
/// says so itself.
#[test]
fn a_paragraph_of_two_rows_is_as_those_around_it() {
    let content = chinese(By::Moves, &CHINESE, 640.0) + &chinese(By::Moves, &[CHINESE[0], CHINESE[3]], 500.0);
    let mut doc = open(page(&content));
    assert_eq!(text_blocks(&doc, 0).unwrap().len(), 2);
    let (draft, style) = of_word(&doc, 1, "星期一", RangeStyle { size: Some(21.0), ..Default::default() });
    rewrite_block(&mut doc, 0, 1, Some(&draft), &style).unwrap();
    stretched(&doc, 1, "beside another");
    // The other one is gone, and this one is still known to be so.
    halopdf_edit::text::clear_block(&mut doc, 0, 0).unwrap();
    let (draft, style) = of_word(&doc, 0, "年度", RangeStyle { size: Some(28.0), ..Default::default() });
    rewrite_block(&mut doc, 0, 0, Some(&draft), &style).unwrap();
    stretched(&doc, 0, "alone");
}

/// Another alignment takes away what set the words and the letters apart: they stand as close as in the last row.
#[test]
fn rows_that_need_not_reach_the_edge_are_loose_again() {
    for by in [By::Moves, By::Spacing] {
        for ((doc, word, _), (plain, ..)) in all(by).into_iter().zip(all(By::Nothing)) {
            let set = |doc: &Document, align: Align| {
                let mut doc = doc.clone();
                let draft = text_blocks(&doc, 0).unwrap()[0].editor_text.clone();
                rewrite_block(&mut doc, 0, 0, Some(&draft), &BlockStyle { align: Some(align), ..Default::default() }).unwrap();
                rows(&open(saved(&doc)), 0)
            };
            let wide = |rows: &[Row]| rows.iter().map(|row| row.right - row.left).collect::<Vec<_>>();
            for align in [Align::Left, Align::Right, Align::Center] {
                let (is, own) = (wide(&set(&doc, align)), wide(&rows(&plain, 0)));
                assert!(is.iter().zip(&own).all(|(a, b)| (a - b).abs() < 0.3), "{by:?}, {word}, {align:?}: {is:?}, {own:?}");
            }
        }
    }
}

/// Justifying a paragraph with a word in another font and size, and Chinese text, which has no spaces to widen.
#[test]
fn any_paragraph_can_be_justified() {
    for (doc, word, text) in all(By::Nothing) {
        let mut mixed = doc.clone();
        let style = RangeStyle { size: Some(17.0), bold: Some(true), color: Some([0.7, 0.0, 0.0]), ..Default::default() };
        let (draft, style) = of_word(&doc, 0, word, style);
        rewrite_block(&mut mixed, 0, 0, Some(&draft), &style).unwrap();
        for (case, mut doc) in [("one style", doc.clone()), ("several", mixed)] {
            let was = rows(&doc, 0);
            let draft = text_blocks(&doc, 0).unwrap()[0].editor_text.clone();
            rewrite_block(&mut doc, 0, 0, Some(&draft), &BlockStyle { align: Some(Align::Justify), ..Default::default() }).unwrap();
            let doc = open(saved(&doc));
            let is = rows(&doc, 0);
            let edge = was.iter().map(|row| row.right).fold(0.0, f64::max);
            assert!(is[..is.len() - 1].iter().all(|row| (row.right - edge).abs() < 0.3), "{case}, {word}: {is:#?}, to {edge}");
            assert!(
                is.iter().zip(&was).all(|(a, b)| (a.left - b.left).abs() < 0.1 && a.text.trim() == b.text.trim()),
                "{case}, {word}: {is:#?}, {was:#?}"
            );
            assert_eq!(letters(&is.iter().map(|row| row.text.as_str()).collect::<String>()), text, "{case}");
        }
    }
}

/// Words that get shorter or longer leave all rows but the last at the edge, also where no word of the next row has room on the
/// one that changed, and so after one more change.
#[test]
fn rows_reach_the_edge_after_a_change_of_their_words() {
    for by in [By::Moves, By::Spacing] {
        for steps in [[("had asked", "asked"), ("yearly", "whole yearly")], [("on Monday", "today"), ("members", "many members")]] {
            let mut doc = open(latin_page(&latin(by, &LATIN, 640.0)));
            let first = rows(&doc, 0)[0].left;
            for (old, new) in steps {
                let case = format!("{by:?}, {old} to {new}");
                let draft = text_blocks(&doc, 0).unwrap()[0].editor_text.replacen(old, new, 1);
                rewrite_block(&mut doc, 0, 0, Some(&draft), &BlockStyle::default()).unwrap();
                doc = open(saved(&doc));
                let is = stretched(&doc, 0, &case);
                assert_eq!(letters(&is.iter().map(|row| row.text.as_str()).collect::<String>()), letters(&draft), "{case}");
                assert!(is.iter().all(|row| (row.left - first).abs() < 1.5), "{case}: {is:#?}");
            }
        }
    }
}

/// A row whose words were set closer to end at the edge isn't parted when a row is put in below the paragraph.
#[test]
fn rows_set_closer_stay_whole_when_a_row_is_put_in() {
    let own = [
        "The committee met on Monday and read all",
        "of the yearly report. Two of its members had",
        "asked for more time before it was",
        "decided on Tuesday.",
    ];
    for by in [By::Moves, By::Spacing] {
        for more in ["\n", "\nAnd more."] {
            let mut doc = open(latin_page(&latin(by, &own, 640.0)));
            let was = rows(&doc, 0);
            let draft = text_blocks(&doc, 0).unwrap()[0].editor_text.clone() + more;
            rewrite_block(&mut doc, 0, 0, Some(&draft), &BlockStyle::default()).unwrap();
            let is = rows(&open(saved(&doc)), 0);
            let first = |rows: &[Row]| rows.iter().take(4).map(|row| row.text.trim().to_owned()).collect::<Vec<_>>();
            assert_eq!(first(&is), first(&was), "{by:?} {more:?}");
            assert_eq!(is.len(), 4 + usize::from(more.len() > 1), "{by:?} {more:?}: {is:#?}");
        }
    }
}
