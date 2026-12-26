//! Text that runs along a slant, up the page or upside down is changed as level text is: a few of its letters, the format of a
//! part of it, and a draft of it looks as the page does once it is applied.

use std::sync::Arc;

use halopdf_engine::{BlockStyle, DocId, Edit, RangeStyle, Session, TextBlock, Tilted};
use halopdf_testkit::Pdf;

use crate::support::pdf;

const ANGLES: [f64; 6] = [0.0, 2.0, 15.0, -35.0, 90.0, 180.0];

/// Two rows with a bold word, along a line that climbs by `degrees` from (260, 300), and level text above them. The page is shown
/// turned by `rotate`.
fn page(degrees: f64, rotate: u16) -> Vec<u8> {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let at = |along: f64, below: f64| {
        let (x, y) = (260.0 + along * cos + below * sin, 300.0 + along * sin - below * cos);
        format!("{cos:.6} {sin:.6} {:.6} {cos:.6} {x:.4} {y:.4} Tm", -sin)
    };
    let content = format!(
        "0 g BT /F1 10 Tf 40 560 Td (Level text at the top of the page) Tj ET\n0.1 0.2 0.5 rg BT /F1 12 Tf {} (The committee met on ) Tj /F2 12 Tf (Monday) Tj ET\n\
         BT /F1 12 Tf {} (to read the report of the year.) Tj ET\n",
        at(0.0, 0.0),
        at(0.0, 14.0)
    );
    holding(&content, rotate)
}

/// A page that draws `content`, shown turned by `rotate`.
fn holding(content: &str, rotate: u16) -> Vec<u8> {
    Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 600] >>")
        .obj(format!("<< /Type /Page /Parent 2 0 R /Rotate {rotate} /Contents 4 0 R /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> >>"))
        .stream("", content.as_bytes())
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>")
        .build()
}

fn open(bytes: Vec<u8>) -> (Session, DocId) {
    let mut s = Session::new();
    let id = s.open("slanted.pdf", None, Arc::new(bytes), None).unwrap();
    (s, id)
}

/// The number of the paragraph that says `word`, and the paragraph.
fn with(s: &Session, id: DocId, word: &str) -> (usize, TextBlock) {
    let blocks = s.get(id).unwrap().text_blocks(0);
    let at = blocks.iter().position(|b| b.editor_text.contains(word)).unwrap_or_else(|| panic!("{word}: {blocks:?}"));
    (at, blocks[at].clone())
}

fn near(a: &[f64], b: &[f64], by: f64) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < by)
}

fn degrees(frame: &Tilted) -> f64 {
    frame.along[1].atan2(frame.along[0]).to_degrees().rem_euclid(360.0)
}

#[test]
fn a_few_letters_of_slanted_text_change_as_those_of_level_text_do() {
    let edited = |angle: f64, rotate: u16| {
        let (mut s, id) = open(page(angle, rotate));
        let before = s.save_bytes(id).unwrap();
        let ((block, own), fresh) = (with(&s, id, "committee"), with(&s, id, "Level"));
        assert_eq!(own.rows.len(), 2, "{angle}: {own:?}");
        let text = own.editor_text.replace("Monday", "Wednesday");
        s.apply(id, Edit::EditTextBlock { page: 0, block, text: text.clone(), style: BlockStyle::default() }).unwrap();
        let (_, now) = with(&s, id, "Wednesday");
        let words = |text: &str| text.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(words(&now.editor_text), words(&text), "{angle}");
        let lines = s.get(id).unwrap().text_lines(0);
        let bold: String = lines.iter().filter(|line| line.bold).map(|line| line.text.trim()).collect();
        assert_eq!(bold, "Wednesday", "{angle}: the letters keep the look of those they stand for");
        assert_eq!(with(&s, id, "Level").1.rect, fresh.1.rect, "{angle}");
        s.undo(id).unwrap();
        assert_eq!(with(&s, id, "Monday").1.editor_text, own.editor_text, "{angle}: one step takes it back");
        assert_eq!(s.save_bytes(id).unwrap(), before, "{angle}");
        (own.frame, now.frame)
    };
    let (level, level_now) = edited(0.0, 0);
    for (angle, rotate) in ANGLES.iter().flat_map(|angle| [(*angle, 0), (*angle, 90)]) {
        let (was, now) = edited(angle, rotate);
        assert!(near(&was.size, &level.size, 0.02), "{angle}: {was:?}");
        assert!(near(&now.size, &level_now.size, 0.05), "{angle}: {now:?} where level text has {level_now:?}");
        assert!(near(&now.origin, &was.origin, 0.02), "{angle}: it starts where it did: {now:?}, {was:?}");
        assert!((degrees(&now) - angle.rem_euclid(360.0)).abs() < 0.01, "{angle}: {now:?}");
    }
}

