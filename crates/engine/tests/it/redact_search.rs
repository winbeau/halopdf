//! Search-and-redact of page text that follows a graphics-state operator the renderer and the
//! redaction read differently if they disagree: a form with more `Q` than `q`, and a `q`/`Q` inside
//! a text object. Find's boxes come from the renderer's text and redaction measures the content
//! itself, so the two must agree where the text is.

use std::sync::Arc;

use halopdf_engine::{BlockStyle, DocId, Edit, NewAnnotation, RangeStyle, Session, Shape, Style};
use halopdf_render::{PageRenderer, RenderConfig, RenderRequest, RequestKind};

use crate::support::pdf;

/// Marks every match of `needle` as the Redact tool's search does (one mark per match, its boxes
/// from the renderer's text), returning how many were marked.
fn mark_found(s: &mut Session, id: DocId, needle: &str) -> usize {
    let doc = s.get(id).unwrap();
    let mut renderer = PageRenderer::new(doc.bytes.clone(), RenderConfig::default());
    let mut edits = Vec::new();
    for (page, info) in doc.info.pages.iter().enumerate() {
        let out = renderer.render(RenderRequest { page, kind: RequestKind::Text, scale: 1.0, ..Default::default() });
        let Some(text) = out.text else { continue };
        for hit in text.find_opts(needle, false, false) {
            let quads: Vec<[f64; 8]> = text.line_rects(hit).into_iter().map(|r| info.view_rect_to_quad(r)).collect();
            if !quads.is_empty() {
                let shape = Shape::Redact { quads, overlay: String::new(), look: Default::default() };
                let style = Style::default_for(&shape);
                edits.push(Edit::AddAnnotation(NewAnnotation { page, shape, style, contents: String::new(), author: "Reviewer".into() }));
            }
        }
    }
    let marked = edits.len();
    s.apply(id, Edit::Batch { label: "Mark for redaction".into(), edits }).unwrap();
    marked
}

/// Marks `needle`, applies the marks, saves the whole file and reads the result back: its text.
fn redacted_text(content: &str, resources: &str, extra: Vec<Vec<u8>>, needle: &str) -> String {
    let mut bodies = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << {resources} >> >>").into_bytes(),
        pdf::stream("", content),
    ];
    bodies.extend(extra);
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let id = s.open("in.pdf", None, Arc::new(pdf::build(&bodies, "")), None).unwrap();
    assert_eq!(mark_found(&mut s, id, needle), 1, "{content}");
    s.apply(id, Edit::ApplyRedactions { pages: None }).unwrap();
    let saved = s.save_full_bytes(id).unwrap();
    pdf::text(&saved, 0)
}

/// Text drawn after a form XObject with more `Q` than `q` is found where the redaction measures
/// it: the form's stray `Q`s do not undo the page's `cm` (vendored hayro-interpret patch 68).
#[test]
fn find_and_redact_removes_text_drawn_after_a_form_with_stray_q() {
    let content = "q 1 0 0 1 20 -100 cm BT /F1 12 Tf 72 700 Td (AAAA) Tj ET /X Do BT /F1 12 Tf 72 680 Td (SECRET) Tj ET Q";
    let form = "BT /F1 12 Tf 200 0 Td ET Q Q Q";
    let after = redacted_text(
        content,
        "/Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> /XObject << /X 5 0 R >>",
        vec![pdf::stream("/Type /XObject /Subtype /Form /BBox [0 0 612 792]", form)],
        "SECRET",
    );
    assert!(!after.contains("SECRET"), "{after:?}");
    assert!(after.contains("AAAA"), "the text before the mark stays: {after:?}");
}

