//! A paragraph says how it lies: its frame runs along its text, whichever way that runs.

use halopdf_cos::Document;
use halopdf_edit::text::ocr_words;
use halopdf_edit::{reading_blocks, text_blocks};
use halopdf_testkit::Pdf;

/// `rows` 14 points apart, set along a line that climbs by `degrees` from `x`, `y`.
fn set(degrees: f64, [x, y]: [f64; 2], rows: &[&str]) -> String {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let row = |(i, text): (usize, &&str)| {
        let below = 14.0 * i as f64;
        format!("{cos:.6} {sin:.6} {:.6} {cos:.6} {:.4} {:.4} Tm ({text}) Tj\n", -sin, x + below * sin, y - below * cos)
    };
    rows.iter().enumerate().map(row).collect()
}

/// A page with `rows` along a line that climbs by `degrees` from (200, 300).
fn page(degrees: f64, rows: &[&str]) -> Document {
    drawing(&format!("BT /F1 12 Tf\n{}ET", set(degrees, [200.0, 300.0], rows)))
}

fn drawing(content: &str) -> Document {
    let bytes = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 600] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>")
        .stream("", content.as_bytes())
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        .build();
    Document::open(std::sync::Arc::new(bytes)).unwrap()
}

#[test]
fn a_paragraphs_frame_runs_along_its_text() {
    let level = text_blocks(&page(0.0, &["Along the slant", "and under it"]), 0).unwrap();
    assert_eq!(level.len(), 1);
    let near = |a: f64, b: f64| (a - b).abs() < 0.01;
    assert!(level[0].frame.is_level() && level[0].frame.bounds().iter().zip(level[0].rect).all(|(a, b)| near(*a, b)), "{:?}", level[0]);
    for degrees in [-35.0, 15.0, 90.0, 180.0] {
        let blocks = text_blocks(&page(degrees, &["Along the slant", "and under it"]), 0).unwrap();
        assert_eq!(blocks.len(), 1, "{degrees}: {blocks:?}");
        let (frame, turned) = (blocks[0].frame, level[0].frame);
        assert!(near(frame.size[0], turned.size[0]) && near(frame.size[1], turned.size[1]), "as long and high as level: {frame:?} for {turned:?}");
        assert!(near(frame.along[1].atan2(frame.along[0]).to_degrees().rem_euclid(360.0), degrees.rem_euclid(360.0)), "{degrees}: {frame:?}");
        // Its first baseline starts at (200, 300), below the top by as much as the level one's.
        let start = frame.own([200.0, 300.0]);
        assert!(near(start[0], turned.own([200.0, 300.0])[0]) && near(start[1], turned.own([200.0, 300.0])[1]), "{degrees}: {start:?}");
        let ([x0, y0, x1, y1], rect) = (frame.bounds(), blocks[0].rect);
        let around = x0 < rect[0] + 0.01 && y0 < rect[1] + 0.01 && x1 > rect[2] - 0.01 && y1 > rect[3] - 0.01;
        assert!(around, "{degrees}: {:?} in {frame:?}", blocks[0].rect);
    }
}

/// The words of a scan: three rows of text, and a watermark that says the same three times, close together. Each copy is by itself,
/// also where the paragraphs are read; the rows it lies on stay one paragraph there, and none has the watermark's words.
#[test]
fn copies_of_a_watermark_are_paragraphs_of_their_own() {
    let rows = ["The first row of the text goes on", "in the second row of the text and", "ends in the third."];
    let text = set(0.0, [100.0, 400.0], &rows);
    let mark = set(35.0, [120.0, 330.0], &["SAMPLE ONLY", "SAMPLE ONLY", "SAMPLE"]);
    let doc = drawing(&format!("BT 3 Tr /F1 12 Tf\n{text}{mark}ET"));
    let blocks = text_blocks(&doc, 0).unwrap();
    assert_eq!(blocks.len(), 6, "{blocks:?}");
    let slant = |along: [f64; 2]| along[1].atan2(along[0]).to_degrees();
    assert!(blocks[3..].iter().all(|b| (slant(b.frame.along) - 35.0).abs() < 0.01), "{blocks:?}");
    let read: Vec<String> = reading_blocks(&doc, 0).unwrap().into_iter().map(|b| b.text).collect();
    assert_eq!(read, [rows.join(" ").as_str(), "SAMPLE ONLY", "SAMPLE ONLY", "SAMPLE"]);
}

/// Recognized words lie as their row does: each has a box of its own along it, in reading order, whichever way it runs.
#[test]
fn recognized_words_have_boxes_along_their_row() {
    let level = words(0.0);
    for degrees in [15.0, -35.0, 90.0, 180.0, -90.0] {
        let turned = words(degrees);
        assert_eq!(turned.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), ["Along", "the", "slant"], "{degrees}");
        let first = turned[0].at;
        for (word, flat) in turned.iter().zip(&level) {
            let near = |a: f64, b: f64| (a - b).abs() < 0.02;
            assert!(near(word.at.size[0], flat.at.size[0]) && near(word.at.size[1], flat.at.size[1]), "{degrees}: {word:?} for {flat:?}");
            assert!(near(word.at.along[1].atan2(word.at.along[0]).to_degrees().rem_euclid(360.0), degrees.rem_euclid(360.0)), "{degrees}: {word:?}");
            // As far along the row as when it is level, and as far from its top.
            let (start, wanted) = (first.own(word.at.origin), level[0].at.own(flat.at.origin));
            assert!(near(start[0], wanted[0]) && near(start[1], wanted[1]), "{degrees}: {start:?} for {wanted:?}");
            let (own, around) = (word.at.bounds(), word.rect);
            assert!(own.iter().zip(around).all(|(a, b)| near(*a, b)), "{degrees}: {own:?} in {around:?}");
        }
    }
    assert!(level.iter().all(|w| w.at == halopdf_geom::Tilted::level_up(w.rect)), "a level word's box is its rectangle");
}

/// The words of an invisible row, each drawn by itself, along a line that climbs by `degrees`.
fn words(degrees: f64) -> Vec<halopdf_edit::text::OcrWord> {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let word = |(text, x): (&str, f64)| {
        format!("{cos:.6} {sin:.6} {:.6} {cos:.6} {:.4} {:.4} Tm ({text}) Tj\n", -sin, 300.0 + x * cos, 300.0 + x * sin)
    };
    let content = format!("BT 3 Tr /F1 12 Tf\n{}ET", [("Along", 0.0), ("the", 35.0), ("slant", 55.0)].map(word).concat());
    let bytes = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 600] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>")
        .stream("", content.as_bytes())
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        .build();
    let doc = Document::open(std::sync::Arc::new(bytes)).unwrap();
    ocr_words(&doc, 0, 0).unwrap().unwrap().concat()
}
