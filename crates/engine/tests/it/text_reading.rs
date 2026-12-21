//! Reading a page's text says when the page's content was cut at the renderer's limits.

use std::sync::Arc;

use halopdf_render::{PageRenderer, RenderRequest, RequestKind};

use crate::support::pdf;

/// A zlib stream of `1 + 258 * matches` zero bytes: one literal, then matches of length 258 at
/// distance 1, in one fixed-Huffman block (no compressor is a dependency of the tests).
fn zeros(matches: usize) -> Vec<u8> {
    struct Bits {
        out: Vec<u8>,
        acc: u64,
        count: u32,
    }
    impl Bits {
        /// `count` low bits of `value`, least significant first.
        fn put(&mut self, value: u64, count: u32) {
            self.acc |= value << self.count;
            self.count += count;
            while self.count >= 8 {
                self.out.push((self.acc & 0xff) as u8);
                self.acc >>= 8;
                self.count -= 8;
            }
        }
        /// A Huffman code of `count` bits, most significant first.
        fn code(&mut self, code: u64, count: u32) {
            for i in (0..count).rev() {
                self.put((code >> i) & 1, 1);
            }
        }
    }
    let mut bits = Bits { out: vec![0x78, 0x01], acc: 0, count: 0 };
    bits.put(1, 1); // the last block
    bits.put(1, 2); // fixed codes
    bits.code(0x30, 8); // the literal 0
    for _ in 0..matches {
        bits.code(0b1100_0101, 8); // length 258
        bits.code(0, 5); // distance 1
    }
    bits.code(0, 7); // the end of the block
    bits.put(0, 7); // pad the last byte
    let total = 1 + 258 * matches as u64;
    let adler = (((total % 65521) as u32) << 16) | 1;
    bits.out.extend_from_slice(&adler.to_be_bytes());
    bits.out
}

/// A page's text is incomplete when its content was cut at the renderer's limits (#623); a page
/// read whole carries no such mark.
#[test]
fn a_pages_text_says_when_its_content_was_cut() {
    // 295 MiB of zero bytes (white space), past the renderer's 256 MiB per-stream limit, as one Flate stream.
    let stream = zeros(1_200_000);
    let mut bytes = b"%PDF-1.7\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Contents 4 0 R >> endobj\n".to_vec();
    bytes.extend_from_slice(format!("4 0 obj << /Filter /FlateDecode /Length {} >> stream\n", stream.len()).as_bytes());
    bytes.extend_from_slice(&stream);
    bytes.extend_from_slice(b"\nendstream endobj\ntrailer << /Root 1 0 R >>\n%%EOF\n");
    let read = |bytes: Vec<u8>| {
        let out =
            PageRenderer::new(Arc::new(bytes), Default::default()).render(RenderRequest { page: 0, kind: RequestKind::Text, ..Default::default() });
        assert!(out.error.is_none(), "{:?}", out.error);
        out.text.expect("the page's text").truncated
    };
    assert!(read(bytes), "the cut page says so");
    assert!(!read(pdf::pages(1, "")), "a page read whole carries no mark");
}
