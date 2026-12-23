//! Larger or smaller letters fill the rows of their paragraph again from the row they are in, as a word processor does: rows
//! are as full as they were, high enough for their largest letters, and those the change doesn't reach stay as they are.
//! Taking the change back brings the rows back.

use halopdf_cos::Document;
use halopdf_edit::{BlockStyle, RangeStyle, TextLine, rewrite_block, text_blocks, text_lines};

use super::clipped_rows::{Cjk, Drawn, MAKERS, ROWS, all_text, made, open, page, saved};

/// The paragraph of several rows: its index, its text and its rows.
fn paragraph(doc: &Document) -> (usize, String, Vec<TextLine>) {
    let blocks = text_blocks(doc, 0).unwrap();
    let (index, block) = blocks.iter().enumerate().max_by_key(|(_, b)| b.rows.len()).unwrap();
    let lines = text_lines(doc, 0).unwrap();
    let mut own: Vec<TextLine> = block.lines.iter().map(|i| lines[*i].clone()).collect();
    own.sort_by(|a, b| b.baseline()[1].total_cmp(&a.baseline()[1]).then(a.rect[0].total_cmp(&b.rect[0])));
    (index, block.editor_text.clone(), own)
}

/// The rows from the top: their text, baseline, right end and largest letters.
#[derive(Clone, Debug)]
struct Row {
    text: String,
    baseline: f64,
    left: f64,
    right: f64,
    size: f64,
}

fn rows(doc: &Document) -> Vec<Row> {
    let mut out: Vec<Row> = Vec::new();
    for line in paragraph(doc).2 {
        let (y, right) = (line.baseline()[1], line.ink.last().map_or(line.rect[2], |r| r[2]));
        match out.last_mut().filter(|row| (row.baseline - y).abs() < 1.0) {
            Some(row) => {
                row.text += &line.text;
                (row.right, row.size) = (row.right.max(right), row.size.max(line.size));
            }
            None => out.push(Row { text: line.text.clone(), baseline: y, left: line.rect[0], right, size: line.size }),
        }
    }
    out
}

/// Gives `word` of the paragraph the size `size`.
fn resize(doc: &mut Document, word: &str, size: f64) {
    let (index, text, _) = paragraph(doc);
    // The word may go over a break of the rows.
    let mut from = None;
    for (at, _) in text.char_indices() {
        let mut rest = text[at..].char_indices().filter(|(_, c)| *c != '\n');
        if word.chars().all(|c| rest.next().is_some_and(|(_, own)| own == c)) {
            let end = rest.next().map_or(text.len(), |(i, _)| at + i);
            from = Some((at, end));
            break;
        }
    }
    let (from, to) = from.unwrap_or_else(|| panic!("{word:?} in {text:?}"));
    let to = from + text[from..to].trim_end_matches('\n').len();
    let style = BlockStyle { ranges: vec![RangeStyle { range: from..to, size: Some(size), ..Default::default() }], ..Default::default() };
    rewrite_block(doc, 0, index, Some(&text), &style).unwrap();
}

fn texts(rows: &[Row]) -> Vec<String> {
    rows.iter().map(|row| row.text.trim().to_owned()).collect()
}

/// No row's letters reach into those of the row above or below: ascents and descents of a Chinese font.
fn apart(rows: &[Row]) -> bool {
    rows.windows(2).all(|pair| pair[0].baseline - pair[1].baseline >= 0.12 * pair[0].size + 0.8 * pair[1].size)
}

#[test]
fn rows_are_filled_again_from_the_one_that_changed() {
    for maker in MAKERS {
        let mut doc = open(made(maker));
        let was = rows(&doc);
        assert_eq!(texts(&was), ROWS, "{maker:?}");
        resize(&mut doc, "两位委员", 21.0);
        let is = rows(&open(saved(&doc)));
        let case = format!("{maker:?}: {is:#?}");
        // Two more letters' width in the second row: the last ones go on in the third.
        assert_eq!(texts(&is), [ROWS[0], "内容。两位委员希望再有一些时间，把数", "字看清楚，然后才决定。"], "{case}");
        assert!((is[0].baseline - was[0].baseline).abs() < 0.01 && (is[0].right - was[0].right).abs() < 0.01, "{case}");
        assert!(is[1].right > was[0].right - 14.0 && is[1].right < was[0].right + 0.6, "{case}: the row is full");
        assert!(is.iter().all(|row| (row.left - was[0].left).abs() < 0.1), "{case}");
        // As much higher as its largest letters, and no more.
        let step = 20.0 * (0.2 * 14.0 + 0.8 * 21.0) / 14.0;
        assert!((is[0].baseline - is[1].baseline - step).abs() < 0.01, "{case}");
        assert!(apart(&is), "{case}");
    }
}

