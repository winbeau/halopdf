//! Automatic tagging through the engine: the proposal for a page, the tags Auto-tag writes, what it
//! accepts after a text edit, the running text it leaves out and the tags of form fields.

use std::sync::Arc;

use halopdf_engine::a11y::{Options, Rule, Status};
use halopdf_engine::{AddedText, BlockStyle, DocId, Edit, NewField, RangeStyle, Session};

use crate::support::pdf;

fn open(bytes: Vec<u8>) -> (Session, DocId) {
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let id = s.open("a.pdf", None, Arc::new(bytes), None).unwrap();
    (s, id)
}

fn check(s: &Session, id: DocId, rules: &[Rule]) -> halopdf_engine::a11y::Report {
    let options = Options { rules: rules.iter().copied().collect(), pages: None };
    s.get(id).unwrap().accessibility_check(&options).expect("the document can be checked")
}

fn tag_types(s: &Session, id: DocId) -> Vec<String> {
    s.get(id).unwrap().tags().into_iter().map(|t| t.kind).collect()
}

/// A proposal names the text of the page, leaves the file as it was and refuses a page that is
/// not there; a larger single line is proposed as a heading.
#[test]
fn autotag_preview_proposes_text_without_changing_the_pdf() {
    let (s, id) = open(pdf::pages(3, ""));
    let before = s.get(id).unwrap().bytes.clone();
    let preview = s.get(id).unwrap().autotag_preview(0).unwrap();
    assert_eq!(preview.candidates.len(), 1, "{:?}", preview.candidates);
    assert_eq!((preview.candidates[0].kind, preview.candidates[0].text.as_str()), ("P", "Page 1"));
    assert_eq!((preview.unclassified_images, preview.unclassified_text_blocks, preview.existing_structure), (0, 0, false));
    assert_eq!(s.get(id).unwrap().bytes, before);
    assert!(!s.get(id).unwrap().dirty);
    let outside = s.get(id).unwrap().autotag_preview(3).unwrap_err();
    assert!(outside.contains("page 4"), "{outside}");

    let mut s = Session::new();
    let blank = s.create_blank(300.0, 400.0, 1).unwrap();
    let id = s.open("blank.pdf", None, blank, None).unwrap();
    for (text, y, size) in [("Annual report", 25.0, 24.0), ("First paragraph", 100.0, 12.0), ("Second paragraph", 140.0, 12.0)] {
        let added = AddedText { rect: [20.0, 400.0 - y - 20.0, 220.0, 400.0 - y], text: text.into(), size, ..AddedText::default() };
        s.apply(id, Edit::AddText { page: 0, text: added }).unwrap();
    }
    let preview = s.get(id).unwrap().autotag_preview(0).unwrap();
    let kind_of = |text: &str| preview.candidates.iter().find(|c| c.text == text).map(|c| c.kind);
    assert_eq!(kind_of("Annual report"), Some("H1"), "{:?}", preview.candidates);
    assert_eq!(kind_of("First paragraph"), Some("P"));
    assert_eq!(kind_of("Second paragraph"), Some("P"));
}

/// Apply writes a Document with one paragraph per page, changes no pixel, is refused a second
/// time, undoes back to the untagged file, and survives a save and reopen.
#[test]
fn autotag_apply_writes_reviewable_tags_and_survives_save_reopen() {
    let (mut s, id) = open(pdf::pages(2, ""));
    let rules = [Rule::TaggedPdf, Rule::TaggedContent];
    assert_eq!(check(&s, id, &rules).count(Status::Failed), 2);
    let untagged = s.get(id).unwrap().bytes.clone();
    let rendered = pdf::render(&s.get(id).unwrap().display.clone(), 0, 1.0);

    s.apply(id, Edit::AutoTagText).unwrap();
    assert_eq!(tag_types(&s, id), ["Document", "P", "P"], "Document plus one paragraph per page");
    assert_eq!(check(&s, id, &rules).count(Status::Passed), 2);
    assert_eq!(pdf::render(&s.get(id).unwrap().display.clone(), 0, 1.0), rendered, "tagging changes no pixel");
    assert!(s.apply(id, Edit::AutoTagText).is_err(), "a tagged document is refused");

    let saved = s.save_bytes(id).unwrap();
    let reopened = halopdf_cos::Document::open(saved.clone()).unwrap();
    let pages = halopdf_model::pages(&reopened);
    assert_eq!(pages.len(), 2);
    assert!(pages.iter().all(|page| page.dict.contains(b"StructParents")));

    s.undo(id).unwrap();
    assert!(tag_types(&s, id).is_empty());
    assert_eq!(s.get(id).unwrap().bytes, untagged, "undo restores the file as it was");
}

