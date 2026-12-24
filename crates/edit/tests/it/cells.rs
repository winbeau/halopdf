//! What is typed in a cell of a table stays where the cell holds it: a number at its right edge, a heading over its middle, a
//! name at its left, and none of them over the rules beside it.

use std::sync::Arc;

use halopdf_cos::{Document, SaveOptions, write_full};
use halopdf_edit::{BlockStyle, TextLine, rewrite_block, text_blocks, text_lines};
use halopdf_render::{PageRenderer, RenderRequest};

/// Where the rules of the table are, and how large its letters.
const RULES: [f64; 3] = [100.0, 170.0, 240.0];
const SIZE: f64 = 10.0;

/// How wide `text` is in Helvetica.
fn wide(text: &str) -> f64 {
    text.chars().map(|c| halopdf_fonts::Std14::Helvetica.text_width(c.encode_utf8(&mut [0; 4]), SIZE)).sum()
}

/// A table of two columns, names at the left and numbers at the right, with its headings over the middles.
fn table(rows: &[(&str, &str)], ruled: bool) -> Vec<u8> {
    let mut content = String::new();
    let cell = |x: f64, y: f64, text: &str| format!("BT /F1 {SIZE} Tf {x:.3} {y} Td ({text}) Tj ET\n");
    for (i, (name, number)) in rows.iter().enumerate() {
        let y = 700.0 - 20.0 * i as f64;
        let middle = |column: usize, text: &str| 0.5 * (RULES[column] + RULES[column + 1]) - 0.5 * wide(text);
        let (left, right) = if i == 0 { (middle(0, name), middle(1, number)) } else { (RULES[0] + 2.0, RULES[2] - 2.0 - wide(number)) };
        content.push_str(&cell(left, y, name));
        content.push_str(&cell(right, y, number));
        if ruled {
            RULES.iter().for_each(|x| content.push_str(&format!("{x} {} 0.5 20 re f\n", y - 6.0)));
        }
    }
    document(&content)
}

/// A page with `content`, whose font `F1` is Helvetica.
fn document(content: &str) -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_owned(),
    ];
    let (mut out, mut offsets) = (b"%PDF-1.7\n".to_vec(), Vec::new());
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{body}\nendobj\n", i + 1).bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    offsets.iter().for_each(|at| out.extend(format!("{at:010} 00000 n \n").bytes()));
    out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).bytes());
    out
}

const ROWS: [(&str, &str); 4] = [("Region", "Total"), ("North", "1,204.5"), ("East", "905.2"), ("South", "2,310.8")];

/// The table with `old` changed to `new`, and the row that has it then.
fn typed(bytes: Vec<u8>, old: &str, new: &str) -> (Vec<u8>, TextLine) {
    let mut doc = Document::open(Arc::new(bytes)).unwrap();
    let blocks = text_blocks(&doc, 0).unwrap();
    let at = blocks.iter().position(|b| b.editor_text.contains(old)).unwrap();
    let draft = blocks[at].editor_text.replacen(old, new, 1);
    rewrite_block(&mut doc, 0, at, Some(&draft), &BlockStyle::default()).unwrap();
    let saved = write_full(&doc, &SaveOptions::default()).unwrap();
    let lines = text_lines(&Document::open(Arc::new(saved.clone())).unwrap(), 0).unwrap();
    let line = lines.iter().find(|l| l.text.trim() == new.trim()).unwrap_or_else(|| panic!("{new:?} in {lines:?}")).clone();
    (saved, line)
}

fn pixels(bytes: Vec<u8>) -> Vec<u8> {
    PageRenderer::new(Arc::new(bytes), Default::default()).render(RenderRequest { page: 0, scale: 2.0, ..Default::default() }).rgba.to_vec()
}

#[test]
fn a_number_stays_at_the_right_edge_of_its_column() {
    for ruled in [true, false] {
        for new in ["11,204.5", "10.8", "1,234,567.8"] {
            let mut rows = ROWS;
            let (saved, line) = typed(table(&rows, ruled), "1,204.5", new);
            assert!((line.rect[2] - (RULES[2] - 2.0)).abs() < 0.05, "ruled {ruled}: {new} ends at {}", line.rect[2]);
            rows[1].1 = new;
            let far = pixels(saved).iter().zip(pixels(table(&rows, ruled))).filter(|(a, b)| a.abs_diff(*b) > 60).count();
            assert_eq!(far, 0, "ruled {ruled}: {new} is as in a table made with it");
        }
    }
}

#[test]
fn a_heading_stays_over_the_middle_of_its_column() {
    for new in ["All of it", "Sum"] {
        let (_, line) = typed(table(&ROWS, true), "Total", new);
        let middle = 0.5 * (line.rect[0] + line.rect[2]);
        assert!((middle - 0.5 * (RULES[1] + RULES[2])).abs() < 0.3, "{new} has its middle at {middle}");
    }
}

