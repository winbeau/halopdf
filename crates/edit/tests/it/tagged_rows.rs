//! A tagged page has each row of a paragraph in a marked-content sequence of its own, as LibreOffice writes it: a change of
//! some of its letters leaves it one paragraph, and the sequences whole.

use std::sync::Arc;

use halopdf_cos::Document;
use halopdf_edit::{BlockStyle, RangeStyle, rewrite_block, text_blocks};

use super::lines_along_text::content;

const ROWS: [&str; 3] = ["The first row of the paragraph", "and the second row of it goes on", "to the third and last one"];

/// The rows 20 points apart at 12, each in a sequence of its own and with the hair's breadth between letters that a
/// writer rounds its widths to; a heading above and a line below.
fn page() -> Document {
    let mut content = "/H1 <</MCID 0>> BDC BT /F1 18 Tf 72 760 Td (A heading) Tj ET EMC\n".to_owned();
    for (i, row) in ROWS.iter().enumerate() {
        let (first, rest) = row.split_at(9);
        content += &format!("/Span <</MCID {}>> BDC q BT /F1 12 Tf 72 {} Td [({first}) {} ({rest})] TJ ET Q EMC\n", i + 1, 700 - 20 * i, i + 1);
    }
    content += "/Span <</MCID 4>> BDC BT /F1 12 Tf 72 560 Td (A line below) Tj ET EMC\n";
    let bodies = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{content}endstream", content.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{body}\nendobj\n", i + 1).bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", bodies.len() + 1).bytes());
    offsets.iter().for_each(|at| out.extend(format!("{at:010} 00000 n \n").bytes()));
    out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", bodies.len() + 1).bytes());
    Document::open(Arc::new(out)).unwrap()
}

/// The tags the page's sequences are nested in where each opens, outermost first.
fn nesting(doc: &Document) -> Vec<Vec<String>> {
    let (mut open, mut out) = (Vec::new(), Vec::new());
    for op in content(doc) {
        if op.ends_with("BMC") || op.ends_with("BDC") {
            open.push(op.split([' ', '<']).next().unwrap_or_default().trim_start_matches('/').to_owned());
            out.push(open.clone());
        } else if op == "EMC" {
            assert!(open.pop().is_some(), "a sequence is closed twice");
        }
    }
    assert!(open.is_empty(), "left open: {open:?}");
    out
}

fn letters(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn a_change_of_some_letters_leaves_it_one_paragraph() {
    for (what, style) in [
        ("larger", RangeStyle { size: Some(14.0), ..Default::default() }),
        ("bold", RangeStyle { bold: Some(true), ..Default::default() }),
        ("red", RangeStyle { color: Some([0.8, 0.0, 0.0]), ..Default::default() }),
    ] {
        let mut doc = page();
        let blocks = text_blocks(&doc, 0).unwrap();
        assert_eq!(blocks.iter().map(|b| b.rows.len()).collect::<Vec<_>>(), [1, 3, 1]);
        // In the second row: the first stays as it is on the page.
        let at = blocks[1].editor_text.find("second").unwrap();
        let style = BlockStyle { ranges: vec![RangeStyle { range: at..at + "second".len(), ..style }], ..Default::default() };
        rewrite_block(&mut doc, 0, 1, None, &style).unwrap();
        let after: Vec<String> = text_blocks(&doc, 0).unwrap().iter().map(|b| letters(&b.editor_text)).collect();
        assert_eq!(after, ["A heading".to_owned(), ROWS.join(" "), "A line below".to_owned()], "{what}");
        // No row's sequence ended up inside another's.
        let nested = nesting(&doc);
        let tagged = |tag: &String| tag == "Span" || tag == "H1";
        assert!(nested.iter().all(|open| open.iter().filter(|tag| tagged(tag)).count() == 1), "{what}: {nested:?}");
    }
}
