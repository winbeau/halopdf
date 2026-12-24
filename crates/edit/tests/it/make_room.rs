//! What is below a paragraph goes down by as much as the paragraph gets longer, when that is asked for: the text, the
//! pictures, the rules and the links under it, but not the footer. Where it can't be told what goes along, nothing changes.

use std::sync::Arc;

use halopdf_cos::{Document, SaveOptions, write_full};
use halopdf_edit::{BlockStyle, rewrite_block, text_blocks, text_lines};
use halopdf_render::{PageRenderer, RenderRequest};

const FIRST: [&str; 2] = ["The first paragraph is as wide as this row of it is,", "and it ends here."];

/// A page of 400 × 400 points with a paragraph at the top, `below` under it, and a footer.
fn page(below: &str) -> Vec<u8> {
    let text = |x: f64, y: f64, text: &str| format!("BT /F1 10 Tf {x} {y} Td ({text}) Tj ET\n");
    let content = [text(40.0, 340.0, FIRST[0]), text(40.0, 328.0, FIRST[1]), below.to_owned(), text(190.0, 30.0, "Page 1")].concat();
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Contents 4 0 R /Annots [7 0 R 8 0 R] \
         /Resources << /Font << /F1 5 0 R >> /XObject << /Im 6 0 R >> >> >>"
            .to_owned(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        "<< /Type /XObject /Subtype /Image /Width 2 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /ASCIIHexDecode /Length 13 >>\n\
         stream\nFF00000000FF>\nendstream"
            .to_owned(),
        "<< /Type /Annot /Subtype /Link /Rect [40 280 120 292] /QuadPoints [40 292 120 292 40 280 120 280] /Border [0 0 0] >>".to_owned(),
        "<< /Type /Annot /Subtype /Link /Rect [40 336 120 350] /Border [0 0 0] >>".to_owned(),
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

/// A link's text, a rule in a clip, a picture and two rows of text, from 292 down to 196.
const BELOW: &str = "BT /F1 10 Tf 40 283 Td (A link stands here) Tj ET\n\
    q 30 264 340 10 re W n 1 w 40 270 m 360 270 l S Q\n\
    q 100 0 0 30 40 230 cm /Im Do Q\n\
    q 0.5 0 0 0.5 0 0 cm BT /F1 20 Tf 24 TL 80 420 Td (The next paragraph) Tj T* (goes on) Tj ET Q\n";

/// The page with a longer first paragraph, `room` made for it, or why not.
fn longer(bytes: &[u8], more: &str, room: bool) -> Result<Vec<u8>, String> {
    let mut doc = Document::open(Arc::new(bytes.to_vec())).unwrap();
    let blocks = text_blocks(&doc, 0).unwrap();
    let at = blocks.iter().position(|b| b.editor_text.starts_with("The first")).unwrap();
    let draft = blocks[at].editor_text.replace("ends here.", more);
    let style = BlockStyle { room, ..BlockStyle::default() };
    rewrite_block(&mut doc, 0, at, Some(&draft), &style).map_err(|e| e.to_string())?;
    Ok(write_full(&doc, &SaveOptions::default()).unwrap())
}

const MORE: &str = "goes on for a good while longer than it did, over a few more of its rows, until at last it ends here.";

fn pixels(bytes: &[u8]) -> Vec<Vec<[u8; 4]>> {
    let page = PageRenderer::new(Arc::new(bytes.to_vec()), Default::default()).render(RenderRequest { page: 0, scale: 2.0, ..Default::default() });
    page.rgba.as_chunks::<4>().0.chunks(page.width as usize).map(<[_]>::to_vec).collect()
}

/// The baseline of the row that starts with `text`.
fn baseline(bytes: &[u8], text: &str) -> f64 {
    let lines = text_lines(&Document::open(Arc::new(bytes.to_vec())).unwrap(), 0).unwrap();
    lines.iter().find(|l| l.text.starts_with(text)).unwrap_or_else(|| panic!("{text:?} in {lines:?}")).baseline()[1]
}

#[test]
fn what_is_below_goes_down_as_it_is() {
    let was = page(BELOW);
    let (without, is) = (longer(&was, MORE, false).unwrap(), longer(&was, MORE, true).unwrap());
    let down = baseline(&was, "The next paragraph") - baseline(&is, "The next paragraph");
    assert_eq!(baseline(&without, "The next paragraph"), baseline(&was, "The next paragraph"), "nothing moves when it isn't asked for");
    assert!((down - 24.0).abs() < 0.01, "two rows more: {down}");
    assert_eq!(baseline(&is, "Page 1"), baseline(&was, "Page 1"), "the footer stays");
    let (before, after) = (pixels(&was), pixels(&is));
    // From the link's row to under the last one, at 2 pixels a point.
    let rows = |image: &[Vec<[u8; 4]>], down: usize| image[(400 - 296) * 2 + down..(400 - 190) * 2 + down].concat();
    let far = rows(&before, 0).iter().zip(rows(&after, 48)).filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(b) > 40)).count();
    assert_eq!(far, 0, "the text, the rule and the picture look as they did");
    let doc = Document::open(Arc::new(is)).unwrap();
    let rect = |number: u32| -> Vec<f64> {
        let annot = doc.get(halopdf_cos::ObjRef::new(number, 0));
        annot.as_dict().unwrap().get(b"Rect").unwrap().as_array().unwrap().iter().filter_map(|v| v.as_f64()).collect()
    };
    let numbers: Vec<Vec<f64>> =
        (1..40).filter(|n| doc.get(halopdf_cos::ObjRef::new(*n, 0)).as_dict().is_some_and(|d| d.get(b"Rect").is_some())).map(rect).collect();
    assert!(numbers.contains(&vec![40.0, 256.0, 120.0, 268.0]), "the link goes with its text: {numbers:?}");
    assert!(numbers.contains(&vec![40.0, 336.0, 120.0, 350.0]), "and one above stays");
}

