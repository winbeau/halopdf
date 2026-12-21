//! The calculation order of a form: which calculated field each row of it is.

use std::sync::Arc;

use halopdf_engine::Session;
use halopdf_forms::af::{CalcOp, Calculate};

use crate::support::pdf;

/// A calculated text field named `name` that sums `reads`.
fn summing(name: &str, y: u32, reads: &str) -> String {
    format!(
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T ({name}) /Rect [50 {y} 250 {}] /P 3 0 R /AA << /C << /S /JavaScript /JS (AFSimple_Calculate\\(\"SUM\", \"{reads}\"\\);) >> >> >>",
        y + 20
    )
}

/// Each row of the calculation order gets its own field's formula, even where two fields share a
/// name (a malformed form): the first dup sums src, the second x.
#[test]
fn the_calculation_order_gives_each_field_its_own_formula() {
    let bodies = [
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R 6 0 R 7 0 R 8 0 R] >>".to_owned(),
        "<< /Fields [5 0 R 6 0 R 7 0 R 8 0 R] /DA (/Helv 0 Tf 0 g) /CO [6 0 R 7 0 R 5 0 R] >>".to_owned(),
        summing("dup", 700, "x"),
        summing("dup", 660, "src"),
        summing("src", 620, "x"),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (x) /Rect [50 580 250 600] /P 3 0 R /V (3) >>".to_owned(),
    ];
    let mut s = Session::new();
    let id = s.open("dup.pdf", None, Arc::new(pdf::build(&bodies, "")), None).unwrap();
    let doc = s.get(id).unwrap();
    let order = doc.calculation_order();
    let names: Vec<&str> = order.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["dup", "src", "dup"]);
    // By field object, not name: the formula of each row is its own field's.
    let formulas: Vec<Calculate> =
        order.fields.iter().map(|row| doc.form.iter().find(|f| f.obj == row.obj).unwrap().actions.calculate.clone()).collect();
    assert_eq!(
        formulas,
        [
            Calculate::Simple { op: CalcOp::Sum, fields: vec!["src".into()] },
            Calculate::Simple { op: CalcOp::Sum, fields: vec!["x".into()] },
            Calculate::Simple { op: CalcOp::Sum, fields: vec!["x".into()] },
        ]
    );
    assert_eq!(
        order.fields.iter().map(|f| f.reads.clone()).collect::<Vec<_>>(),
        [vec!["src".to_owned()], vec!["x".to_owned()], vec!["x".to_owned()]]
    );
}