/// A name with no room in its cell is made narrower, up to a quarter, before it goes over the rule.
#[test]
fn a_long_name_stays_inside_its_cell() {
    let (_, line) = typed(table(&ROWS, true), "North", "Northern parts");
    assert!((line.rect[0] - (RULES[0] + 2.0)).abs() < 0.05 && line.rect[2] < RULES[1], "{:?}", line.rect);
    assert_eq!(line.size, SIZE, "its letters are as high as they were");
    let long = "The northern parts and islands";
    let mut doc = Document::open(Arc::new(table(&ROWS, true))).unwrap();
    let at = text_blocks(&doc, 0).unwrap().iter().position(|b| b.editor_text.contains("South")).unwrap();
    let draft = text_blocks(&doc, 0).unwrap()[at].editor_text.replace("South", long);
    rewrite_block(&mut doc, 0, at, Some(&draft), &BlockStyle::default()).unwrap();
    let lines = text_lines(&doc, 0).unwrap();
    let own: Vec<&TextLine> = lines.iter().filter(|l| l.rect[0] < RULES[1] && l.rect[1] < 645.0).collect();
    assert!(own.len() > 1 && own.iter().all(|l| l.rect[2] < RULES[1]), "rows of its own inside the cell: {own:?}");
}

/// A name that comes to stand close to the number in the next cell is a paragraph of its own still, and so is the number. Each of
/// them can be changed again without the other.
#[test]
fn a_name_that_fills_its_cell_stays_apart_from_the_next_one() {
    let rows = [("Region", "Total"), ("North", "61,204,000.5"), ("East", "905.2")];
    let mut bytes = table(&rows, true);
    for (old, new) in [("North", "Northern parts"), ("Northern parts", "Northern isles")] {
        let doc = Document::open(Arc::new(bytes.clone())).unwrap();
        let of = |doc: &Document| text_blocks(doc, 0).unwrap().iter().map(|b| b.editor_text.clone()).collect::<Vec<_>>();
        let before = of(&doc).len();
        let (saved, _) = typed(bytes, old, new);
        let after = of(&Document::open(Arc::new(saved.clone())).unwrap());
        assert_eq!(after.len(), before, "{after:?}");
        assert!(after.iter().any(|text| text == new) && after.iter().any(|text| text == "61,204,000.5"), "{after:?}");
        bytes = saved;
    }
}

/// A row that one operator shows, with its entries set apart as TeX does, is a row of entries too: each stays in its column.
#[test]
fn entries_of_one_row_keep_their_columns() {
    let row = |y: f64, name: &str, bytes: &str, speed: &str| {
        let (first, second) = (180.0 - 100.0 - wide(name) - wide(bytes), 230.0 - 180.0 - wide(speed));
        let gap = |points: f64| -points / SIZE * 1000.0;
        format!("BT /F1 {SIZE} Tf 100 {y} Td [({name}) {} ({bytes}) {} ({speed})] TJ ET\n", gap(first), gap(second))
    };
    let page = |rows: &[(&str, &str, &str)]| {
        let content: String = rows.iter().enumerate().map(|(i, (a, b, c))| row(700.0 - 12.0 * i as f64, a, b, c)).collect();
        document(&content)
    };
    let rows = [("Format", "Bytes", "Speed"), ("Rows", "12.4", "1.00"), ("Padded", "16.8", "1.37"), ("Sliced", "13.1", "1.52")];
    for (old, new) in [("16.8", "116.85"), ("1.52", "2"), ("Rows", "All rows"), ("12.4", "7")] {
        let mut wanted = rows;
        wanted.iter_mut().for_each(|(a, b, c)| [a, b, c].into_iter().filter(|entry| **entry == old).for_each(|entry| *entry = new));
        let mut doc = Document::open(Arc::new(page(&rows))).unwrap();
        let blocks = text_blocks(&doc, 0).unwrap();
        let at = blocks.iter().position(|b| b.editor_text.contains(old)).unwrap();
        let draft = blocks[at].editor_text.replacen(old, new, 1);
        rewrite_block(&mut doc, 0, at, Some(&draft), &BlockStyle::default()).unwrap();
        let places = |doc: &Document| -> Vec<[i64; 2]> {
            text_lines(doc, 0).unwrap().iter().flat_map(|l| l.ink.clone()).map(|ink| [ink[0], ink[2]].map(|x| (x * 10.0).round() as i64)).collect()
        };
        let printed = Document::open(Arc::new(page(&wanted))).unwrap();
        assert_eq!(places(&doc), places(&printed), "{old} to {new}: as in a table made with it");
        let far =
            pixels(write_full(&doc, &SaveOptions::default()).unwrap()).iter().zip(pixels(page(&wanted))).filter(|(a, b)| a.abs_diff(*b) > 60).count();
        assert_eq!(far, 0, "{old} to {new}: as in a table made with it");
    }
}