/// The same agreement for a `q` `Q` inside a text object: `Q` restores the text matrices there
/// (ISO 32000-2 §9.4.1 as corrected by the PDF Association's errata, issue 368), so "SECRET" is
/// drawn from the pen position before `q`. While redaction carried the pen across `Q`, the two
/// disagreed and applying the marks refused to change anything.
#[test]
fn find_and_redact_removes_text_after_a_q_q_inside_its_text_object() {
    // The content, the text that stays after SECRET is redacted, and the text that goes with it.
    let cases = [
        // A larger font inside `q`/`Q`: the font and the pen are both restored, so SECRET lies over
        // the B and the B goes with it.
        ("BT /F1 12 Tf 72 700 Td (AAAA) Tj q /F2 24 Tf (B) Tj Q (SECRET) Tj ET", "AAAA", "B"),
        // A move inside `q`/`Q` is undone.
        ("BT /F1 12 Tf 72 700 Td (AA) Tj q 100 0 Td Q (SECRET) Tj ET", "AA", "SECRET"),
        // The text line matrix is restored too: `T*` starts the next line from the line before `q`.
        ("BT /F1 12 Tf 14 TL 72 700 Td (AA) Tj q 100 0 Td Q T* (SECRET) Tj ET", "AA", "SECRET"),
    ];
    let fonts = "/Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> /F2 << /Type /Font /Subtype /Type1 /BaseFont /Courier >> >>";
    for (content, kept, gone) in cases {
        let after = redacted_text(content, fonts, Vec::new(), "SECRET");
        assert!(!after.contains("SECRET") && !after.contains(gone), "{content}: {after:?}");
        assert!(after.contains(kept), "{content}: the text before the mark stays: {after:?}");
    }
}

/// A page with a note whose rectangle can't be read, and a pending mark over "SECRET": applying the
/// marks is refused, naming the note, before anything changes; deleting the note (which the comment
/// list still offers, with or without a usable rectangle) lets the pending mark apply, and the
/// removed note does not survive a full save.
#[test]
fn redact_apply_refuses_unreadable_annotations_then_recovers() {
    for inline in [false, true] {
        for rect in ["", "/Rect [10 140 /Bad 80 160]"] {
            let note = format!("<< /Type /Annot /Subtype /Text /NM (problem-note) /Contents (PRIVATE-NOTE) {rect} >>");
            let annots = if inline { note.clone() } else { "6 0 R".into() };
            let content = "BT /F1 12 Tf 20 150 Td (SECRET) Tj ET BT /F1 12 Tf 20 50 Td (Public line) Tj ET";
            let bodies = [
                "<< /Type /Catalog /Pages 2 0 R >>".as_bytes().to_vec(),
                b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
                format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Contents 5 0 R /Resources << /Font << /F1 4 0 R >> >> /Annots [{annots}] >>").into_bytes(),
                b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
                pdf::stream("", content),
                note.into_bytes(),
            ];
            let mut s = Session::new().with_clock(|| 1_700_000_000);
            let id = s.open("source.pdf", None, Arc::new(pdf::build(&bodies, "")), None).unwrap();
            assert_eq!(mark_found(&mut s, id, "SECRET"), 1);
            let state = |s: &Session| {
                let d = s.get(id).unwrap();
                (d.bytes.clone(), d.dirty, d.edit_generation(), d.can_undo().map(str::to_owned), d.can_redo().map(str::to_owned))
            };
            let before = state(&s);
            let listed = |s: &Session| {
                let all = s.get(id).unwrap().info.annotations.to_vec();
                all.into_iter().map(|a| (a.page, a.index, a.subtype, a.name, a.contents, a.rect)).collect::<Vec<_>>()
            };
            let comments = listed(&s);
            for _ in 0..2 {
                let failure = s.apply(id, Edit::ApplyRedactions { pages: None }).expect_err("an unreadable annotation refuses the apply").to_string();
                assert!(
                    failure.contains("annotation 1 on page 1") && failure.contains("nothing was changed"),
                    "inline {inline}, {rect:?}: {failure}"
                );
                assert_eq!(state(&s), before, "refusal preserves working bytes, dirty state, generation and history");
                assert_eq!(listed(&s), comments, "the note and the pending mark stay");
                assert!(pdf::text(&s.get(id).unwrap().bytes, 0).contains("SECRET"), "refusal leaves the original page intact");
            }
            // The remedy is reachable through the ordinary comment edit, even without a usable
            // rectangle. The original pending mark can then be applied and saved.
            let note =
                s.get(id).unwrap().info.annotations.iter().find(|a| a.name.as_deref() == Some("problem-note")).cloned().expect("the note is listed");
            s.apply(id, Edit::DeleteAnnotation { page: note.page, index: note.index }).unwrap();
            let marks = s.get(id).unwrap().redaction_marks();
            s.apply(id, Edit::ApplyRedactions { pages: None }).unwrap();
            assert_eq!((marks, s.get(id).unwrap().redaction_marks()), (1, 0));
            let saved = s.save_full_bytes(id).unwrap();
            let text = pdf::text(&saved, 0);
            assert!(text.contains("Public line") && !text.contains("SECRET"), "{text}");
            let mut reader = Session::new();
            let reopened = reader.open("redacted.pdf", None, saved.clone(), None).unwrap();
            assert!(reader.get(reopened).unwrap().info.annotations.is_empty());
            assert!(!saved.windows(b"PRIVATE-NOTE".len()).any(|w| w == b"PRIVATE-NOTE"), "the removed note must not survive a full save");
        }
    }
}

