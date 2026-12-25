//! Small PDF builders and readers shared by the integration tests.

use std::sync::Arc;

use halopdf_render::{PageRenderer, RenderConfig, RenderRequest, RequestKind};

/// A file from object bodies: object `i + 1` is `bodies[i]`, the catalog is object 1.
/// `trailer` is added to the trailer dictionary (`/Info 4 0 R`).
pub fn build<T: AsRef<[u8]>>(bodies: &[T], trailer: &str) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(body.as_ref());
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", bodies.len() + 1).as_bytes());
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R {trailer} >>\nstartxref\n{xref}\n%%EOF\n", bodies.len() + 1).as_bytes());
    out
}

/// A stream object body with `dict` entries (no `/Length`).
pub fn stream(dict: &str, data: impl AsRef<[u8]>) -> Vec<u8> {
    let data = data.as_ref();
    let mut out = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
    out.extend_from_slice(data);
    out.extend_from_slice(b"\nendstream");
    out
}

/// An `n`-page document, 200 × 300, page `i` showing "Page i+1" in Helvetica: the font is object
/// 3 and page `i` is object `4 + 2i` with its content in the next one. `catalog` is added to the
/// catalog dictionary.
pub fn pages(n: usize, catalog: &str) -> Vec<u8> {
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 4 + 2 * i)).collect();
    let mut bodies: Vec<Vec<u8>> = vec![
        format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>").into_bytes(),
        format!("<< /Type /Pages /Kids [{}] /Count {n} /MediaBox [0 0 200 300] >>", kids.join(" ")).into_bytes(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
    ];
    for i in 0..n {
        bodies.push(format!("<< /Type /Page /Parent 2 0 R /Contents {} 0 R /Resources << /Font << /F1 3 0 R >> >> >>", 5 + 2 * i).into_bytes());
        bodies.push(stream("", format!("BT /F1 24 Tf 20 150 Td (Page {}) Tj ET", i + 1)));
    }
    build(&bodies, "")
}

/// `file` ([`build`]) without its cross-reference table: every copy of it is written anew.
pub fn without_table(file: &[u8]) -> Arc<Vec<u8>> {
    let table = file.windows(7).rposition(|w| w == b"xref\n0 ").unwrap();
    Arc::new(file[..table].to_vec())
}

/// Page `page` drawn at `scale`: its width, height and RGBA bytes.
pub fn render(bytes: &Arc<Vec<u8>>, page: usize, scale: f32) -> (u32, u32, Vec<u8>) {
    let mut renderer = PageRenderer::new(bytes.clone(), RenderConfig::default());
    let out = renderer.render(RenderRequest { page, kind: RequestKind::Pixels, scale, ..Default::default() });
    assert!(out.error.is_none(), "page {page} could not be drawn: {:?}", out.error);
    (out.width, out.height, out.rgba.to_vec())
}

/// The text of page `page`, trimmed.
pub fn text(bytes: &Arc<Vec<u8>>, page: usize) -> String {
    let mut renderer = PageRenderer::new(bytes.clone(), RenderConfig::default());
    let out = renderer.render(RenderRequest { page, kind: RequestKind::Text, scale: 1.0, ..Default::default() });
    out.text.map(|t| t.plain_text().trim().to_string()).unwrap_or_default()
}

/// Page `page`'s content stream data as text, its pieces joined in order.
pub fn content(bytes: &Arc<Vec<u8>>, page: usize) -> String {
    let doc = halopdf_cos::Document::open(bytes.clone()).unwrap();
    let page = halopdf_model::pages(&doc).into_iter().nth(page).unwrap();
    let contents = doc.resolve(page.dict.get(b"Contents").unwrap());
    let pieces: Vec<_> = match &*contents {
        halopdf_cos::Object::Array(items) => items.iter().map(|i| doc.resolve(i)).collect(),
        _ => vec![contents.clone()],
    };
    pieces
        .iter()
        .filter_map(|piece| match &**piece {
            halopdf_cos::Object::Stream(s) => Some(String::from_utf8_lossy(&s.decoded().unwrap()).into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A file from numbered objects, whose numbers need not be consecutive: the cross-reference table
/// has `size` entries and marks the numbers that are not given as free.
pub fn build_numbered(objects: &[(u32, String)], size: usize) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = vec![None; size];
    for (number, body) in objects {
        if let Some(slot) = offsets.get_mut(*number as usize) {
            *slot = Some(out.len());
        }
        out.extend_from_slice(format!("{number} 0 obj\n{body}\nendobj\n").as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
    for offset in offsets.iter().skip(1) {
        match offset {
            Some(at) => out.extend_from_slice(format!("{at:010} 00000 n \n").as_bytes()),
            None => out.extend_from_slice(b"0000000000 65535 f \n"),
        }
    }
    out.extend_from_slice(format!("trailer << /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes());
    out
}
