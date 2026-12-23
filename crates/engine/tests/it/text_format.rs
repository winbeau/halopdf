//! Format painter and Clear formatting through the session: one step each, to be undone in one; nothing for what has the format
//! already; what covers a scan covers it here too; and a preview the document knows nothing of.

use std::sync::Arc;

use halopdf_engine::ocr::PlacedWord;
use halopdf_engine::{
    AddedContent, AddedText, BlockStyle, DocId, Edit, EditNotice, FontSource, FormatNote, LetterFonts, RangeStyle, Session, TextPaint, TextPlace,
    export,
};

use crate::support::pdf;

/// Two pages of 300 × 200 points: a row of plain words and bold blue ones over another plain row, and a row in Times.
fn open() -> (Session, DocId) {
    let page = |contents: usize, fonts: &str| {
        format!("<< /Type /Page /Parent 2 0 R /Contents {contents} 0 R /Resources << /Font << {fonts} >> >> >>").into_bytes()
    };
    let font = |name: &str| format!("<< /Type /Font /Subtype /Type1 /BaseFont /{name} >>").into_bytes();
    let bodies = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 300 200] >>".to_vec(),
        page(5, "/F1 7 0 R /F2 8 0 R"),
        page(6, "/F1 9 0 R"),
        pdf::stream(
            "",
            "BT /F1 14 Tf 20 150 Td (Plain words ) Tj 0 0 0.8 rg /F2 20 Tf (loud ones) Tj ET BT 0 g /F1 14 Tf 20 60 Td (Another row) Tj ET",
        ),
        pdf::stream("", "BT /F1 14 Tf 20 150 Td (On the second page) Tj ET"),
        font("Helvetica"),
        font("Helvetica-Bold"),
        font("Times-Roman"),
    ];
    let mut s = Session::new();
    let id = s.open("format.pdf", None, Arc::new(pdf::build(&bodies, "")), None).unwrap();
    (s, id)
}

fn place(s: &Session, id: DocId, page: usize, words: &str) -> TextPlace {
    let blocks = s.get(id).unwrap().text_blocks(page);
    let found = blocks.iter().enumerate().find_map(|(block, b)| Some((block, b.editor_text.clone(), b.editor_text.find(words)?)));
    let (block, text, at) = found.unwrap_or_else(|| panic!("no {words:?}"));
    TextPlace { page, block, text, range: at..at + words.len() }
}

fn look(s: &Session, id: DocId, page: usize, words: &str) -> (Option<String>, Option<f64>, Option<bool>, Option<[u8; 3]>) {
    let doc = s.get(id).unwrap();
    let place = place(s, id, page, words);
    let format = doc.text_blocks(page)[place.block].format_of(&doc.text_lines(page), &place.text, place.range);
    (format.font.map(|(_, name)| name), format.size, format.bold, format.color.map(|c| c.map(|v| (v * 255.0).round() as u8)))
}

fn paint(s: &Session, id: DocId, words: &str) -> Box<TextPaint> {
    Box::new(s.get(id).unwrap().text_paint(&place(s, id, 0, words)).unwrap())
}

#[test]
fn a_format_goes_to_another_page_and_comes_back_in_one_step() {
    let (mut s, id) = open();
    let paint = paint(&s, id, "loud");
    let before = (look(&s, id, 1, "second"), s.get(id).unwrap().bytes.clone());
    s.apply(id, Edit::PaintText { place: place(&s, id, 1, "second"), paint: paint.clone() }).unwrap();
    let doc = s.get(id).unwrap();
    assert_eq!((doc.undo_depth(), doc.edit_notices.as_slice(), doc.dirty), (1, &[][..], true));
    assert_eq!(look(&s, id, 1, "second"), (Some("Helvetica-Bold".into()), Some(20.0), Some(true), Some([0, 0, 204])));
    assert_eq!(look(&s, id, 1, "page"), before.0);
    // The same again changes nothing, and is no step.
    s.apply(id, Edit::PaintText { place: place(&s, id, 1, "second"), paint }).unwrap();
    assert_eq!(s.get(id).unwrap().undo_depth(), 1);
    assert_eq!(s.undo(id).unwrap().to_string(), "Paste formatting");
    assert_eq!(look(&s, id, 1, "second"), before.0);
}

#[test]
fn clearing_is_one_step_and_none_where_there_is_nothing_to_clear() {
    let (mut s, id) = open();
    s.apply(id, Edit::clear_text_format(&place(&s, id, 0, "Another"))).unwrap();
    assert_eq!(s.get(id).unwrap().undo_depth(), 0);
    let whole = TextPlace { range: 0..place(&s, id, 0, "loud").text.len(), ..place(&s, id, 0, "loud") };
    s.apply(id, Edit::clear_text_format(&whole)).unwrap();
    assert_eq!(
        (s.get(id).unwrap().undo_depth(), look(&s, id, 0, "loud ones")),
        (1, (Some("Helvetica".into()), Some(14.0), Some(false), Some([0; 3])))
    );
    s.undo(id).unwrap();
    assert_eq!(look(&s, id, 0, "loud ones").1, Some(20.0));
}