/// Where the straight lines the first page strokes start and end, from left to right.
fn strokes(s: &Session, id: DocId) -> Vec<[f64; 2]> {
    let content = pdf::content(&s.save_bytes(id).unwrap(), 0);
    let words: Vec<&str> = content.split_whitespace().collect();
    let x = |at: usize| words.get(at.checked_sub(2)?)?.parse::<f64>().ok();
    let mut from = None;
    let (mut path, mut out) = (Vec::new(), Vec::new());
    for (i, word) in words.iter().enumerate() {
        match *word {
            "m" => from = x(i),
            "l" => path.extend(from.zip(x(i)).map(|(from, to)| [from, to])),
            "S" => out.append(&mut path),
            "n" => path.clear(),
            _ => {}
        }
    }
    out
}

/// The underline and the strikethrough of a redacted word go with it: what is left of them ends where the mark does, on
/// both sides, and says nothing of how long the word was.
#[test]
fn redacting_a_word_takes_the_lines_along_it() {
    let content = "BT /F1 12 Tf 72 700 Td (Before SECRET after) Tj ET";
    let bodies = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_vec(),
        pdf::stream("", content),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
    ];
    // Lines along the word alone, and along all of the text.
    for (range, left) in [(7..13, 0), (0..19, 2)] {
        let mut s = Session::new().with_clock(|| 1_700_000_000);
        let id = s.open("in.pdf", None, Arc::new(pdf::build(&bodies, "")), None).unwrap();
        let lined = RangeStyle { range, underline: Some(true), strike: Some(true), ..Default::default() };
        let style = BlockStyle { ranges: vec![lined], ..Default::default() };
        s.apply(id, Edit::EditTextBlock { page: 0, block: 0, text: "Before SECRET after".into(), style }).unwrap();
        assert_eq!(mark_found(&mut s, id, "SECRET"), 1);
        assert_eq!(strokes(&s, id).len(), 2, "an underline and a strikethrough");
        let mark = s.get(id).unwrap().info.annotations.iter().find(|a| a.subtype == "Redact").expect("the mark").rect;
        let (x0, x1) = (f64::from(mark[0]), f64::from(mark[2]));
        s.apply(id, Edit::ApplyRedactions { pages: None }).unwrap();
        let saved = s.save_full_bytes(id).unwrap();
        assert!(!pdf::text(&saved, 0).contains("SECRET"));
        let id = s.open("saved.pdf", None, saved, None).unwrap();
        let lines = strokes(&s, id);
        assert_eq!(lines.len(), left * 2, "{lines:?}");
        assert!(lines.iter().all(|[from, to]| *to <= x0 + 0.5 || *from >= x1 - 0.5), "over the word, {x0} to {x1}: {lines:?}");
    }
}