/// A page of Helvetica-Bold and Helvetica text, two pages: `page1` and `page2` are content streams.
fn bold_and_regular(page1: &str, page2: &str) -> Vec<u8> {
    let bodies = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 612 792] /Resources << /Font << /FB 7 0 R /FR 8 0 R >> >> >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Contents 6 0 R >>".to_vec(),
        pdf::stream("", page1),
        pdf::stream("", page2),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec(),
    ];
    pdf::build(&bodies, "")
}

fn edit_first_paragraph(s: &mut Session, id: DocId, text: &str, style: BlockStyle) {
    s.apply(id, Edit::EditTextBlock { page: 0, block: 0, text: text.into(), style }).unwrap();
}

/// #7416: the text state a HaloPDF text edit writes after its text object (`0 Tc`, `0 Tw`,
/// `100 Tz`, `0 TL`, `0 Ts`) is legal outside BT/ET and must not stop Auto-tag.
#[test]
fn autotag_apply_accepts_text_state_written_by_a_text_edit() {
    let page = |text: &str| format!("BT /FR 12 Tf 1 0 0 1 40 180 Tm ({text}) Tj ET");
    let (mut s, id) = open(bold_and_regular(&page("Moss stays green."), &page("Quiet control page.")));
    edit_first_paragraph(&mut s, id, "Fern stays green.", BlockStyle::default());
    s.apply(id, Edit::AutoTagText).unwrap();
    assert_eq!(tag_types(&s, id), ["Document", "P", "P"], "Document plus one paragraph per page");
}

/// #7416: a wrapped edit in the repo font (Helvetica, no /Encoding) writes `/PCSoft BDC EMC`
/// between its lines inside the text object; Auto-tag takes it and keeps it in the stream inside
/// the paragraph's mark.
#[test]
fn autotag_apply_accepts_line_markers_written_by_a_text_edit() {
    let (mut s, id) = open(pdf::pages(1, ""));
    edit_first_paragraph(&mut s, id, "Fern stays green.", BlockStyle::default());
    s.apply(id, Edit::AutoTagText).unwrap();
    assert_eq!(tag_types(&s, id), ["Document", "P"], "Document plus the edited paragraph");
    let saved = s.save_bytes(id).unwrap();
    assert_eq!(pdf::text(&saved, 0), "Fern stays\ngreen.");
    let content = pdf::content(&saved, 0);
    assert!(content.find("/MCID").unwrap() < content.find("/PCSoft").unwrap(), "the line marker stays inside the paragraph's mark: {content}");
}

/// #7416: a typed newline, mixed styles and text the font cannot show take the editor's rich path,
/// which writes `/P BMC`, `/PCHard BMC` and `/Span` marks between and around its text objects;
/// Auto-tag takes them too, and the marks stay balanced.
#[test]
fn autotag_apply_accepts_a_newline_and_mixed_style_edit() {
    let red = RangeStyle {
        range: 0..4,
        family: None,
        resource: None,
        size: Some(16.0),
        color: Some([0.8, 0.0, 0.0]),
        underline: None,
        char_spacing: None,
        scale: None,
        ..Default::default()
    };
    let cases = [
        ("newline", "a\nb", BlockStyle::default()),
        ("fallback", "Fern \u{3a9} stays", BlockStyle::default()),
        ("ranges", "Fern stays", BlockStyle { ranges: vec![red], ..BlockStyle::default() }),
    ];
    for (name, text, style) in cases {
        let (mut s, id) = open(pdf::pages(1, ""));
        edit_first_paragraph(&mut s, id, text, style);
        s.apply(id, Edit::AutoTagText).unwrap();
        assert_eq!(tag_types(&s, id).get(1).map(String::as_str), Some("P"), "{name}");
        let content = pdf::content(&s.save_bytes(id).unwrap(), 0);
        assert!(content.contains("/MCID"), "{name}: {content}");
        let (begins, ends) = (content.matches("BDC").count() + content.matches("BMC").count(), content.matches("EMC").count());
        assert_eq!(begins, ends, "{name}: marks stay balanced: {content}");
    }
}

