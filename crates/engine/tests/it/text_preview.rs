//! The page beneath an inline text editor: the editor's own text is taken off a copy, and the
//! document it came from is not touched.

use std::sync::Arc;

use halopdf_engine::{AddedText, DocId, Edit, Session};

use crate::support::pdf;

fn open(n: usize) -> (Session, DocId) {
    let mut s = Session::new();
    let id = s.open("text-preview.pdf", None, Arc::new(pdf::pages(n, "")), None).unwrap();
    (s, id)
}

/// What a preview must leave as it was: the bytes, the unsaved mark, the undo step and the added items.
fn state(s: &Session, id: DocId) -> (Arc<Vec<u8>>, bool, Option<String>, usize) {
    let doc = s.get(id).unwrap();
    (doc.bytes.clone(), doc.dirty, doc.can_undo().map(str::to_owned), doc.added().len())
}

fn drawn(s: &Session, id: DocId) -> Vec<u8> {
    pdf::render(&s.get(id).unwrap().display.clone(), 0, 1.0).2
}

#[test]
fn text_editor_background_is_read_only_and_removes_source_glyphs() {
    let (s, id) = open(2);
    let before = drawn(&s, id);
    let state_before = state(&s, id);
    let doc = s.get(id).unwrap();

    let preview = doc.text_edit_preview(0, 0).unwrap().render_background(1.0).unwrap();
    assert_ne!(preview.rgba.to_vec(), before);
    assert!(preview.rgba.iter().all(|b| *b == 255), "no source glyphs remain on the white page");
    assert_eq!(drawn(&s, id), before, "the page itself still shows its text");
    assert_eq!(state(&s, id), state_before);
    assert_eq!(pdf::text(&doc.display.clone(), 0), "Page 1");
    assert_eq!(pdf::text(&doc.display.clone(), 1), "Page 2");
    // A paragraph the page does not have.
    for block in [1, 2, usize::MAX] {
        assert!(doc.text_edit_preview(0, block).is_err(), "paragraph {block}");
    }
}

#[test]
fn added_text_editor_background_hides_only_the_item_without_editing() {
    let (mut s, id) = open(3);
    let before = drawn(&s, id);
    let added = AddedText { rect: [20.0, 262.0, 180.0, 282.0], text: "Retype this label".into(), ..AddedText::default() };
    s.apply(id, Edit::AddText { page: 0, text: added }).unwrap();
    let with_label = drawn(&s, id);
    assert_ne!(with_label, before);
    let state_before = state(&s, id);

    let preview = s.get(id).unwrap().added_text_preview(0, 0).unwrap().render_background(1.0).unwrap();
    assert_eq!(preview.rgba.to_vec(), before, "native text and the page background stay intact");
    assert_eq!(drawn(&s, id), with_label);
    assert_eq!(state(&s, id), state_before);
    // An item the page does not have.
    for index in [1, 2, usize::MAX] {
        assert!(s.get(id).unwrap().added_text_preview(0, index).is_err(), "item {index}");
    }
}

/// A page with a paragraph on a coloured panel, in rows of which one has a bold word, and a table's number at its right edge.
fn typed_on() -> Vec<u8> {
    let content = "0.8 0.9 1 rg 20 180 260 100 re f 0 0 0.4 rg\n\
        BT /F1 12 Tf 30 250 Td (The committee met on Monday and will read) Tj ET\n\
        BT /F1 12 Tf 30 235 Td (the ) Tj /F2 12 Tf (yearly) Tj /F1 12 Tf ( report. Two of its members) Tj ET\n\
        BT /F1 12 Tf 30 220 Td (had asked for it.) Tj ET\n\
        0 g BT /F1 10 Tf 150 100 Td (1,204.5) Tj ET BT /F1 10 Tf 155.56 85 Td (905.2) Tj ET BT /F1 10 Tf 150 70 Td (2,310.8) Tj ET\n";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".to_owned(),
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

/// While a paragraph is typed in, the page without it and the draft's own picture over that look as the page does once the
/// draft is applied, and its rows hold the characters where they are then.
#[test]
fn a_draft_looks_as_it_will_once_it_is_applied() {
    const SCALE: f32 = 2.0;
    for (old, new) in [
        ("Monday", "Monday"),
        ("Monday", "Wednesday"),
        ("Monday", "Wednesday or on some other day of the week"),
        ("yearly", "year's first"),
        ("asked", "asked\nagain"),
        ("asked for it.", "asked for it.\n"),
        ("Two of", "二人 of"),
        ("1,204.5", "11,204.5"),
        ("The committee met on Monday and will read\nthe yearly report. Two of its members\nhad asked for it.", ""),
    ] {
        let mut s = Session::new();
        let id = s.open("typed.pdf", None, Arc::new(typed_on()), None).unwrap();
        let doc = s.get(id).unwrap();
        let blocks = doc.text_blocks(0);
        let block = blocks.iter().position(|b| b.editor_text.contains(old)).unwrap();
        let text = blocks[block].editor_text.replacen(old, new, 1);
        let page = doc.text_edit_preview(0, block).unwrap().render_background(SCALE).unwrap();
        let (wide, mut picture) = (page.width, page.rgba.to_vec());
        let draft = doc.text_draft(0, block, &text, &Default::default()).unwrap();
        // The rows hold every character once, in order, and none but breaks between them.
        let chars: Vec<char> = text.chars().collect();
        let mut at = 0;
        for row in &draft.rows {
            assert!(chars[at..row.chars.start].iter().all(|c| *c == '\n') && row.cells.len() == row.chars.len(), "{new:?}: {row:?}");
            assert!(row.top < row.bottom && row.cells.iter().all(|cell| cell[0] <= cell[1] + 1e-6), "{new:?}: {row:?}");
            at = row.chars.end;
        }
        assert_eq!(at, chars.len(), "{new:?}: {:?}", draft.rows);
        if let Some((tile, letters)) = draft.draw(SCALE, None) {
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
        }
        if text != blocks[block].editor_text {
            s.apply(id, Edit::EditTextBlock { page: 0, block, text, style: Default::default() }).unwrap();
        }
        let applied = pdf::render(&s.get(id).unwrap().display.clone(), 0, SCALE).2;
        let far = picture.iter().zip(&applied).filter(|(a, b)| a.abs_diff(**b) > 24).count();
        assert_eq!(far, 0, "{new:?}: the draft isn't what is applied");
    }
}
