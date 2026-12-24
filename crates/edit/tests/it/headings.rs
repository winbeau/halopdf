//! A title and a heading stand apart from what is below them, however wide the title is.

use std::sync::Arc;

use halopdf_cos::Document;
use halopdf_edit::text_blocks;

/// A title that starts about where the text does was one paragraph with the heading and all of the text.
#[test]
fn a_wide_title_is_no_part_of_the_text_below_it() {
    let bytes = halopdf_testkit::Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 595 842] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>")
        .stream(
            "",
            "BT /F1 29 Tf 79 739 Td (A title that is nearly as wide as text) Tj ET BT /F1 21 Tf 72 686 Td (In general) Tj ET \
             BT /F1 16 Tf 22 TL 72 644 Td (The text starts here and goes on to the right edge of) Tj T* (the page, where its second row begins.) Tj ET",
        )
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        .build();
    let doc = Document::open(Arc::new(bytes)).unwrap();
    let blocks: Vec<String> = text_blocks(&doc, 0).unwrap().into_iter().map(|block| block.editor_text).collect();
    assert_eq!(
        blocks,
        [
            "A title that is nearly as wide as text",
            "In general",
            "The text starts here and goes on to the right edge of\nthe page, where its second row begins."
        ]
    );
}
