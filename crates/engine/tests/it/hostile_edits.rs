//! Edits and reads called with hostile values: page numbers at the ends of the range, numbers that
//! are not numbers, enormous or odd text. Every call must answer (with a result or an error) rather
//! than panic, and the document must still save and open again afterwards.
//!
//! The command-line tools this guarded used to be called with JSON of every type; the engine takes
//! typed values, so what is left to break is the range of each value: a page that does not exist, a
//! rectangle with a NaN in it, a 100,000-character name.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use halopdf_engine::{DocId, Edit, NewField, Session};

/// Page numbers and counts that are not in a three-page document, or that sit at the ends of what a
/// `usize` holds.
fn hostile_indices() -> Vec<usize> {
    vec![0, 1, 2, 3, 4, 1_000_000, u32::MAX as usize, usize::MAX - 1, usize::MAX]
}

/// Lists of pages: empty, repeated, out of range, and long.
fn hostile_page_lists() -> Vec<Vec<usize>> {
    vec![
        vec![],
        vec![0],
        vec![usize::MAX],
        vec![0, usize::MAX],
        vec![2, 2, 2, 2],
        vec![3],
        vec![1_000_000, 0],
        vec![0; 10_000],
        (0..5_000).rev().collect(),
    ]
}

/// Numbers that break sums, comparisons and conversions.
fn hostile_floats() -> Vec<f64> {
    vec![0.0, -0.0, 1.0, -1.0, 0.5, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::MAX, f64::MIN, f64::MIN_POSITIVE, 1e308, -1e308]
}

/// Text that is empty, enormous, or full of separators, control characters and bidirectional marks.
fn hostile_strings() -> Vec<String> {
    vec![
        String::new(),
        " ".into(),
        "\0".into(),
        "\u{202E}gnp.txe".into(),
        "💥🙈".into(),
        "%n%s%p".into(),
        "../".repeat(64),
        "a".repeat(100_000),
        "(".repeat(5_000),
    ]
}

/// A rectangle for each hostile float in each corner, and the usual ones.
fn hostile_rects() -> Vec<[f64; 4]> {
    let mut rects = vec![[0.0; 4], [10.0, 10.0, 5.0, 5.0], [0.0, 0.0, 612.0, 792.0]];
    for f in hostile_floats() {
        rects.extend([[f, 0.0, 10.0, 10.0], [0.0, f, 10.0, 10.0], [0.0, 0.0, f, 10.0], [0.0, 0.0, 10.0, f], [f; 4]]);
    }
    rects
}

/// Index paths into the bookmark tree.
fn hostile_paths() -> Vec<Vec<usize>> {
    vec![vec![], vec![0], vec![usize::MAX], vec![0, 0, 0], vec![0, usize::MAX], vec![7; 200]]
}

/// A session with a fresh three-page document open.
fn open_blank() -> (Session, DocId) {
    let mut session = Session::new().with_clock(|| 1_700_000_000);
    let bytes = session.create_blank(612.0, 792.0, 3).expect("a blank document");
    let id = session.open("blank.pdf", None, bytes, None).expect("the blank document opens");
    (session, id)
}

/// Applies `edit` on a fresh document and checks that nothing panics, that the document still saves,
/// and that what it saved opens. Returns what went wrong.
fn try_edit(edit: &Edit) -> Option<String> {
    let (mut session, id) = open_blank();
    let name = format!("{edit:?}").chars().take(160).collect::<String>();
    if catch_unwind(AssertUnwindSafe(|| {
        let _ = session.apply(id, edit.clone());
    }))
    .is_err()
    {
        return Some(format!("{name}: panicked"));
    }
    match catch_unwind(AssertUnwindSafe(|| session.save_bytes(id))) {
        Err(_) => Some(format!("{name}: saving afterwards panicked")),
        Ok(Err(_)) => None,
        Ok(Ok(saved)) => match catch_unwind(AssertUnwindSafe(|| Session::new().open("saved.pdf", None, saved, None).map(|_| ()))) {
            Err(_) => Some(format!("{name}: opening what it saved panicked")),
            Ok(_) => None,
        },
    }
}

fn check(edits: Vec<Edit>) {
    let failures: Vec<String> = edits.iter().filter_map(try_edit).collect();
    for failure in &failures {
        eprintln!("  {failure}");
    }
    assert!(failures.is_empty(), "{} of {} edits failed; the first is: {}", failures.len(), edits.len(), failures.first().map_or("", String::as_str));
}

#[test]
fn page_edits_with_pages_that_do_not_exist_answer() {
    let mut edits = Vec::new();
    for pages in hostile_page_lists() {
        for degrees in [0, 45, 90, -90, 360, i64::MIN, i64::MAX] {
            edits.push(Edit::RotatePages { pages: pages.clone(), degrees });
        }
        edits.push(Edit::DeletePages { pages: pages.clone() });
        edits.push(Edit::ReversePages { pages: pages.clone() });
        for to in hostile_indices() {
            edits.push(Edit::MovePages { pages: pages.clone(), to });
        }
        for at in [None, Some(0), Some(usize::MAX)] {
            edits.push(Edit::DuplicatePages { pages: pages.clone(), at });
        }
    }
    check(edits);
}