/// Letters made bold by an outline, and leaning, go with a redaction whole: no ink of the outline is left around where the
/// word was, and the letters beside it are drawn as before.
#[test]
fn redacting_a_word_made_bold_takes_its_outline() {
    static INTER: &[u8] = include_bytes!("../../../../assets/fonts/Inter-Regular.ttf");
    let width = |c: u8| halopdf_fonts::glyph_at(INTER, 0, &[], char::from(c)).map_or(0.0, |glyph| glyph.width * 1000.0);
    let widths: String = (32..127u8).map(|c| format!("{:.0} ", width(c))).collect();
    let bodies = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_vec(),
        pdf::stream("", "BT /F1 24 Tf 72 700 Td (Before SECRET after) Tj ET"),
        // Not a standard font, so it has no bold of its own.
        format!("<< /Type /Font /Subtype /TrueType /BaseFont /TestSans /FirstChar 32 /LastChar 126 /Widths [{widths}] /Encoding /WinAnsiEncoding /FontDescriptor 6 0 R >>").into_bytes(),
        b"<< /Type /FontDescriptor /FontName /TestSans /Flags 32 /FontBBox [0 -300 1000 1000] /ItalicAngle 0 /Ascent 969 /Descent -242 /CapHeight 727 /StemV 80 /FontFile2 7 0 R >>".to_vec(),
        pdf::stream("", INTER),
    ];
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let id = s.open("in.pdf", None, Arc::new(pdf::build(&bodies, "")), None).unwrap();
    // All of the text, so that letters on both sides of the word are bold too.
    let bold = RangeStyle { range: 0..19, bold: Some(true), italic: Some(true), ..Default::default() };
    let style = BlockStyle { ranges: vec![bold], ..Default::default() };
    s.apply(id, Edit::EditTextBlock { page: 0, block: 0, text: "Before SECRET after".into(), style }).unwrap();
    let line = s.get(id).unwrap().text_lines(0).remove(0);
    assert!(line.bold && line.italic && line.font == "F1", "{line:?}");
    assert!(pdf::content(&s.save_bytes(id).unwrap(), 0).contains("2 Tr"));
    const SCALE: f32 = 4.0;
    let (width, _, before) = pdf::render(&s.save_bytes(id).unwrap(), 0, SCALE);

    assert_eq!(mark_found(&mut s, id, "SECRET"), 1);
    let mark = s.get(id).unwrap().info.annotations.iter().find(|a| a.subtype == "Redact").expect("the mark").rect;
    // The same mark with a white box, higher and wider than which any ink left would show.
    s.undo(id).unwrap();
    let [x0, y0, x1, y1] = mark.map(f64::from);
    let shape = Shape::Redact { quads: vec![[x0, y1, x1, y1, x0, y0, x1, y0]], overlay: String::new(), look: Default::default() };
    let style = Style { fill: Some([1.0; 3]), ..Style::default_for(&shape) };
    s.apply(id, Edit::AddAnnotation(NewAnnotation { page: 0, shape, style, contents: String::new(), author: "Reviewer".into() })).unwrap();
    s.apply(id, Edit::ApplyRedactions { pages: None }).unwrap();
    let saved = s.save_full_bytes(id).unwrap();
    assert!(!pdf::text(&saved, 0).contains("SECRET"));
    let (_, _, after) = pdf::render(&saved, 0, SCALE);
    let ink = |px: &[u8], from: f32, to: f32, other: Option<&[u8]>| {
        let points = px.chunks(4).enumerate().filter(|(i, _)| {
            let (x, y) = ((*i as u32 % width) as f32 / SCALE, 792.0 - (*i as u32 / width) as f32 / SCALE);
            x > from && x < to && y > 690.0 && y < 725.0
        });
        points.filter(|(i, p)| other.map_or(p[0] < 200, |other| other[i * 4].abs_diff(p[0]) > 40)).count()
    };
    // The letter before the word leans over the edge of the mark a little.
    let (x0, x1) = (mark[0] + 4.0, mark[2]);
    assert!(ink(&before, x0, x1, None) > 1000);
    assert_eq!(ink(&after, x0, x1, None), 0, "nothing is left of the word");
    // Nor under the box: the outline is the letters', not a drawing of its own.
    let content = pdf::content(&saved, 0);
    assert!(!content.contains("SECRET") && content.lines().all(|op| !["S", "s", "B", "b"].contains(&op.trim())), "{content}");
    assert_eq!(ink(&after, 72.0, mark[0] - 4.0, Some(&before)) + ink(&after, x1 + 4.0, 400.0, Some(&before)), 0, "the others are as they were");
}