#[test]
fn a_background_stays_and_a_frame_across_is_told() {
    let paper = format!("0.9 g 0 0 400 400 re f 0 g\n{BELOW}");
    assert!(longer(&page(&paper), MORE, true).is_ok(), "the colour of the page isn't in the way");
    let framed = format!("30 180 340 180 re S\n{BELOW}");
    let why = longer(&page(&framed), MORE, true).unwrap_err();
    assert!(why.contains("reaches"), "{why}");
}

#[test]
fn another_column_is_left_alone_and_not_torn() {
    // The second column starts higher up, and has rows level with those below the paragraph.
    let short =
        |rows: std::ops::Range<usize>| rows.map(|i| format!("BT /F1 10 Tf 310 {} Td (Row {i} beside) Tj ET\n", 340 - 12 * i)).collect::<String>();
    let two = format!("BT /F1 10 Tf 40 283 Td (Under the first) Tj ET\n{}", short(0..10));
    let was = page(&two);
    let is = longer(&was, MORE, true).unwrap();
    assert!((baseline(&was, "Under") - baseline(&is, "Under") - 24.0).abs() < 0.01);
    assert_eq!(baseline(&is, "Row 7"), baseline(&was, "Row 7"), "the other column stays");
    // A row across both columns would take the end of the second one along.
    let across = format!("{two}BT /F1 10 Tf 40 250 Td (One row that is under the first and under the second column of the page) Tj ET\n");
    let why = longer(&page(&across), MORE, true).unwrap_err();
    assert!(why.contains("beside"), "{why}");
}

#[test]
fn a_full_page_has_no_room() {
    let full = (0..20).map(|i| format!("BT /F1 10 Tf 40 {} Td (Row {i}) Tj ET\n", 283 - 12 * i)).collect::<String>();
    let why = longer(&page(&full), MORE, true).map(|_| ()).unwrap_err();
    assert!(why.contains("enough room"), "{why}");
}

/// A table as browsers draw it: each border a thin fill of its own, the outer ones beside the cells. All of it goes down, and
/// nothing stays behind.
#[test]
fn a_table_goes_down_whole() {
    let mut table = String::from("0 g\n");
    let (left, mid, right) = (40.0, 160.0, 372.0);
    for row in 0..3 {
        let y = 290.0 - 20.0 * f64::from(row);
        // Its top border over each cell, and the borders beside the cells.
        for (x, wide) in [(left, mid - left), (mid, right - mid)] {
            table += &format!("{x} {y} {wide} 0.75 re f\n");
        }
        for x in [left - 0.75, mid - 0.75, right] {
            table += &format!("{x} {} 0.75 20 re f\n", y - 20.0);
        }
        table += &format!("0.9 g {mid} {} {} 18 re f 0 g\n", y - 19.0, right - mid);
        table += &format!("BT /F1 10 Tf 44 {} Td (Row {row}) Tj ET BT /F1 10 Tf 340 {} Td ({row}00) Tj ET\n", y - 13.0, y - 13.0);
    }
    let was = page(&table);
    let is = longer(&was, MORE, true).unwrap();
    let (before, after) = (pixels(&was), pixels(&is));
    // From above the first border to below the last, at 2 pixels a point, over the whole width of the page.
    let rows = |image: &[Vec<[u8; 4]>], down: usize| image[(400 - 293) * 2 + down..(400 - 226) * 2 + down].concat();
    let far = rows(&before, 0).iter().zip(rows(&after, 48)).filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(b) > 40)).count();
    assert_eq!(far, 0, "the table looks as it did, further down");
    // And where it was, there is nothing but the longer paragraph: right of it the page is white down to the table.
    let white = after[(400 - 300) * 2..(400 - 268) * 2].iter().all(|row| row[720..].iter().all(|p| p[0] > 250));
    assert!(white, "no border stayed behind");
}

/// Text that comes to lie over a rule or a fill is told as well as over text; what the paragraph stood on before isn't.
#[test]
fn text_over_a_drawing_is_told() {
    let layout = |below: &str, more: &str| {
        let doc = Document::open(Arc::new(page(below))).unwrap();
        let blocks = text_blocks(&doc, 0).unwrap();
        let at = blocks.iter().position(|b| b.editor_text.starts_with("The first")).unwrap();
        let draft = blocks[at].editor_text.replace("ends here.", more);
        halopdf_edit::text::text_edit_layout(&doc, 0, at, &draft, &BlockStyle::default()).unwrap()
    };
    let head = "0 0 1 rg 40 300 320 20 re f 0 g\n";
    assert!(layout(head, MORE).over_drawing && !layout(head, MORE).over_text, "the head of a table");
    assert!(!layout(head, "is over.").over_drawing, "it has room");
    assert!(!layout("0.9 g 20 200 360 170 re f 0 g\n", MORE).over_drawing, "a panel it stands on");
}

/// With nothing between it and the footer, a paragraph doesn't grow over that either.
#[test]
fn a_paragraph_does_not_grow_over_the_footer() {
    let long = "and on, row after row of it, ".repeat(52);
    let why = longer(&page(""), &long, true).map(|_| ()).unwrap_err();
    assert!(why.contains("enough room"), "{why}");
    assert!(longer(&page(""), MORE, true).is_ok());
}