#[test]
fn inserting_pages_of_any_size_answers() {
    let mut edits = Vec::new();
    for at in hostile_indices() {
        for width in hostile_floats() {
            for height in [1.0, f64::NAN, f64::INFINITY, -1.0, 1e308] {
                edits.push(Edit::InsertBlankPage { at, width, height });
            }
        }
    }
    check(edits);
}

#[test]
fn numbering_pages_over_any_range_answers() {
    let mut edits = Vec::new();
    for from in hostile_indices() {
        for to in hostile_indices() {
            for first in [0, 1, u32::MAX] {
                edits.push(Edit::NumberPages { from, to, style: halopdf_organize::LabelStyle::UpperRoman, prefix: "A-".repeat(from.min(3)), first });
            }
        }
    }
    check(edits);
}

#[test]
fn bookmark_edits_with_hostile_positions_and_text_answer() {
    let mut edits = Vec::new();
    for title in hostile_strings() {
        for page in hostile_indices() {
            for parent in hostile_paths() {
                edits.push(Edit::AddBookmark { parent, index: page, title: title.clone(), page, left: None, top: None });
            }
            for coordinate in hostile_floats() {
                edits.push(Edit::AddBookmark {
                    parent: vec![],
                    index: 0,
                    title: title.clone(),
                    page: page.min(2),
                    left: Some(coordinate),
                    top: Some(coordinate),
                });
            }
        }
        for path in hostile_paths() {
            edits.push(Edit::RenameBookmark { path, title: title.clone() });
        }
    }
    for path in hostile_paths() {
        edits.push(Edit::DeleteBookmark { path: path.clone() });
        for page in hostile_indices() {
            edits.push(Edit::SetBookmarkPage { path: path.clone(), page });
        }
        for to_parent in hostile_paths() {
            edits.push(Edit::MoveBookmark { from: path.clone(), to_parent, index: usize::MAX });
        }
    }
    check(edits);
}

#[test]
fn document_info_with_any_text_answers() {
    let mut edits = Vec::new();
    for key in hostile_strings() {
        for value in hostile_strings() {
            edits.push(Edit::SetInfo { key: key.clone(), value });
        }
    }
    check(edits);
}

#[test]
fn annotation_edits_on_annotations_that_do_not_exist_answer() {
    let mut edits = Vec::new();
    for page in hostile_indices() {
        for index in hostile_indices() {
            edits.push(Edit::DeleteAnnotation { page, index });
            for text in hostile_strings() {
                edits.push(Edit::SetAnnotationContents { page, index, text });
            }
            for d in hostile_floats() {
                edits.push(Edit::MoveAnnotation { page, index, dx: d, dy: d });
                edits.push(Edit::FontSizeAnnotation { page, index, size: d });
            }
            for rect in hostile_rects() {
                edits.push(Edit::ResizeAnnotation { page, index, rect });
            }
            edits.push(Edit::ReshapeAnnotation { page, index, points: vec![[f64::NAN, f64::INFINITY], [1e308, -1e308]] });
            edits.push(Edit::EraseInk { page, index, path: vec![[f64::NAN, 0.0]; 1_000], radius: f64::NAN });
        }
    }
    check(edits);
}

#[test]
fn adding_and_copying_fields_with_hostile_names_and_rectangles_answers() {
    let mut edits = Vec::new();
    for page in hostile_indices() {
        for rect in hostile_rects() {
            edits.push(Edit::AddField { page, rect, kind: NewField::Text { multiline: false }, name: Some("field".into()) });
        }
        for name in hostile_strings() {
            edits.push(Edit::AddField {
                page: page.min(2),
                rect: [20.0, 20.0, 180.0, 50.0],
                kind: NewField::Text { multiline: true },
                name: Some(name),
            });
        }
    }
    for source in hostile_strings() {
        for widget in hostile_indices() {
            edits.push(Edit::CopyField { source: source.clone(), widget, page: 0, rect: [20.0, 100.0, 100.0, 130.0], name: "copy".into() });
        }
    }
    check(edits);
}

#[test]
fn page_templates_with_any_name_and_position_answer() {
    let mut edits = Vec::new();
    for name in hostile_strings() {
        for at in hostile_indices() {
            for rename in [false, true] {
                edits.push(Edit::SpawnTemplate { name: name.clone(), at, rename });
            }
        }
        edits.push(Edit::SetTemplateHidden { name, hidden: true });
    }
    check(edits);
}

/// Reads on a document that came back from damaged edits: the pages are still drawn, their text
/// read and the file saved in both styles.
#[test]
fn reads_after_a_run_of_refused_edits_answer() {
    let (mut session, id) = open_blank();
    for pages in hostile_page_lists() {
        let _ = session.apply(id, Edit::DeletePages { pages });
    }
    let _ = session.apply(id, Edit::RotatePages { pages: vec![usize::MAX], degrees: i64::MIN });
    let doc = session.get(id).expect("the document is still open");
    let count = doc.info.pages.len();
    assert!(count >= 1, "a refused delete must not empty the document: {count} pages");
    for page in hostile_indices() {
        let _ = doc.text_blocks(page);
    }
    let _ = doc.links();
    let saved = session.save_bytes(id).expect("the document saves");
    let full = session.save_full_bytes(id).expect("the document saves in full");
    for bytes in [saved, full] {
        let reopened: Result<_, _> = Session::new().open("again.pdf", None, Arc::clone(&bytes), None);
        assert!(reopened.is_ok(), "{:?}", reopened.err());
    }
}