#[test]
fn a_part_of_slanted_text_takes_a_format() {
    for angle in ANGLES {
        let (mut s, id) = open(page(angle, 0));
        let (block, own) = with(&s, id, "committee");
        let at = own.editor_text.find("report").unwrap();
        let red = RangeStyle { range: at..at + 6, color: Some([1.0, 0.0, 0.0]), underline: Some(true), ..RangeStyle::default() };
        let style = BlockStyle { ranges: vec![red], ..BlockStyle::default() };
        s.apply(id, Edit::EditTextBlock { page: 0, block, text: own.editor_text.clone(), style }).unwrap();
        let lines = s.get(id).unwrap().text_lines(0);
        let red: String = lines.iter().filter(|line| line.color == [1.0, 0.0, 0.0]).map(|line| line.text.trim()).collect();
        assert_eq!(red, "report", "{angle}: {lines:?}");
        let (_, now) = with(&s, id, "report");
        assert!(near(&now.frame.origin, &own.frame.origin, 0.05) && near(&now.frame.size, &own.frame.size, 0.1), "{angle}: {:?}", now.frame);
        assert!(
            now.decor.iter().any(|(range, decor)| decor.underline && own.editor_text.get(range.clone()) == Some("report")),
            "{angle}: {:?}",
            now.decor
        );
    }
}

/// While slanted text is typed in, the page without it and the picture of the draft over that look as the page does once the
/// draft is applied, and its rows hold the letters where they are then.
#[test]
fn a_draft_of_slanted_text_looks_as_it_will_once_it_is_applied() {
    const SCALE: f32 = 2.0;
    for (angle, rotate) in ANGLES.iter().flat_map(|angle| [(*angle, 0), (*angle, 90), (*angle, 270)]) {
        let (mut s, id) = open(page(angle, rotate));
        let doc = s.get(id).unwrap();
        let (block, own) = with(&s, id, "committee");
        let text = own.editor_text.replace("Monday", "some other day").replace("year.", "year");
        let page = doc.text_edit_preview(0, block).unwrap().render_background(SCALE).unwrap();
        let (wide, mut picture) = (page.width, page.rgba.to_vec());
        let draft = doc.text_draft(0, block, &text, &BlockStyle::default()).unwrap();
        assert!(draft.rows.iter().map(|row| row.cells.len()).sum::<usize>() + 1 >= text.chars().count(), "{angle}, {rotate}: {:?}", draft.rows);
        assert_eq!(draft.frame == Tilted::default(), angle == 0.0 && rotate == 0);
        let (tile, letters) = draft.draw(SCALE, None).unwrap();
        for y in 0..letters.height {
            for x in 0..letters.width {
                let (from, to) = (((y * letters.width + x) * 4) as usize, (((tile.y + y) * wide + tile.x + x) * 4) as usize);
                let over = 255 - u32::from(letters.rgba[from + 3]);
                for channel in 0..3 {
                    let under = u32::from(picture[to + channel]) * over / 255;
                    picture[to + channel] = (u32::from(letters.rgba[from + channel]) + under).min(255) as u8;
                }
            }
        }
        // Where the first letter of the last row is: ink is there, and none before it.
        let row = draft.rows.last().unwrap();
        let dark = |x: f64, y: f64| {
            let [x, y] = draft.frame.point([x, y]).map(|v| (v * f64::from(SCALE)) as u32);
            picture[((y * wide + x) * 4) as usize] < 128
        };
        let cells = |from: f64, to: f64| {
            let inked = |x: i32, y: i32| dark(from + (to - from) * f64::from(x) / 20.0, row.top + (row.bottom - row.top) * f64::from(y) / 20.0);
            (0..=20).any(|x| (0..=20).any(|y| inked(x, y)))
        };
        assert!(cells(row.cells[0][0], row.cells[0][1]) && !cells(row.left - 8.0, row.left - 1.0), "{angle}, {rotate}: {row:?}");
        s.apply(id, Edit::EditTextBlock { page: 0, block, text, style: BlockStyle::default() }).unwrap();
        let applied = pdf::render(&s.get(id).unwrap().display.clone(), 0, SCALE).2;
        let far = picture.iter().zip(&applied).filter(|(a, b)| a.abs_diff(**b) > 24).count();
        assert_eq!(far, 0, "{angle}, {rotate}: the draft isn't what is applied");
    }
}

