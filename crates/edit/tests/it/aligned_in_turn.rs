//! One alignment after another, as someone tries them: the paragraph stays one, between the edges it had.

use std::sync::Arc;

use halopdf_cos::Document;
use halopdf_edit::{Align, BlockStyle, rewrite_block, text_blocks, text_lines};

const ROWS: [&str; 3] = ["The first row of this paragraph is long", "so that its second row goes on down here", "and the third one ends."];

fn paragraph() -> Document {
    let content = format!("BT /F1 16 Tf 18 TL 30 200 Td ({}) Tj T* ({}) Tj T* ({}) Tj ET", ROWS[0], ROWS[1], ROWS[2]);
    let bytes = halopdf_testkit::Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 400 300] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>")
        .stream("", &content)
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        .build();
    Document::open(Arc::new(bytes)).unwrap()
}

/// Sets the paragraph as `style` says and returns its text and where its rows start and end.
fn set(doc: &mut Document, style: &BlockStyle) -> (String, Vec<[f64; 2]>) {
    let own = text_blocks(doc, 0).unwrap().remove(0);
    rewrite_block(doc, 0, 0, Some(&own.editor_text), style).unwrap();
    let blocks = text_blocks(doc, 0).unwrap();
    assert_eq!(blocks.len(), 1, "{style:?} parted it: {:?}", blocks.iter().map(|b| &b.editor_text).collect::<Vec<_>>());
    let lines = text_lines(doc, 0).unwrap();
    (blocks[0].editor_text.clone(), lines.iter().map(|line| [line.rect[0], line.rect[2]]).collect())
}

/// The rows aligned to the right and to the middle start further right than the paragraph does. Justified next, the first stayed
/// where it was and the second was stretched past the edge of the paragraph and of the page, as a paragraph of its own.
#[test]
fn every_alignment_can_follow_every_other() {
    let near = |a: f64, b: f64| (a - b).abs() < 0.5;
    let all = [Align::Left, Align::Center, Align::Right, Align::Justify];
    let align = |align| BlockStyle { align: Some(align), ..BlockStyle::default() };
    let [left, right] = [30.0, set(&mut paragraph(), &align(Align::Left)).1[1][1]];
    for first in all {
        for next in all.into_iter().filter(|next| *next != first) {
            let mut doc = paragraph();
            set(&mut doc, &align(first));
            let (text, rows) = set(&mut doc, &align(next));
            assert_eq!(text, ROWS.join("\n"), "{first:?}, then {next:?}");
            for [from, to] in rows {
                let as_asked = match next {
                    Align::Center => near(from - left, right - to),
                    Align::Right => near(to, right),
                    _ => near(from, left),
                };
                assert!(as_asked && from > left - 0.5 && to < right + 0.5, "{first:?}, then {next:?}: from {from} to {to}");
            }
        }
    }
}

/// Larger letters fill the rows again, which still end at the right edge.
#[test]
fn rows_aligned_to_the_right_stay_there_when_they_are_filled_again() {
    let mut doc = paragraph();
    let (_, before) = set(&mut doc, &BlockStyle { align: Some(Align::Right), ..BlockStyle::default() });
    let (text, rows) = set(&mut doc, &BlockStyle { size: Some(18.0), ..BlockStyle::default() });
    assert_eq!(text.split_whitespace().collect::<Vec<_>>(), ROWS.join(" ").split_whitespace().collect::<Vec<_>>());
    assert!(rows.len() > 3 && rows.iter().all(|row| (row[1] - before[1][1]).abs() < 0.5 && row[0] > before[1][0] - 0.5), "{rows:?}");
}
