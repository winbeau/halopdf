//! Comments through FDF: exported from one file, imported into another, saved.

use std::sync::Arc;

use halopdf_engine::{DataFormat, Edit, Session};

use crate::support::pdf;

/// A comment whose rectangle and colour are written as indirect numbers (legal PDF: every number
/// in the arrays is its own object) keeps them through an FDF export, an import into another
/// document and a save.
#[test]
fn fdf_nested_comment_values_survive_export_import_and_save() {
    let bodies = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 400] >>",
        "<< /Type /Page /Parent 2 0 R /Annots [4 0 R] >>",
        "<< /Type /Annot /Subtype /Square /NM (nested-values) /Rect [5 0 R 6 0 R 7 0 R 8 0 R] /C [9 0 R 10 0 R 11 0 R] >>",
        "10",
        "20",
        "30",
        "40",
        "0.25",
        "0.5",
        "0.75",
    ];
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let source = s.open("source.pdf", None, Arc::new(pdf::build(&bodies, "")), None).unwrap();
    let fdf = s.export_data(source, DataFormat::Fdf, true, false).unwrap();
    assert!(fdf.starts_with(b"%FDF-1.2"));

    let blank = s.create_blank(300.0, 400.0, 1).unwrap();
    let target = s.open("b.pdf", None, blank, None).unwrap();
    s.apply(target, Edit::ImportData { name: "notes.fdf".into(), bytes: Arc::new(fdf) }).unwrap();
    let saved = s.save_bytes(target).unwrap();
    let mut reader = Session::new();
    let reopened = reader.open("restored.pdf", None, saved, None).unwrap();
    let comments: Vec<_> = reader.get(reopened).unwrap().info.annotations.iter().filter(|a| a.subtype == "Square").cloned().collect();
    assert_eq!(comments.len(), 1, "{comments:?}");
    // The source's own inspection may read indirect numbers as defaults: the restored values are
    // the fixture's known ones.
    assert_eq!(comments[0].rect, [10.0, 20.0, 30.0, 40.0]);
    let color = comments[0].color.expect("a colour");
    assert!(color.iter().zip([0.25, 0.5, 0.75]).all(|(a, b)| (a - b).abs() < 0.01), "{color:?}");
}