/// Slanted text is measured along itself, also words recognized on a scan: a letter more makes it longer, and no higher.
#[test]
fn slanted_text_is_measured_along_itself() {
    for (angle, shown) in ANGLES.iter().flat_map(|angle| [(*angle, "0 Tr"), (*angle, "3 Tr")]) {
        let (sin, cos) = f64::to_radians(angle).sin_cos();
        let content = format!("BT {shown} /F1 12 Tf {cos:.6} {sin:.6} {:.6} {cos:.6} 300 300 Tm (Along the slant) Tj ET", -sin);
        let (s, id) = open(holding(&content, 0));
        let (doc, (block, own)) = (s.get(id).unwrap(), with(&s, id, "slant"));
        assert_eq!(own.invisible, shown == "3 Tr");
        for (text, longer) in [("Along the slant", false), ("Along the slants", true)] {
            let [left, bottom, right, top] = doc.text_edit_layout(0, block, text, &BlockStyle::default()).unwrap().draft_rect.unwrap();
            let [long, high] = own.frame.size;
            assert!((top - bottom - high).abs() < 0.3 * high, "{angle}, {shown}, {text}: {} high for {high}", top - bottom);
            let more = right - left - long;
            assert!(if longer { (1.0..12.0).contains(&more) } else { more.abs() < 0.1 }, "{angle}, {shown}, {text}: {more} longer");
        }
    }
}

/// It is told of a draft that it runs over other text where it does, not where only the upright boxes round the two meet, nor of
/// text that lies over other text anyway, as a watermark does.
#[test]
fn a_slanted_draft_over_other_text_says_so() {
    for angle in [15.0, 60.0, 90.0] {
        let (sin, cos) = f64::to_radians(angle).sin_cos();
        // A row along the slant, and level text `along` it and `above` it.
        let says_so = |along: f64, above: f64, text: &str| {
            let (x, y) = (100.0 + along * cos - above * sin, 100.0 + along * sin + above * cos);
            let content = format!(
                "BT /F1 12 Tf {cos:.6} {sin:.6} {:.6} {cos:.6} 100 100 Tm (Along the slant) Tj ET\nBT /F1 12 Tf 1 0 0 1 {x:.4} {y:.4} Tm (IIIII) Tj ET",
                -sin
            );
            let (s, id) = open(holding(&content, 0));
            let layout = s.get(id).unwrap().text_edit_layout(0, with(&s, id, "slant").0, text, &BlockStyle::default());
            layout.unwrap().over_text
        };
        let longer = "Along the slant and on";
        // Its middle is on the row, whichever way that runs.
        assert!(!says_so(100.0, 5.0, "Along the slants"), "{angle}: it ends before the other");
        assert!(says_so(100.0, 5.0, longer), "{angle}");
        assert!(!says_so(100.0, 60.0, longer), "{angle}: it goes on beside the other");
        assert!(!says_so(30.0, 0.0, longer), "{angle}: it lies over it already");
    }
}

/// Whether a draft `text` of the slanted row of a page that draws `content` is told to run over other text.
fn runs_over(content: &str, text: &str) -> bool {
    let (s, id) = open(holding(content, 0));
    s.get(id).unwrap().text_edit_layout(0, with(&s, id, "slant").0, text, &BlockStyle::default()).unwrap().over_text
}

/// So it is told where the upright boxes round the two met before.
#[test]
fn a_slanted_draft_over_a_long_row_says_so() {
    for angle in [35.0, 60.0] {
        let (sin, cos) = f64::to_radians(angle).sin_cos();
        let (x, y, row) = (112.0 * cos, 96.0 + 112.0 * sin, "I".repeat(60));
        let content = format!(
            "BT /F1 12 Tf {cos:.6} {sin:.6} {:.6} {cos:.6} 100 100 Tm (Along the slant) Tj ET\nBT /F1 12 Tf {x:.4} {y:.4} Td ({row}) Tj ET",
            -sin
        );
        assert!(!runs_over(&content, "Along the slants"), "{angle}: it ends before the row");
        assert!(runs_over(&content, "Along the slant and on"), "{angle}");
    }
}

/// And where the other's letters are so large that only a small part of them is run over.
#[test]
fn a_slanted_draft_over_the_foot_of_large_letters_says_so() {
    let content = "BT /F1 12 Tf 0 1 -1 0 300 100 Tm (Along the slant) Tj ET\nBT /F1 54 Tf 280 202 Td (III) Tj ET";
    assert!(!runs_over(content, "Along the slants") && runs_over(content, "Along the slant and"));
}
