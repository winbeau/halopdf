//! Office documents converted by a real LibreOffice (File ▸ Open, Create ▸ Multiple files, Combine
//! Files), with the converted text checked. Every test here skips when LibreOffice isn't installed,
//! which is the case on CI; run them on a machine that has it.

use std::sync::Arc;

use halopdf_engine::{EditError, Session, SourceKind};

use crate::support::{office, pdf};

/// A file name, its bytes and the words its PDF holds.
type Sample = (&'static str, Arc<Vec<u8>>, &'static [&'static str]);

/// One Word, Excel, PowerPoint and RTF file, each carrying its own word.
fn files() -> [Sample; 4] {
    [
        ("letter.docx", Arc::new(office::docx("Quokka letter")), &["Quokka letter"]),
        ("budget.xlsx", Arc::new(office::xlsx("Narwhal budget")), &["Narwhal budget", "42"]),
        ("deck.pptx", Arc::new(office::pptx("Axolotl deck")), &["Axolotl deck"]),
        ("notes.rtf", Arc::new(office::rtf("Pangolin notes")), &["Pangolin notes"]),
    ]
}

/// Converts `bytes` as File ▸ Open does; `None` (after saying so) when LibreOffice isn't installed.
fn convert(s: &Session, name: &str, bytes: &Arc<Vec<u8>>) -> Option<Arc<Vec<u8>>> {
    match s.convert_to_pdf(name, bytes) {
        Ok((kind, pdf)) => {
            assert_eq!(kind, SourceKind::Office, "{name}");
            Some(pdf)
        }
        Err(EditError::Source(why)) if why.contains("needs LibreOffice") => {
            eprintln!("skipped: LibreOffice isn't installed");
            None
        }
        Err(e) => panic!("{name}: {e}"),
    }
}

/// The text of every page, runs of whitespace made single spaces.
fn page_text(bytes: &Arc<Vec<u8>>, pages: usize) -> Vec<String> {
    (0..pages).map(|page| pdf::text(bytes, page).split_whitespace().collect::<Vec<_>>().join(" ")).collect()
}

/// Each Office format converts to a PDF of its own that holds the document's text (and, for the
/// spreadsheet, the formula's value).
#[test]
fn office_documents_convert_separately_with_their_text() {
    let s = Session::new();
    for (name, bytes, words) in files() {
        let Some(made) = convert(&s, name, &bytes) else { return };
        let text = page_text(&made, 1).join("\n");
        for word in words {
            assert!(text.contains(word), "{name}: {word:?} not in {text:?}");
        }
    }
}

/// Office documents combine, in the order given, one bookmark each; beside a PDF made here, with a
/// page range for one of them.
#[test]
fn office_documents_combine_in_order_with_a_bookmark_each() {
    let mut s = Session::new();
    let by_name = |name: &str| files().into_iter().find(|(n, ..)| *n == name).unwrap().1;
    let order = ["deck.pptx", "letter.docx", "budget.xlsx", "notes.rtf"];
    let mut sources = Vec::new();
    for name in order {
        let Some(made) = convert(&s, name, &by_name(name)) else { return };
        let title = name.split_once('.').map_or(name, |(stem, _)| stem);
        sources.push((title.to_owned(), made, None));
    }
    let combined = s.combine_ranges(&sources).unwrap();
    let id = s.open_new("all.pdf", combined.clone()).unwrap();
    let pages = page_text(&combined, s.get(id).unwrap().info.pages.len());
    assert_eq!(pages.len(), 4, "{pages:?}");
    for (page, word) in pages.iter().zip(["Axolotl deck", "Quokka letter", "Narwhal budget", "Pangolin notes"]) {
        assert!(page.contains(word), "{word:?} not in {page:?}");
    }
    let titles: Vec<&str> = s.get(id).unwrap().info.outline.iter().map(|b| b.title.as_str()).collect();
    assert_eq!(titles, ["deck", "letter", "budget", "notes"]);

    // Combine takes them beside a PDF, with a page range for one of them.
    let (kind, cover) = s.convert_to_pdf("cover.txt", &Arc::new(b"Cover page".to_vec())).unwrap();
    assert_eq!(kind, SourceKind::Text);
    let notes = sources[3].1.clone();
    let letter = sources[1].1.clone();
    let beside =
        s.combine_ranges(&[("cover".into(), cover, None), ("notes".into(), notes, Some("1".into())), ("letter".into(), letter, None)]).unwrap();
    let id = s.open_new("beside.pdf", beside.clone()).unwrap();
    let pages = page_text(&beside, s.get(id).unwrap().info.pages.len());
    assert_eq!(pages.len(), 3, "{pages:?}");
    for (page, word) in pages.iter().zip(["Cover page", "Pangolin notes", "Quokka letter"]) {
        assert!(page.contains(word), "{word:?} not in {page:?}");
    }
}
