use std::sync::Arc;

use halopdf_cos::Document;
use halopdf_testkit::Pdf;

use super::has_unrun_scripts;

/// A one-page form: `catalog` and `page` add entries to those dictionaries, `field` to the one
/// text field, and `link` to a link annotation.
fn form(catalog: &str, page: &str, field: &str, link: &str) -> Document {
    let bytes = Pdf::new()
        .obj(format!("<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] >> {catalog} >>"))
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 300] >>")
        .obj(format!("<< /Type /Page /Parent 2 0 R /Annots [4 0 R 5 0 R] {page} >>"))
        .obj(format!("<< /Type /Annot /Subtype /Widget /T (f) /Rect [20 20 180 40] /P 3 0 R /F 4 {field} >>"))
        .obj(format!("<< /Type /Annot /Subtype /Link /Rect [20 60 180 80] {link} >>"))
        .build();
    Document::open(Arc::new(bytes)).unwrap()
}

/// Every place a script can sit counts, except the calculations and formats HaloPDF does itself.
#[test]
fn scripts_halopdf_does_not_run_are_found_wherever_they_are() {
    let js = "<< /S /JavaScript /JS (var a = 1;) >>";
    let after_a_web_link = format!("<< /S /URI /URI (https://example.org/) /Next {js} >>");
    let text = "/FT /Tx";
    for (place, doc) in [
        ("a document script", form(&format!("/Names << /JavaScript << /Names [(init) {js}] >> >>"), "", text, "")),
        ("the open action", form(&format!("/OpenAction {js}"), "", text, "")),
        ("a document action", form(&format!("/AA << /WS {js} >>"), "", text, "")),
        ("a page action", form("", &format!("/AA << /O {js} >>"), text, "")),
        ("a link", form("", "", text, &format!("/A {js}"))),
        ("a link's second action", form("", "", text, &format!("/A {after_a_web_link}"))),
        ("a field's format", form("", "", &format!("{text} /AA << /F {js} >>"), "")),
        ("a field's focus", form("", "", &format!("{text} /AA << /Fo {js} >>"), "")),
        ("a button", form("", "", &format!("/FT /Btn /Ff 65536 /A {js}"), "")),
    ] {
        assert!(has_unrun_scripts(&doc), "{place}");
    }

    let own = "/AA << /F << /S /JavaScript /JS (AFNumber_Format\\(2, 0, 0, 0, \"\", true\\);) >> /C << /S /JavaScript /JS (AFSimple_Calculate\\(\"SUM\", new Array \\(\"a\"\\)\\);) >> >>";
    for (what, doc) in [
        ("no scripts", form("", "", text, "/A << /S /URI /URI (https://example.org/) >>")),
        ("the standard calculations and formats", form("", "", &format!("{text} {own}"), "")),
        ("a print button", form("", "", "/FT /Btn /Ff 65536 /A << /S /JavaScript /JS (this.print\\({bUI: true}\\);) >>", "")),
    ] {
        assert!(!has_unrun_scripts(&doc), "{what}");
    }
}