/// A row that needs more than one row's room fills others below it, and a row whose end is where it was leaves those below as
/// they are, only further down.
#[test]
fn rows_the_change_does_not_reach_stay_whole() {
    let font = Cjk::of(&all_text());
    let long = [
        "委员会在星期一开会，读完了年度报告的全部",
        "内容两位委员希望再有一些时间把数字看清楚",
        "委员会在星期一开会，读完了年度报告的全部",
        "内容两位委员希望再有一些时间把数字看清楚",
        "然后才决定。",
    ];
    let mut content = String::new();
    for (i, row) in long.iter().enumerate() {
        content += &format!("BT /F1 14 Tf 100 {} Td <{}> Tj ET\n", 640.0 - 20.0 * i as f64, font.codes(row));
    }
    let bytes = page(&content);
    let mut doc = open(bytes.clone());
    // Smaller letters in the second row let letters of the third in, and all below follow.
    resize(&mut doc, "两位委员希望", 7.0);
    let smaller = rows(&doc);
    assert_eq!(
        texts(&smaller),
        [
            long[0],
            "内容两位委员希望再有一些时间把数字看清楚委员会",
            "在星期一开会，读完了年度报告的全部内容两",
            "位委员希望再有一些时间把数字看清楚然后才",
            "决定。"
        ]
    );
    // Letters as wide as before in all: every row starts where it did.
    let mut doc = open(bytes.clone());
    resize(&mut doc, "两位委员希望", 14.05);
    let is = rows(&doc);
    assert_eq!(texts(&is), long);
    let (a, b) = (Drawn::of(bytes), Drawn::of(saved(&doc)));
    assert_eq!(b.changed(&a, 655.0, 792.0) + b.changed(&a, 640.0 - 4.0, 660.0), 0, "the first row stays as it is, pixel for pixel");
}

/// Larger by three steps and smaller by three: the letters, the rows and their places are what they were. So they are when the
/// file is saved and opened at every step.
#[test]
fn as_many_steps_back_bring_the_rows_back() {
    for maker in MAKERS {
        for word in ["委员会在", "两位委员希望再有一些时间", "全部内容。两位", "清楚"] {
            let bytes = made(maker);
            let mut doc = open(bytes.clone());
            let was = rows(&doc);
            for size in [16.0, 18.0, 24.0, 18.0, 16.0, 14.0] {
                resize(&mut doc, word, size);
                doc = open(saved(&doc));
                let is = rows(&doc);
                assert!(apart(&is), "{maker:?} {word} {size}: {is:#?}");
                let room = was[0].right + 0.6;
                assert!(is.iter().all(|row| row.right < room), "{maker:?} {word} {size}: {is:#?}");
            }
            let is = rows(&doc);
            assert_eq!(texts(&is), texts(&was), "{maker:?} {word}");
            for (a, b) in is.iter().zip(&was) {
                let same = |a: f64, b: f64| (a - b).abs() < 0.02;
                assert!(same(a.baseline, b.baseline) && same(a.right, b.right) && same(a.size, b.size), "{maker:?} {word}: {a:?}, {b:?}");
            }
            // Drawn as before, too, but for the rounding of places to a hundredth of a point.
            let (a, b) = (Drawn::of(bytes), Drawn::of(saved(&doc)));
            let far = a.pixels.iter().zip(&b.pixels).filter(|(a, b)| a[0].abs_diff(b[0]) > 40).count();
            assert_eq!(far, 0, "{maker:?} {word}");
        }
    }
}

/// The whole paragraph larger, as a change of all its letters and as one of the paragraph; the rows under an indented first
/// one start and end where they did.
#[test]
fn a_whole_paragraph_fills_its_rows_again() {
    let font = Cjk::of(&all_text());
    let first = &ROWS[0][..ROWS[0].len() - "全部".len()];
    let rest = ["全部内容。两位委员希望再有一些时间，把数", "字看清楚，然后才决定。"];
    let mut content = format!("BT /F1 14 Tf 128 640 Td <{}> Tj ET\n", font.codes(first));
    for (i, row) in rest.iter().enumerate() {
        content += &format!("BT /F1 14 Tf 100 {} Td <{}> Tj ET\n", 620.0 - 20.0 * i as f64, font.codes(row));
    }
    let bytes = page(&content);
    let all: String = [first].into_iter().chain(rest).collect();
    for (case, style) in [
        ("letters", BlockStyle { ranges: vec![RangeStyle { range: 0..0, size: Some(16.8), ..Default::default() }], ..Default::default() }),
        ("paragraph", BlockStyle { size: Some(16.8), ..Default::default() }),
        ("turned to one style", BlockStyle { char_spacing: Some(2.8), ..Default::default() }),
    ] {
        let mut doc = open(bytes.clone());
        let was = rows(&doc);
        let (index, text, _) = paragraph(&doc);
        let mut style = style;
        style.ranges.iter_mut().for_each(|range| range.range = 0..text.len());
        rewrite_block(&mut doc, 0, index, Some(&text), &style).unwrap();
        let is = rows(&doc);
        let case = format!("{case}: {is:#?}");
        assert_eq!(texts(&is).concat(), all, "{case}");
        assert_eq!(is.len(), 4, "{case}");
        assert!((is[0].left - 128.0).abs() < 0.1 && is[1..].iter().all(|row| (row.left - 100.0).abs() < 0.1), "{case}");
        let right = was[1].right;
        assert!(is[..3].iter().all(|row| row.right < right + 0.6 && row.right > right - 2.0 * 16.8), "{case}: ends at {right}");
        let steps: Vec<f64> = is.windows(2).map(|pair| pair[0].baseline - pair[1].baseline).collect();
        assert!(steps.iter().all(|step| (step - steps[0]).abs() < 0.01) && apart(&is), "{case}: {steps:?}");
    }
}