/// The underlines and strikethroughs the editor draws along text are decoration: the paragraph is tagged as one, its lines
/// as artifacts, and they are still known as lines along the text afterwards.
#[test]
fn autotag_takes_the_lines_along_text_for_artifacts() {
    let page = |text: &str| format!("BT /FR 12 Tf 1 0 0 1 40 180 Tm ({text}) Tj ET");
    let (mut s, id) = open(bold_and_regular(&page("Moss stays green."), &page("Quiet control page.")));
    let range = |range, underline, strike| RangeStyle { range, underline, strike, ..Default::default() };
    let ranges = vec![range(0..4, Some(true), None), range(5..10, None, Some(true))];
    edit_first_paragraph(&mut s, id, "Moss stays green.", BlockStyle { ranges, ..BlockStyle::default() });
    let lines = |s: &Session| s.get(id).unwrap().text_blocks(0)[0].decor.clone();
    let drawn = lines(&s);
    assert_eq!(drawn.len(), 2, "{drawn:?}");
    let preview = s.get(id).unwrap().autotag_preview(0).unwrap();
    assert_eq!(preview.candidates.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["Moss stays green."]);

    s.apply(id, Edit::AutoTagText).unwrap();
    assert_eq!(tag_types(&s, id), ["Document", "P", "P"], "Document plus one paragraph per page");
    assert_eq!(check(&s, id, &[Rule::TaggedContent]).count(Status::Passed), 1, "nothing is left untagged");
    let content = pdf::content(&s.save_bytes(id).unwrap(), 0);
    for tag in ["/PCUnderline", "/PCStrike"] {
        let line = content.split(tag).nth(1).unwrap_or_else(|| panic!("no {tag}: {content}"));
        assert!(line.find("/Artifact").is_some_and(|at| at < line.find(" l").unwrap()), "{tag} is an artifact: {content}");
    }
    assert_eq!(lines(&s), drawn);
}

/// Letters the editor makes bold and italic itself, for a font that has neither, are tagged as any others, and are still
/// known as bold and italic afterwards.
#[test]
fn autotag_accepts_letters_made_bold_and_italic() {
    let body = "BT /FR 12 Tf 1 0 0 1 40 180 Tm (Moss stays green.) Tj ET";
    let font = "<< /Type /Font /Subtype /TrueType /BaseFont /TestSans /Encoding /WinAnsiEncoding /FontDescriptor 6 0 R >>";
    let bodies = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /FR 5 0 R >> >> >>".to_vec(),
        pdf::stream("", body),
        font.as_bytes().to_vec(),
        b"<< /Type /FontDescriptor /FontName /TestSans /Flags 32 /ItalicAngle 0 /Ascent 900 /Descent -200 >>".to_vec(),
    ];
    let (mut s, id) = open(pdf::build(&bodies, ""));
    let range = |range, bold, italic| RangeStyle { range, bold, italic, ..Default::default() };
    let ranges = vec![range(0..4, Some(true), None), range(5..10, None, Some(true)), range(11..16, Some(true), Some(true))];
    edit_first_paragraph(&mut s, id, "Moss stays green.", BlockStyle { ranges, ..BlockStyle::default() });
    let styles = |s: &Session| -> Vec<(String, bool, bool)> {
        let lines = s.get(id).unwrap().text_lines(0);
        lines.into_iter().filter(|l| l.text.trim().len() > 1).map(|l| (l.text.trim().to_owned(), l.bold, l.italic)).collect()
    };
    let set = styles(&s);
    assert_eq!(set, [("Moss".to_owned(), true, false), ("stays".to_owned(), false, true), ("green".to_owned(), true, true)]);
    s.apply(id, Edit::AutoTagText).unwrap();
    // Each piece of text is one, as it is with letters in a bold font.
    assert!(tag_types(&s, id).iter().skip(1).all(|tag| tag == "P"), "{:?}", tag_types(&s, id));
    assert_eq!(check(&s, id, &[Rule::TaggedContent]).count(Status::Passed), 1, "nothing is left untagged");
    assert_eq!(styles(&s), set);
    assert_eq!(pdf::text(&s.save_bytes(id).unwrap(), 0), "Moss stays green.");
}

