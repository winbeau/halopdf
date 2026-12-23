//! Format painter and Clear formatting through the session: one step each, to be undone in one; nothing for what has the format
//! already; what covers a scan covers it here too; and a preview the document knows nothing of.

use std::sync::Arc;

use halopdf_engine::ocr::PlacedWord;
use halopdf_engine::{
    AddedContent, AddedText, BlockStyle, DocId, Edit, EditNotice, FontSource, FormatNote, LetterFonts, ParagraphPaint, PictureOf, RangeStyle,
    Session, TextPaint, TextPlace, export,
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

/// Two paragraphs of three rows and of two in one block, the second set in, and a row alone.
fn paragraphs() -> (Session, DocId) {
    let rows = [
        (20.0, 180.0, "The committee met on Monday to read the"),
        (20.0, 166.0, "yearly report, which two of its members"),
        (20.0, 152.0, "had not seen."),
        (20.0, 138.0, "Then it was decided to read it again on"),
        (20.0, 124.0, "Tuesday."),
        (20.0, 40.0, "Alone"),
    ];
    let content: String = rows.iter().map(|(x, y, row)| format!("BT /F1 14 Tf {x} {y} Td ({row}) Tj ET\n")).collect();
    let bodies = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 200] >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_vec(),
        pdf::stream("", &content),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
    ];
    let mut s = Session::new();
    let id = s.open("paragraphs.pdf", None, Arc::new(pdf::build(&bodies, "")), None).unwrap();
    (s, id)
}

fn baselines(s: &Session, id: DocId) -> Vec<f64> {
    let mut all: Vec<f64> = s.get(id).unwrap().text_lines(0).iter().map(|line| line.baseline()[1]).collect();
    all.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    all
}

/// What the Paragraph dialog picks is one step, told as a change of format, and is known of the page afterwards. The space
/// between paragraphs goes between them, not between the rows of one.
#[test]
fn a_paragraph_is_set_as_picked_in_one_step() {
    let (mut s, id) = paragraphs();
    let form = |s: &Session, block: usize| s.get(id).unwrap().paragraph_form(0, block).unwrap();
    let is = form(&s, 0);
    assert_eq!((is.align, is.line_spacing, is.rows, is.paragraphs), (Some(halopdf_engine::TextAlign::Left), Some(1.0), 5, 2));
    assert_eq!((form(&s, 1).rows, form(&s, 1).paragraphs, form(&s, 1).line_spacing), (1, 1, None));
    assert_eq!((form(&s, 0).spacing, form(&s, 1).spacing), (Some(0.0), None));

    let whole = |s: &Session| TextPlace { range: 0..s.get(id).unwrap().text_blocks(0)[0].editor_text.len(), ..place(s, id, 0, "committee") };
    let picked = |paragraph: ParagraphPaint| Box::new(TextPaint { paragraph: Some(paragraph), picked: true, ..Default::default() });
    let was = baselines(&s, id);
    s.apply(id, Edit::PaintText { place: whole(&s), paint: picked(ParagraphPaint { spacing: Some(9.0), ..Default::default() }) }).unwrap();
    let is = baselines(&s, id);
    let steps: Vec<f64> = is.windows(2).take(4).map(|pair| (pair[0] - pair[1]).round()).collect();
    assert_eq!((steps, s.get(id).unwrap().undo_depth()), (vec![14.0, 14.0, 23.0, 14.0], 1), "{was:?}, {is:?}");
    assert_eq!(form(&s, 0).spacing.map(f64::round), Some(9.0));
    // The rows closer or further apart, also with letters of several looks: the space between the paragraphs stays.
    let word = Box::new(TextPaint { size: Some(13.0), picked: true, ..Default::default() });
    s.apply(id, Edit::PaintText { place: place(&s, id, 0, "yearly"), paint: word }).unwrap();
    s.apply(id, Edit::PaintText { place: whole(&s), paint: picked(ParagraphPaint { line_spacing: Some(1.5), ..Default::default() }) }).unwrap();
    let is = baselines(&s, id);
    let steps: Vec<f64> = is.windows(2).take(4).map(|pair| (pair[0] - pair[1]).round()).collect();
    assert_eq!(steps, [21.0, 21.0, 30.0, 21.0], "{is:?}");
    s.undo(id).unwrap();
    s.undo(id).unwrap();
    assert_eq!(s.undo(id).unwrap().to_string(), "Format text");

    let both = ParagraphPaint { align: Some(halopdf_engine::TextAlign::Justify), line_spacing: Some(1.5), spacing: None };
    s.apply(id, Edit::PaintText { place: whole(&s), paint: picked(both) }).unwrap();
    let is = form(&s, 0);
    assert_eq!((is.align, is.line_spacing, s.get(id).unwrap().undo_depth()), (Some(halopdf_engine::TextAlign::Justify), Some(1.5), 1));
    // As it is already: no step. To the left again: one.
    s.apply(id, Edit::PaintText { place: whole(&s), paint: picked(both) }).unwrap();
    assert_eq!(s.get(id).unwrap().undo_depth(), 1);
    let left = ParagraphPaint { align: Some(halopdf_engine::TextAlign::Left), ..Default::default() };
    s.apply(id, Edit::PaintText { place: whole(&s), paint: picked(left) }).unwrap();
    assert_eq!((form(&s, 0).align, s.get(id).unwrap().undo_depth()), (Some(halopdf_engine::TextAlign::Left), 2));
}

