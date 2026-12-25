//! Text in a Type 3 font under `7 Tr`: the page shows it, though the standard says it only clips (the renderer's
//! `type3_text_clip.rs` tests), so it is found, goes under a mark, and is no hidden text.

use super::*;
use crate::sanitize::{Hidden, remove_hidden, scan};
use halopdf_render::{PageRenderer, RenderConfig, RenderRequest, RequestKind};

const SIDE: usize = 300;

/// `AB` in a Type 3 font at 20 points from (100, 100): a square of 16 points for each letter. The fill colour is a pattern.
fn fixture(mode: u8) -> Document {
    let pattern = "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 9 9] /XStep 9 /YStep 9 /Resources << >>";
    let page =
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R /Resources << /Font << /T3 5 0 R >> /Pattern << /P 7 0 R >> >> >>";
    let text = format!("0.5 g 10 10 20 20 re f /Pattern cs /P scn BT /T3 20 Tf {mode} Tr 100 100 Td (AB) Tj ET");
    pdf(vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        page.into(),
        stream("", text.as_bytes()),
        b"<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /A 6 0 R /B 6 0 R >> \
          /Encoding << /Differences [65 /A /B] >> /FirstChar 65 /LastChar 66 /Widths [1000 1000] /Resources << >> >>"
            .to_vec(),
        stream("", b"1000 0 0 0 800 800 d1 0 0 800 800 re f"),
        stream(pattern, b"1 0 0 rg 0 0 9 9 re f"),
    ])
}

/// The colours in the middle of the two letters and of the grey square beside them.
fn shown(doc: &Document) -> [[u8; 3]; 3] {
    let bytes = halopdf_cos::write_full(doc, &halopdf_cos::SaveOptions::default()).unwrap();
    let image = PageRenderer::new(Arc::new(bytes), RenderConfig::default()).render(RenderRequest { page: 0, scale: 1.0, ..Default::default() });
    assert!(image.error.is_none(), "{:?}", image.error);
    let pixels = image.rgba.as_chunks::<4>().0;
    [[108, 108], [128, 108], [20, 20]].map(|[x, y]| [0, 1, 2].map(|channel| pixels[(SIDE - 1 - y) * SIDE + x][channel]))
}

/// The text of the page as it is selected and searched, with the left edge of each letter.
fn text(doc: &Document) -> Vec<(String, i64)> {
    let bytes = halopdf_cos::write_full(doc, &halopdf_cos::SaveOptions::default()).unwrap();
    let request = RenderRequest { page: 0, kind: RequestKind::Text, ..Default::default() };
    let page = PageRenderer::new(Arc::new(bytes), RenderConfig::default()).render(request).text.unwrap();
    page.glyphs.iter().filter(|glyph| !glyph.text.trim().is_empty()).map(|glyph| (glyph.text.clone(), glyph.rect[0].round() as i64)).collect()
}

const RED: [u8; 3] = [255, 0, 0];
const WHITE: [u8; 3] = [255; 3];
const GREY: [u8; 3] = [128; 3];

#[test]
fn type3_text_in_clip_mode_is_found_and_goes_under_a_mark() {
    for mode in [0, 7] {
        let mut doc = fixture(mode);
        assert_eq!(shown(&doc), [RED, RED, GREY], "{mode} Tr is shown");
        assert_eq!(text(&doc), [("A".to_string(), 100), ("B".to_string(), 120)], "{mode} Tr is text");

        mark(&mut doc, 0, &[[98.0, 98.0, 118.0, 118.0]], "");
        let snapshot = Snapshot::capture(&doc, None).unwrap();
        let report = apply(&mut doc, None).unwrap();
        assert_eq!(report.glyphs, 1, "{mode} Tr: {report:?}");
        // The box drawn over the region would hide what is left under it: look without it.
        for r in &report.overlays {
            doc.set(*r, Object::Stream(Stream::from_raw(Dict::new(), Vec::new())));
        }
        let proof = snapshot.prove(&doc, None, &ProofOptions::default());
        assert!(proof.passed(), "{mode} Tr: {}", proof.to_text());
        assert_eq!(shown(&doc), [WHITE, RED, GREY], "{mode} Tr: the marked letter is gone, and the pattern of the other stays");
        assert_eq!(text(&doc), [("B".to_string(), 120)], "{mode} Tr");
    }
}

#[test]
fn only_type3_text_that_is_not_shown_is_hidden_text() {
    for (mode, letters) in [(0, 0), (3, 2), (7, 0)] {
        let mut doc = fixture(mode);
        let before = shown(&doc);
        let hidden = scan(&doc).into_iter().find(|(kind, _)| *kind == Hidden::HiddenText).map_or(0, |(_, count)| count);
        assert_eq!(hidden, letters, "{mode} Tr");
        // Without any there is nothing to do, which is an error.
        assert_eq!(remove_hidden(&mut doc, &[Hidden::HiddenText]).is_ok(), letters > 0, "{mode} Tr");
        assert_eq!(text(&doc).len(), 2 - letters, "{mode} Tr");
        assert_eq!(shown(&doc), before, "{mode} Tr: the page looks as before");
    }
}