/// #7065: the running header and numbered footer of three pages are listed before Auto-tag is
/// applied (and not after: a tagged document is refused); a body line that repeats mid-page is not.
#[test]
fn the_running_text_is_listed_before_auto_tag_marks_it() {
    let page = |n: usize| {
        format!(
            "BT /FR 9 Tf 72 760 Td (Annual report) Tj ET BT /FR 11 Tf 72 640 Td (Body text on page {n} that runs long enough to set the body size) Tj ET \
             BT /FR 11 Tf 72 400 Td (A body line repeated on every page) Tj ET BT /FR 9 Tf 300 30 Td (Page {n}) Tj ET"
        )
    };
    let mut bodies: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 /MediaBox [0 0 612 792] /Resources << /Font << /FR 9 0 R >> >> >>".to_vec(),
    ];
    bodies.extend((6..9).map(|c| format!("<< /Type /Page /Parent 2 0 R /Contents {c} 0 R >>").into_bytes()));
    bodies.extend((1..4).map(|n| pdf::stream("", page(n))));
    bodies.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec());
    let (mut s, id) = open(pdf::build(&bodies, ""));

    let running = s.get(id).unwrap().autotag_running_text().unwrap();
    let listed: Vec<(usize, &str, &str)> = running.iter().map(|r| (r.page, r.subtype, r.text.as_str())).collect();
    assert_eq!(listed.len(), 6, "{listed:?}");
    assert_eq!(listed[..2], [(0, "Header", "Annual report"), (0, "Footer", "Page 1")]);
    assert_eq!(listed[5], (2, "Footer", "Page 3"));
    assert!(listed.iter().all(|(_, _, text)| *text != "A body line repeated on every page"));

    s.apply(id, Edit::AutoTagText).unwrap();
    assert_eq!(tag_types(&s, id), ["Document", "P", "P", "P", "P", "P", "P"], "only the body text is tagged");
    assert!(s.get(id).unwrap().autotag_running_text().is_err(), "a tagged document is refused");
}

/// Auto-tagging the form fields writes tags the check passes, in the file saved and opened again.
#[test]
fn autotag_form_fields_writes_widget_tags_that_survive_save_reopen() {
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let blank = s.create_blank(300.0, 400.0, 1).unwrap();
    let id = s.open("field.pdf", None, blank, None).unwrap();
    s.apply(id, Edit::AddField { page: 0, rect: [30.0, 300.0, 210.0, 324.0], kind: NewField::Text { multiline: false }, name: Some("name".into()) })
        .unwrap();
    s.apply(id, Edit::AutoTagFormFields).unwrap();
    assert_eq!(check(&s, id, &[Rule::TaggedFormFields]).result(Rule::TaggedFormFields).unwrap().status, Status::Passed);
    let mut again = Session::new();
    let reopened = again.open("tagged.pdf", None, s.save_bytes(id).unwrap(), None).unwrap();
    let report = check(&again, reopened, &[Rule::TaggedFormFields]);
    assert_eq!(report.result(Rule::TaggedFormFields).unwrap().status, Status::Passed);
}