/// The first row of a paragraph is set in by two letters, as in most Chinese text, and belongs to it also where the second one
/// ends a little earlier: letters made larger in it push others into the next. A closing of two short lines is no paragraph.
#[test]
fn an_indented_first_row_goes_on_into_the_next() {
    let font = Cjk::of(&all_text());
    let show = |rows: &[(f64, &str)]| {
        let row = |(i, (x, row)): (usize, &(f64, &str))| format!("BT /F1 14 Tf {x} {} Td <{}> Tj ET\n", 640.0 - 20.0 * i as f64, font.codes(row));
        open(page(&rows.iter().enumerate().map(row).collect::<String>()))
    };
    let mut doc =
        show(&[(128.0, "委员会在星期一开会，读完了年度报告的"), (100.0, "全部内容。两位委员希望再有一些时间，清"), (100.0, "楚，然后才决定。")]);
    assert_eq!(text_blocks(&doc, 0).unwrap().len(), 1);
    resize(&mut doc, "星期一", 21.0);
    let is = rows(&doc);
    assert_eq!(texts(&is), ["委员会在星期一开会，读完了年度报", "告的全部内容。两位委员希望再有一些时间，", "清楚，然后才决定。"], "{is:#?}");
    let closing = show(&[(128.0, "希望"), (100.0, "数字")]);
    assert_eq!(text_blocks(&closing, 0).unwrap().len(), 2);
}

/// Words are kept whole and a paragraph's end stays its end, also with others in the same block; a typed break is one.
#[test]
fn words_and_the_ends_of_paragraphs_stay() {
    let rows_of = [
        "The committee met on Monday and read",
        "all of the yearly report. Two of its",
        "members had asked for time.",
        "Then it was decided to read it again",
        "on Tuesday.",
    ];
    let show = |rows: &[&str]| {
        let mut content = String::new();
        for (i, row) in rows.iter().enumerate() {
            content += &format!("BT /F3 14 Tf 100 {} Td ({row}) Tj ET\n", 640.0 - 18.0 * i as f64);
        }
        content
    };
    let bytes = halopdf_testkit::Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F3 5 0 R >> >> >>")
        .stream("", show(&rows_of))
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        .build();
    let mut doc = open(bytes.clone());
    let was = rows(&doc);
    assert_eq!(texts(&was), rows_of);
    resize(&mut doc, "committee", 20.0);
    let is = rows(&doc);
    let case = format!("{is:#?}");
    assert_eq!(texts(&is)[..2], ["The committee met on Monday and".to_owned(), "read all of the yearly report. Two of its".to_owned()], "{case}");
    // The last row of the first paragraph is short, and the next one starts a row of its own.
    assert_eq!(texts(&is)[3..], rows_of[3..].iter().map(|row| (*row).to_owned()).collect::<Vec<_>>(), "{case}");
    assert!(apart(&is), "{case}");
    resize(&mut doc, "committee", 14.0);
    assert_eq!(texts(&rows(&doc)), rows_of);
}

/// A paragraph of twenty rows, some of its letters made larger: how long it takes, the best of a few times.
#[test]
fn twenty_rows_take_a_moment() {
    let font = Cjk::of(&all_text());
    let row = "委员会在星期一开会，读完了年度报告的全部";
    let mut content = String::new();
    for i in 0..20 {
        content += &format!("BT /F1 14 Tf 100 {} Td <{}> Tj ET\n", 700.0 - 20.0 * f64::from(i), font.codes(row));
    }
    let doc = open(page(&content));
    let mut best = std::time::Duration::MAX;
    for _ in 0..5 {
        let mut doc = doc.clone();
        let began = std::time::Instant::now();
        resize(&mut doc, "读完了", 21.0);
        best = best.min(began.elapsed());
        assert_eq!(rows(&doc).len(), 21);
    }
    println!("twenty rows, three letters larger: {best:?}");
    // Generous: this runs beside other tests, on any machine.
    assert!(best.as_millis() < 400, "{best:?}");
}
