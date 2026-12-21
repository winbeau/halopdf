//! Web addresses written in a page's text: found for the link bar and for Create links from URLs.

use std::sync::Arc;

use halopdf_engine::{Edit, LinkStyle, Session};

use crate::support::pdf;

/// An address on a layer the viewer hides is not a text link, and Create links from URLs makes no
/// link there: both read the page text with the layers as they were left (ISO 32000-2 §8.11.3.1:
/// hidden optional content "shall not be drawn").
#[test]
fn text_links_leave_out_addresses_on_hidden_layers() {
    let content =
        "BT /F1 14 Tf 72 700 Td (https://example.com/shown) Tj ET\n/OC /L1 BDC BT /F1 14 Tf 72 650 Td (https://example.com/layered) Tj ET EMC\n";
    let bodies = [
        b"<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [6 0 R] /D << /Order [6 0 R] >> >> >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 5 0 R >> /Properties << /L1 6 0 R >> >> /Contents 4 0 R >>".to_vec(),
        pdf::stream("", content),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
        b"<< /Type /OCG /Name (Addresses) >>".to_vec(),
    ];
    let mut s = Session::new();
    let id = s.open("layers.pdf", None, Arc::new(pdf::build(&bodies, "")), None).unwrap();
    assert_eq!(s.get(id).unwrap().info.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Addresses"]);

    let listed = |s: &Session| -> Vec<String> { s.text_links(id, 0).links.into_iter().map(|(_, link)| link.uri).collect() };
    let shown = "https://example.com/shown";
    let layered = "https://example.com/layered";
    assert_eq!(listed(&s), [shown, layered]);

    assert!(s.set_layer_visible(id, 0, false));
    assert_eq!(listed(&s), [shown]);
    let found = s.find_urls(id);
    assert_eq!(found.iter().map(|f| f.2.as_str()).collect::<Vec<_>>(), [shown], "no link over the hidden address");
    s.apply(id, Edit::AddLinks { links: found, style: LinkStyle::default() }).unwrap();
    s.undo(id).unwrap();

    assert!(s.set_layer_visible(id, 0, true));
    assert_eq!(listed(&s), [shown, layered]);
    let found = s.find_urls(id);
    assert_eq!(found.iter().map(|f| f.2.as_str()).collect::<Vec<_>>(), [shown, layered]);
}