/// The picture of a dialog shows the letters that change, larger when they get larger, and all of a paragraph.
#[test]
fn a_picture_shows_the_text_as_it_will_be() {
    let (s, id) = paragraphs();
    let doc = s.get(id).unwrap();
    let place = place(&s, id, 0, "Monday");
    let ink = |page: &halopdf_render::RenderedPage| page.rgba.as_chunks::<4>().0.iter().filter(|p| p[0] < 128).count();
    // How many rows of pixels have ink.
    let high = |page: &halopdf_render::RenderedPage| {
        page.rgba.as_chunks::<4>().0.chunks(page.width as usize).filter(|row| row.iter().any(|p| p[0] < 128)).count()
    };
    let picture = |edits: &[Edit], of: PictureOf| doc.format_preview(0).unwrap().picture(edits, &of, [200.0, 60.0], 2.0).unwrap();
    let was = picture(&[], PictureOf::Letters(place.clone()));
    assert!(was.width == 400 && was.height <= 120, "{} by {}: its row alone", was.width, was.height);
    let paint = Box::new(TextPaint { size: Some(24.0), picked: true, ..Default::default() });
    let is = picture(&[Edit::PaintText { place: place.clone(), paint }], PictureOf::Letters(place.clone()));
    assert!(ink(&was) > 200 && high(&is) > high(&was) * 5 / 4, "{} and {}", high(&was), high(&is));
    let all = picture(&[], PictureOf::Paragraph(place.clone()));
    assert!(ink(&all) > 200 && all.width <= 400 && all.height <= 120);
    // Text the paragraph runs over isn't in its picture, only the paragraph is.
    let whole = TextPlace { range: 0..place.text.len(), ..place.clone() };
    let far = ParagraphPaint { line_spacing: Some(2.4), ..Default::default() };
    let far = [Edit::PaintText { place: whole.clone(), paint: Box::new(TextPaint { paragraph: Some(far), picked: true, ..Default::default() }) }];
    let mut without = Session::new();
    let bare = without.open("bare.pdf", None, s.get(id).unwrap().bytes.clone(), None).unwrap();
    let alone = TextPlace { range: 0..5, ..self::place(&without, bare, 0, "Alone") };
    without.apply(bare, Edit::EditTextBlock { page: 0, block: alone.block, text: String::new(), style: BlockStyle::default() }).unwrap();
    let bare = without.get(bare).unwrap().format_preview(0).unwrap().picture(&far, &PictureOf::Paragraph(whole.clone()), [200.0, 60.0], 2.0);
    let over = picture(&far, PictureOf::Paragraph(whole));
    assert!(over.rgba == bare.unwrap().rgba && ink(&over) > 200);
    // Text that isn't on a page yet, on a sheet with nothing else on it.
    let text = AddedText { rect: [40.0, 100.0, 240.0, 124.0], text: "New".into(), ..Default::default() };
    let sheet =
        |edits: &[Edit]| doc.format_preview(0).unwrap().blank().picture(edits, &PictureOf::Area([40.0, 100.0, 240.0, 124.0]), [200.0, 60.0], 2.0);
    assert_eq!(ink(&sheet(&[]).unwrap()), 0);
    assert!(ink(&sheet(&[Edit::AddText { page: 0, text }]).unwrap()) > 100);
    assert_eq!((doc.undo_depth(), doc.dirty), (0, false));
}