/// A font that went away with an undo is not taken for the one that has its number since.
#[test]
fn a_font_the_document_lost_is_left_out_and_said() {
    let (mut s, id) = open();
    let inter = Arc::new(halopdf_fonts::INTER_REGULAR.to_vec());
    let own = place(&s, id, 0, "Another");
    let range = RangeStyle { range: own.range.clone(), fonts: LetterFonts::all(FontSource::File(inter)), ..Default::default() };
    s.apply(
        id,
        Edit::EditTextBlock {
            page: 0,
            block: own.block,
            text: own.text.clone(),
            style: BlockStyle { ranges: vec![range], size: None, ..Default::default() },
        },
    )
    .unwrap();
    assert_eq!(look(&s, id, 0, "Another").0.as_deref(), Some("Inter-Regular"));
    let mut paint = paint(&s, id, "Another");
    paint.size = Some(17.0);
    s.undo(id).unwrap();
    s.apply(id, Edit::AddText { page: 0, text: AddedText { rect: [10.0, 10.0, 90.0, 30.0], text: "New".into(), ..Default::default() } }).unwrap();
    s.apply(id, Edit::PaintText { place: place(&s, id, 1, "second"), paint }).unwrap();
    assert_eq!(s.get(id).unwrap().edit_notices, [EditNotice::Format(FormatNote::FontGone)]);
    let is = look(&s, id, 1, "second");
    assert_eq!((is.0.as_deref(), is.1), (Some("Times-Roman"), Some(17.0)));
}

/// Recognized text of a scan takes the size and the colour over the paper's colour, and says that it can't have lines.
#[test]
fn text_on_a_scan_takes_what_it_can() {
    let (mut s, id) = open();
    let mut loud = paint(&s, id, "loud");
    loud.underline = Some(true);
    let (w, h) = (200u32, 100u32);
    let paper = |x: u32, y: u32| if (40..100).contains(&x) && (40..60).contains(&y) { [20, 30, 90, 255] } else { [230, 225, 200, 255] };
    let rgba: Vec<u8> = (0..h).flat_map(|y| (0..w).flat_map(move |x| paper(x, y))).collect();
    let scan = s.create_from_images(&[("scan.png".into(), export::encode_png(w, h, &rgba).unwrap())]).unwrap();
    let id = s.open("scan.pdf", None, scan, None).unwrap();
    let word =
        PlacedWord { text: "John".into(), origin: [40.0, 40.0], across: [60.0, 0.0], up: [0.0, 20.0], confidence: None, source: "ocrs".into() };
    s.apply(id, Edit::AddOcrText { page: 0, words: vec![word] }).unwrap();
    loud.fonts = LetterFonts::default();
    let steps = s.get(id).unwrap().undo_depth();
    s.apply(id, Edit::PaintText { place: place(&s, id, 0, "John"), paint: loud }).unwrap();
    let doc = s.get(id).unwrap();
    assert_eq!((doc.undo_depth(), doc.edit_notices.as_slice()), (steps + 1, &[EditNotice::Format(FormatNote::NoLinesOnScan)][..]));
    let blocks = doc.text_blocks(0);
    assert_eq!((blocks.len(), blocks[0].text.as_str(), blocks[0].invisible), (1, "John", false));
    let is = look(&s, id, 0, "John");
    assert_eq!((is.1, is.3), (Some(20.0), Some([0, 0, 204])));
    let (width, _, px) = pdf::render(&doc.bytes, 0, 1.0);
    let at = |x: u32, y: u32| px[((y * width + x) * 4) as usize];
    assert!(at(97, 42) > 200, "the scanned word is covered");
}

#[test]
fn a_preview_leaves_the_document_alone() {
    let (s, id) = open();
    let doc = s.get(id).unwrap();
    let was = (doc.bytes.clone(), doc.dirty, doc.undo_depth(), doc.edit_generation());
    let page = pdf::render(&doc.bytes, 0, 1.0).2;
    let own = place(&s, id, 0, "Another");
    let range = RangeStyle { range: own.range.clone(), size: Some(30.0), ..Default::default() };
    let edit = Edit::EditTextBlock { page: 0, block: own.block, text: own.text, style: BlockStyle { ranges: vec![range], ..Default::default() } };
    let shown = doc.format_preview(0).unwrap().render(&[edit], 1.0).unwrap();
    assert_ne!(shown.rgba.to_vec(), page);
    assert_eq!((doc.bytes.clone(), doc.dirty, doc.undo_depth(), doc.edit_generation()), was);
    assert_eq!(pdf::render(&doc.bytes, 0, 1.0).2, page);

    // A font file for added text, by the name the page would give it.
    let mut copy = doc.format_preview(0).unwrap();
    let name = copy.font_name(halopdf_fonts::INTER_REGULAR).unwrap();
    assert!(doc.text_editor_fonts(0).iter().all(|font| font.resource != name));
}

#[test]
fn added_text_gives_and_takes_a_format() {
    let (mut s, id) = open();
    let text = AddedText { rect: [10.0, 10.0, 90.0, 30.0], text: "New".into(), size: 9.0, italic: true, ..Default::default() };
    s.apply(id, Edit::AddText { page: 0, text }).unwrap();
    let doc = s.get(id).unwrap();
    let AddedContent::Text(text) = doc.added()[0].content.clone() else { panic!() };
    let (painted, notes) = doc.painted_added(0, &text, &paint(&s, id, "loud")).unwrap();
    assert_eq!((painted.size, painted.color.map(|c| (c * 10.0) as u8), notes), (20.0, [0, 0, 8], vec![]));
    assert_eq!(painted.text, "New");
    // On the other page the font isn't among its fonts: the nearest standard one.
    let (far, notes) = doc.painted_added(1, &text, &paint(&s, id, "loud")).unwrap();
    assert_eq!((far.bold, far.italic, far.font_resource, notes), (true, false, None, vec![FormatNote::NearestFont]));
    // And its own goes to a paragraph.
    let own = Box::new(doc.added_paint(0, &text).unwrap());
    s.apply(id, Edit::PaintText { place: place(&s, id, 1, "second"), paint: own }).unwrap();
    let is = look(&s, id, 1, "second");
    assert_eq!((is.0.as_deref(), is.1, is.2), (Some("Helvetica-Oblique"), Some(9.0), Some(false)));
}
