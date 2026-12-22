//! While a paragraph is typed in, a line under its box says when the text runs over other text of the page.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use halopdf_ui_egui::HaloPdfApp;

use crate::support::AppHarness as _;
use crate::support::fixtures::{pdf_of, stream};

const NOTE: &str = "This text runs over the text below or beside it.";
const LONG: &str = "Centred title with quite a few more words and then so many others that no row of this page can hold them all";

/// A page with a title close above a paragraph, open in Edit text with the title in the editor.
fn editing_title() -> Harness<'static, HaloPdfApp> {
    let content = "BT /F1 18 Tf 1 0 0 1 251.5 700 Tm (Centred title) Tj ET\n\
                   BT /F1 12 Tf 1 0 0 1 72 680 Tm (Body text right below the heading, that starts here and runs on) Tj ET\n\
                   BT /F1 12 Tf 1 0 0 1 72 665 Tm (for a second row of ordinary words, and for a little more than that.) Tj ET\n";
    let bytes = pdf_of(&[
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [4 0 R] /Count 1 /MediaBox [0 0 612 792] >>".to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Resources << /Font << /F1 3 0 R >> >> >>".to_vec(),
        stream("", content.as_bytes()),
    ]);
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::support::apps::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "doc.pdf", None, bytes).expect("fixture opens");
        app
    });
    crate::support::settle(&mut h);
    assert!(h.execute("edit.edit_text"));
    h.run_steps(2);
    let page = h.state().views[0].page_screen_rect(0).expect("on screen");
    let at = egui::pos2(page.left() + 300.0 / 612.0 * page.width(), page.top() + (792.0 - 706.0) / 792.0 * page.height());
    crate::support::input::click_at(&mut h, at, crate::support::input::Button::Primary);
    h.run_steps(3);
    assert_eq!(text(&h), "Centred title", "the title opens for typing");
    h
}

fn text(h: &Harness<'static, HaloPdfApp>) -> String {
    h.state().views[0].session.line_editor.as_ref().expect("the editor stays open").text.clone()
}

#[test]
fn text_that_runs_over_other_text_is_told_while_it_does() {
    let mut h = editing_title();
    assert!(h.query_by_label(NOTE).is_none(), "nothing was typed yet");
    let rest = LONG.strip_prefix("Centred title").unwrap();
    crate::support::input::type_text(&mut h, rest);
    h.run_steps(3);
    assert_eq!(text(&h), LONG);
    let note = h.get_by_label(NOTE).rect();
    let edited = h.get_by_label("Text editing line").rect();
    assert!(note.top() >= edited.bottom(), "the note {note:?} stands under the box {edited:?}");
    if let Ok(path) = std::env::var("HALOPDF_OVER_TEXT_SHOT") {
        h.render().unwrap().save(path).unwrap();
    }
    // Typing goes on with the note there, and it goes when the text fits again.
    for _ in 0..rest.len() - " with".len() {
        h.key_press(egui::Key::Backspace);
        h.run_steps(1);
    }
    h.run_steps(3);
    assert_eq!(text(&h), "Centred title with");
    assert!(h.query_by_label(NOTE).is_none(), "it fits again");
}
