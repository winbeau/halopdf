//! Damaged and hostile files: every call the application makes on them answers (with a result or
//! an error) rather than panicking or running on without end.

use std::sync::Arc;

use halopdf_engine::field_table::{self, FieldTable, TableColumn};
use halopdf_engine::{Edit, FieldProps, NewField, Session};

use crate::support::pdf;

/// Six pages whose page tree has a dangling `/Kids` entry after the third (#2660). Each page has two
/// links and a note, the sixth also a text field and an added text.
fn dangling_kid_pdf() -> Vec<u8> {
    let pages: Vec<u32> = (0..6).map(|i| 10 + 2 * i).collect();
    let mut kids: Vec<u32> = pages[..3].to_vec();
    kids.push(77); // does not exist
    kids.extend(&pages[3..]);
    let kids: Vec<String> = kids.iter().map(|k| format!("{k} 0 R")).collect();
    let mut objects: Vec<(u32, String)> = vec![
        (1, "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [50 0 R] >> >>".into()),
        (2, format!("<< /Type /Pages /Kids [{}] /Count 6 >>", kids.join(" "))),
        (90, "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into()),
    ];
    for (i, &page) in pages.iter().enumerate() {
        let text = format!("BT /F1 24 Tf 50 300 Td (Page {}) Tj ET", i + 1);
        let (field, contents) = if i == 5 { (" 50 0 R", format!("[{} 0 R 60 0 R]", page + 1)) } else { ("", format!("{} 0 R", page + 1)) };
        objects.push((
            page,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Resources << /Font << /F1 90 0 R >> >> /Contents {contents} \
                 /Annots [<< /Type /Annot /Subtype /Link /Rect [10 10 100 40] /Dest [10 0 R /Fit] >> \
                 << /Type /Annot /Subtype /Link /Rect [10 50 100 80] /A << /S /URI /URI (https://example.com/) >> >> \
                 << /Type /Annot /Subtype /Text /Rect [200 200 220 220] /Contents (note) /T (author) >>{field}] >>"
            ),
        ));
        objects.push((page + 1, format!("<< /Length {} >>\nstream\n{text}\nendstream", text.len())));
    }
    objects.push((50, "<< /FT /Tx /T (name) /Type /Annot /Subtype /Widget /Rect [50 100 250 130] /P 20 0 R >>".into()));
    let added = "BT /F1 12 Tf 72 80 Td (AddedSample) Tj ET";
    objects.push((
        60,
        format!(
            "<< /PCMark /Added /PCAdded << /Kind /Text /Rect [70 70 150 100] /Text (AddedSample) /Size 12 >> /Length {} >>\nstream\n{added}\nendstream",
            added.len()
        ),
    ));
    objects.sort_by_key(|(number, _)| *number);
    pdf::build_numbered(&objects, 100)
}

/// #2660: with a dangling kid in the page tree, the calls the application makes — listing the links
/// and the added content of every page, changing a field on the sixth page, saving — answer rather
/// than index the pages with a page number the other layer does not have. (The reader now skips
/// the dangling kid and sees all six pages, as the editing layer does; the mismatch the issue
/// describes can't be built any more, the calls are the same.)
#[test]
fn nothing_panics_on_a_page_tree_with_a_dangling_kid() {
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let id = s.open("in.pdf", None, Arc::new(dangling_kid_pdf()), None).expect("the damaged file opens");
    let doc = s.get(id).unwrap();
    assert_eq!(doc.info.pages.len(), 6, "the dangling kid is skipped and the six pages read");
    // Listing still reports what is on all 6 pages.
    assert_eq!(doc.links().len(), 12, "{:?}", doc.links().iter().map(|l| l.page).collect::<Vec<_>>());
    // The added text on page 6, where it is.
    let added: Vec<_> = doc.added().iter().filter(|item| item.page == 5).collect();
    assert_eq!(added.len(), 1);
    assert_eq!(added[0].content.rect(), [70.0, 70.0, 150.0, 100.0]);
    let field_rect = |s: &Session| s.get(id).unwrap().form.iter().find(|f| f.name == "name").map(|f| f.widgets[0].rect);
    let before = field_rect(&s);
    assert!(before.is_some(), "the field on page 6 is listed");

    // The field sits on the sixth page; the editing layer sees all 6 pages, so the change succeeds.
    let props = FieldProps { rect: Some((0, [10.0, 10.0, 60.0, 30.0])), ..Default::default() };
    s.apply(id, Edit::SetFieldProps { name: "name".into(), props: Box::new(props) }).expect("a field on the sixth page can be moved");
    assert_eq!(field_rect(&s), Some([10.0, 10.0, 60.0, 30.0]));
    assert_ne!(field_rect(&s), before);
    assert_eq!(s.get(id).unwrap().links().len(), 12);
    let saved = s.save_bytes(id).expect("the file saves");
    let again = Session::new().open("saved.pdf", None, saved, None);
    assert!(again.is_ok(), "{again:?}");
}

/// Which structure refers to itself: the page tree, the named destinations, or the name tree.
#[derive(Clone, Copy, Debug)]
enum Cyclic {
    Pages,
    Dests,
    Names,
}

/// A file in which `cyclic` refers to itself (#9027): walking it without a guard never ends. The
/// other structures are normal.
fn cyclic_pdf(cyclic: Cyclic) -> Vec<u8> {
    let (page_kids, dests_key, names_key) = match cyclic {
        Cyclic::Pages => ("3 0 R 2 0 R", "", ""),
        Cyclic::Dests => ("3 0 R", " /Dests 6 0 R", ""),
        Cyclic::Names => ("3 0 R", "", " /Names 7 0 R"),
    };
    let objects: Vec<(u32, String)> = vec![
        (1, format!("<< /Type /Catalog /Pages 2 0 R{dests_key}{names_key} >>")),
        (2, format!("<< /Type /Pages /Kids [{page_kids}] /Count 1 >>")),
        (3, "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >>".into()),
        (4, "<< /Length 44 >>\nstream\nBT /F1 12 Tf 72 700 Td (Please wait...) Tj ET\nendstream".into()),
        (6, "<< /cyc 8 0 R >>".into()),
        (7, "<< /Dests 9 0 R >>".into()),
        (8, "<< /D 8 0 R >>".into()),
        (9, "<< /Names [(end) 3 0 R] /Kids [9 0 R] >>".into()),
    ];
    pdf::build_numbered(&objects, 10)
}

/// #9027: a file whose page tree, destinations or name tree refers to itself used to make the walk
/// that runs on open go round forever. Opening must answer, and so must the edits and the saves
/// that walk those structures (a page deleted prunes the destinations).
#[test]
fn a_file_whose_trees_refer_to_themselves_opens_edits_and_saves() {
    for cyclic in [Cyclic::Pages, Cyclic::Dests, Cyclic::Names] {
        let mut s = Session::new().with_clock(|| 1_700_000_000);
        let id = s.open("in.pdf", None, Arc::new(cyclic_pdf(cyclic)), None).expect("the cyclic file opens");
        let name = format!("{cyclic:?}");
        // Each of these answers with a result or an error, which is all this asks.
        let _ = s.apply(id, Edit::SetInfo { key: "Title".into(), value: "Cyclic".into() });
        let _ = s.apply(id, Edit::RotatePages { pages: vec![0], degrees: 90 });
        let _ = s.apply(id, Edit::InsertBlankPage { at: 1, width: 200.0, height: 200.0 });
        let _ = s.apply(id, Edit::DeletePages { pages: vec![0] });
        let _ = s.get(id).unwrap().links();
        let _ = s.get(id).unwrap().text_blocks(0);
        let _ = s.save_bytes(id).map(|bytes| Session::new().open("saved.pdf", None, bytes, None).map(|_| ()));
        let _ = s.save_full_bytes(id);
        assert!(s.get(id).is_some(), "{name}");
    }
}

/// `source_widget` counts against the source's widgets: no value of it but the source's one widget
/// panics or adds a field, whether it reaches the grid's copy or the copy edit itself.
#[test]
fn hostile_source_widgets_are_refused_without_a_panic() {
    let mut s = Session::new();
    let blank = s.create_blank(300.0, 400.0, 1).unwrap();
    let id = s.open("grid.pdf", None, blank, None).unwrap();
    s.apply(
        id,
        Edit::AddField { page: 0, rect: [20.0, 300.0, 180.0, 330.0], kind: NewField::Text { multiline: false }, name: Some("source".into()) },
    )
    .unwrap();
    let mut table = FieldTable::new([20.0, 100.0, 180.0, 180.0], "unused");
    table.rows = 2;
    table.columns = vec![TableColumn { pattern: "cell_N".into(), width: 1.0 }];
    let (page, form) = {
        let doc = s.get(id).unwrap();
        (doc.info.pages[0].clone(), doc.form.clone())
    };
    let before = form.len();
    let ok = field_table::copy_edit(&table, 0, &page, &form, "source", 0);
    assert!(ok.is_ok(), "the source's one widget copies: {ok:?}");
    for widget in [1, 2, 7, usize::MAX - 1, usize::MAX] {
        assert!(!field_table::copyable(&form[0], widget), "widget {widget}");
        let refused = field_table::copy_edit(&table, 0, &page, &form, "source", widget);
        assert!(refused.is_err(), "widget {widget}: {refused:?}");
        // The edit itself, as a hostile caller would build it.
        let copy = Edit::CopyField { source: "source".into(), widget, page: 0, rect: [20.0, 100.0, 100.0, 130.0], name: "copy".into() };
        assert!(s.apply(id, copy).is_err(), "widget {widget}");
        assert_eq!(s.get(id).unwrap().form.len(), before, "no field was added for widget {widget}");
    }
    // Not a field the form has.
    assert!(field_table::copy_edit(&table, 0, &page, &form, "nothing", 0).is_err());
}
