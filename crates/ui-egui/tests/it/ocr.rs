//! Scan & OCR ▸ Recognize text in the real shell (egui_kittest): the dialog, the run and its
//! result.

use std::sync::Arc;

use crate::support::{AppHarness as _, need_models};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use halopdf_engine::ocr::{OcrPage, OcrSettings, PlacedWord};
use halopdf_engine::{AddedText, Edit, Session, export};
use halopdf_host::{InlineJobs, Picked, ScriptedFiles};
use halopdf_ui_egui::HaloPdfApp;

/// The app on a host whose jobs run at once and whose pickers answer from `files`.
fn app_on(files: Arc<ScriptedFiles>) -> HaloPdfApp {
    crate::support::test_app(crate::support::host_with(Arc::new(InlineJobs), files))
}

/// Sets a field of the open dialog as the user editing that control would.
fn set_field(h: &mut Harness<'_, HaloPdfApp>, field: &str, value: serde_json::Value) {
    let ctx = h.ctx.clone();
    // PLAN: assumed `OpenDialog::id` and `DialogHost::open_dialogs`/`set_json_field` as listed in the framework's `DialogHost`.
    let id = h.state().dialogs.open_dialogs().first().expect("the dialog is open").id;
    h.state_mut().dialogs.set_json_field(&ctx, id, field, value).unwrap();
    h.run_steps(2);
}

/// Presses OK of the open Recognize Text dialog.
fn confirm_recognize(h: &mut Harness<'_, HaloPdfApp>) {
    use halopdf_ui::patterns::form_dialogs::HostedParamDialog;
    let ctx = h.ctx.clone();
    // The dialog holds its OK: this files the answer for the app, which starts the run on its next pass and answers,
    // and the dialog closes with that answer. An OK that was not enabled would leave the dialog open.
    h.state_mut().dialogs.confirm::<HostedParamDialog>(&ctx);
    h.run_steps(3);
    assert!(h.state().dialogs.open_dialogs().is_empty(), "OK was enabled: the run started and the dialog closed");
    h.run_steps(3);
}

/// The text of the notice on screen.
fn notice(h: &Harness<'_, HaloPdfApp>) -> String {
    // PLAN: assumed `support::shown_notice(&Harness) -> Option<String>` (pdf-chrome-w9).
    crate::support::shown_notice(h).unwrap_or_default()
}

/// A one-page PDF that is only a picture of a sentence.
fn scan() -> Vec<u8> {
    let mut s = Session::new();
    let text = s.create_from_text("t", "Recognize these scanned words").unwrap();
    let id = s.open("text.pdf", None, text, None).unwrap();
    let png = export::Exporter::new(s.get(id).unwrap()).png(0, 150.0).unwrap();
    s.create_from_images(&[("scan.png".into(), png)]).unwrap().to_vec()
}

#[test]
fn recognize_text_dialog_adds_searchable_text() {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = app_on(Arc::new(ScriptedFiles::new()));
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "scan.pdf", None, scan()).unwrap();
            app
        }
    });
    h.run_steps(4);
    assert!(h.execute("ocr.recognize"));
    h.run_steps(2);
    h.get_by_label("Document language");
    h.get_by_label("Output");
    need_models();
    confirm_recognize(&mut h);
    h.run_steps(3);
    assert!(h.state().ocr_run.is_none(), "finished");
    let toast = notice(&h);
    assert!(toast.starts_with("Recognized ") && toast.contains("on 1 page"), "{toast}");
    let app = h.state();
    let id = app.active_ids().unwrap().1;
    assert_eq!(app.session.get(id).unwrap().can_undo(), Some("Recognize text"));
}

#[test]
fn recognize_text_in_multiple_files_writes_searchable_copies() {
    need_models();
    let dir = std::env::temp_dir().join(format!("halopdf-ocr-ui-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // The folder pick is answered by the script; the copies are written through the host's files.
    let files = Arc::new(ScriptedFiles::answering([Picked::Paths(vec![dir.clone()])]));
    let service = files.clone();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = app_on(service);
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app
        }
    });
    h.run_steps(2);
    let ctx_h = h.ctx.clone();
    h.state_mut().use_files(&ctx_h, halopdf_ui_egui::FilePurpose::Ocr, vec![("one.pdf".into(), scan()), ("two.pdf".into(), scan())]);
    h.run_steps(4);
    assert!(h.state().ocr_batch.is_none(), "finished");
    let toast = notice(&h);
    assert!(toast.starts_with("Recognized ") && toast.ends_with("in 2 files"), "{toast}");
    for name in ["one.pdf", "two.pdf"] {
        let bytes = files.file(&dir.join(name)).expect("the copy was written");
        assert!(bytes.len() > scan().len(), "an incremental update was appended");
    }
}

/// #1028: "Also recognize pages that already have text" reads a picture on a page that has its own
/// text, without adding that text a second time.
#[test]
fn recognize_text_can_read_pictures_on_pages_with_text() {
    let hybrid = {
        let mut s = Session::new();
        let id = s.open("scan.pdf", None, std::sync::Arc::new(scan()), None).unwrap();
        let (w, h) = {
            let p = &s.get(id).unwrap().info.pages[0];
            (p.width as f64, p.height as f64)
        };
        let note =
            AddedText { rect: [w * 0.1, h * 0.75, w * 0.9, h * 0.85], text: "Invoice reference 4711".into(), size: 18.0, ..Default::default() };
        s.apply(id, Edit::AddText { page: 0, text: note }).unwrap();
        s.save_bytes(id).unwrap().to_vec()
    };
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = app_on(Arc::new(ScriptedFiles::new()));
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "hybrid.pdf", None, hybrid).unwrap();
            app
        }
    });
    h.run_steps(4);
    assert!(h.execute("ocr.recognize"));
    h.run_steps(2);
    assert!(h.state().ocr_draft.settings().skip_text_pages, "pages with text are skipped by default");
    // The draft takes the dialog's values when it is confirmed.
    set_field(&mut h, "skip_text_pages", serde_json::json!(false));
    need_models();
    confirm_recognize(&mut h);
    h.run_steps(3);
    assert!(!h.state().ocr_draft.settings().skip_text_pages, "the confirmed choice reached the draft");
    assert!(h.state().ocr_run.is_none(), "finished");
    let toast = notice(&h);
    assert!(toast.starts_with("Recognized ") && toast.ends_with("on 1 page"), "{toast}");
    let app = h.state();
    let id = app.active_ids().unwrap().1;
    let doc = app.session.get(id).unwrap();
    assert_eq!(doc.can_undo(), Some("Recognize text"));
    let mut r = halopdf_render::PageRenderer::new(doc.bytes.clone(), Default::default());
    let text = r.render(halopdf_render::RenderRequest { page: 0, kind: halopdf_render::RequestKind::Text, scale: 1.0, ..Default::default() });
    let text = text.text.unwrap().plain_text().to_lowercase();
    assert_eq!((text.matches("invoice").count(), text.matches("scanned").count()), (1, 1), "{text}");
}

/// Edit text & images on a scanned page: an OCR word (invisible text over the scan) opens for
/// editing on a click, stays open when the pointer leaves it, and its editor hides the scanned
/// word instead of showing it through.
#[test]
fn an_ocr_word_opens_for_editing_and_stays_open() {
    use halopdf_engine::ocr::PlacedWord;
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::support::apps::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "scan.pdf", None, scan()).unwrap();
            let id = app.views[0].id;
            let ph = app.session.get(id).unwrap().info.pages[0].height as f64;
            let words = vec![PlacedWord {
                text: "Recognize".into(),
                origin: [72.0, ph - 100.0],
                across: [80.0, 0.0],
                up: [0.0, 14.0],
                confidence: None,
                source: "ocrs".into(),
            }];
            app.session.apply(id, Edit::AddOcrText { page: 0, words }).unwrap();
            app.set_option(&egui::Context::default(), "zoom", "100").unwrap();
            assert!(app.execute(&egui::Context::default(), "edit.edit_text"));
            app
        }
    });
    crate::support::settle(&mut h);
    let (r, k) = {
        let app = h.state();
        let d = app.session.get(app.views[0].id).unwrap();
        assert!(d.text_blocks(0).first().is_some_and(|b| b.invisible));
        let r = app.views[0].page_screen_rect(0).unwrap();
        (r, r.width() / d.info.pages[0].width)
    };
    // The word, 100 pt from the top of the page.
    let p = r.min + egui::vec2(100.0, 93.0) * k;
    h.hover_at(p);
    h.run_steps(2);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
    }
    h.run_steps(4);
    let opened = |h: &Harness<'_, HaloPdfApp>| h.state().views[0].session.line_editor.as_ref().map(|e| e.text.clone());
    assert_eq!(opened(&h).as_deref(), Some("Recognize"));
    assert!(h.state().views[0].session.image_selection.is_none(), "the scan under the word isn't selected");
    h.hover_at(r.min + egui::vec2(300.0, 400.0) * k);
    h.run_steps(4);
    assert_eq!(opened(&h).as_deref(), Some("Recognize"), "moving the pointer away keeps the word open");
}

fn edit_harness(pdf: Vec<u8>) -> Harness<'static, HaloPdfApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = app_on(Arc::new(ScriptedFiles::new()));
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "doc.pdf", None, pdf).unwrap();
            app
        }
    });
    h.run_steps(4);
    h
}

/// Like Acrobat's "Converting scanned page to Editable Text and Images": turning Edit on for a
/// scanned page recognizes its words first (one undoable "Recognize text" step), once. Undoing it
/// is not undone again by the next frame.
#[test]
fn editing_a_scanned_page_recognizes_its_text_first_and_only_once() {
    need_models();
    let mut h = edit_harness(scan());
    let id = h.state().active_ids().unwrap().1;
    assert_eq!(h.state().session.get(id).unwrap().can_undo(), None, "nothing is recognized before Edit");
    assert!(h.execute("edit.edit_text"));
    h.run_steps(4);
    assert!(h.state().ocr_run.is_none(), "finished");
    assert_eq!(h.state().session.get(id).unwrap().can_undo(), Some("Recognize text"));
    // Undo takes the text layer away and Edit does not put it back.
    let ctx = h.ctx.clone();
    h.state_mut().undo(&ctx);
    h.run_steps(4);
    assert_eq!(h.state().session.get(id).unwrap().can_undo(), None);
    h.run_steps(4);
    assert_eq!(h.state().session.get(id).unwrap().can_undo(), None, "recognized only once per page");
}

/// A picture of a sentence that lies on its side: its text asks to be turned upright first. Turned, the page is read again
/// and the text that was clicked opens, whichever way it lay and however well it was read before.
#[test]
fn a_scan_on_its_side_is_read_again_once_turned_and_its_text_opens() {
    need_models();
    for (lies, button) in [(1, "Rotate page left"), (3, "Rotate page right")] {
        let upright = {
            let mut s = Session::new();
            let text = s.create_from_text("t", "Recognize these scanned words").unwrap();
            let id = s.open("text.pdf", None, text, None).unwrap();
            export::Exporter::new(s.get(id).unwrap()).png(0, 150.0).unwrap()
        };
        let mut picture = image::load_from_memory(&upright).unwrap().to_rgba8();
        for _ in 0..lies {
            picture = image::imageops::rotate90(&picture);
        }
        let png = export::encode_png(picture.width(), picture.height(), &picture).unwrap();
        let mut h = edit_harness(Session::new().create_from_images(&[("scan.png".into(), png)]).unwrap().to_vec());
        assert!(h.execute("edit.edit_text"));
        h.run_steps(4);
        let at = {
            let app = h.state();
            let doc = app.session.get(app.active_ids().unwrap().1).unwrap();
            let blocks = doc.text_blocks(0);
            let block = blocks.iter().max_by_key(|b| b.text.chars().count()).expect("something is read");
            let [x, y] =
                doc.info.pages[0].user_to_view(((block.rect[0] + block.rect[2]) / 2.0) as f32, ((block.rect[1] + block.rect[3]) / 2.0) as f32);
            let page = app.views[0].page_screen_rect(0).unwrap();
            egui::pos2(page.left() + x / doc.info.pages[0].width * page.width(), page.top() + y / doc.info.pages[0].height * page.height())
        };
        h.hover_at(at);
        h.run_steps(2);
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
            h.run_steps(2);
        }
        h.get_by_label("Turn the page upright first, then edit its text.");
        assert!(h.state().views[0].session.line_editor.is_none());
        // Under the text or over it, the buttons are in view.
        assert!(h.get_by_label(button).rect().bottom() < 870.0, "{:?}", h.get_by_label(button).rect());
        h.get_by_label(button).click();
        h.run_steps(12);
        let open = h.state().views[0].session.line_editor.as_ref().map(|ed| ed.text.clone());
        let read: Vec<String> = h.state().session.docs()[0].text_blocks(0).iter().map(|b| b.text.clone()).collect();
        assert_eq!(open.as_deref(), Some("Recognize these scanned words"), "{button}: {read:?}");
    }
}

/// The Edit tab (its tool panel) turns Edit on without picking Edit text & images, and Acrobat's
/// conversion happens there too.
#[test]
fn the_edit_panel_recognizes_a_scanned_page_too() {
    need_models();
    let mut h = edit_harness(scan());
    let id = h.state().active_ids().unwrap().1;
    assert_eq!(h.state().session.get(id).unwrap().can_undo(), None);
    h.set_option("tool", "edit").unwrap();
    h.run_steps(4);
    assert!(h.state().ocr_run.is_none(), "finished");
    assert_eq!(h.state().session.get(id).unwrap().can_undo(), Some("Recognize text"));
}

/// A scan with only a comment (a text box) over it is still a scan: Edit reads the picture. The
/// comment's own words are not read into the layer, and it counts as no page text.
#[test]
fn editing_a_scan_with_a_comment_over_it_recognizes_the_picture() {
    need_models();
    let with_comment = {
        let mut s = Session::new();
        let id = s.open("scan.pdf", None, std::sync::Arc::new(scan()), None).unwrap();
        let (w, h) = {
            let p = &s.get(id).unwrap().info.pages[0];
            (p.width as f64, p.height as f64)
        };
        let shape = halopdf_engine::Shape::TextBox { rect: [w * 0.1, h * 0.75, w * 0.9, h * 0.85], font_size: 18.0 };
        let style = halopdf_engine::Style::default_for(&shape);
        let note = halopdf_engine::NewAnnotation { page: 0, shape, style, contents: "Invoice reference 4711".into(), author: "Test".into() };
        s.apply(id, Edit::AddAnnotation(note)).unwrap();
        s.save_bytes(id).unwrap().to_vec()
    };
    let mut h = edit_harness(with_comment);
    let id = h.state().active_ids().unwrap().1;
    assert!(h.execute("edit.edit_text"));
    h.run_steps(4);
    assert_eq!(h.state().session.get(id).unwrap().can_undo(), Some("Recognize text"));
}

/// A born-digital page with a full-page background picture and real text (a flyer, a slide
/// export) must not change just because Edit is turned on (maintainer review of #1609).
#[test]
fn editing_a_page_with_text_over_a_background_picture_changes_nothing() {
    let hybrid = {
        let mut s = Session::new();
        let id = s.open("scan.pdf", None, std::sync::Arc::new(scan()), None).unwrap();
        let (w, h) = {
            let p = &s.get(id).unwrap().info.pages[0];
            (p.width as f64, p.height as f64)
        };
        let note =
            AddedText { rect: [w * 0.1, h * 0.75, w * 0.9, h * 0.85], text: "Invoice reference 4711".into(), size: 18.0, ..Default::default() };
        s.apply(id, Edit::AddText { page: 0, text: note }).unwrap();
        s.save_bytes(id).unwrap().to_vec()
    };
    let mut h = edit_harness(hybrid);
    let id = h.state().active_ids().unwrap().1;
    assert!(h.execute("edit.edit_text"));
    h.run_steps(6);
    assert!(h.state().ocr_run.is_none());
    assert_eq!(h.state().session.get(id).unwrap().can_undo(), None, "nothing was recognized or marked modified");
    assert!(!h.state().session.get(id).unwrap().dirty, "the file is not marked modified");
    // And Edit says nothing about recognizing: no progress, no "0 words ... already had text".
    let toast = notice(&h);
    assert!(!toast.contains("ecogniz") && !toast.contains("already had text"), "{toast:?}");
}

/// A page that is not a scan when Edit looks at it is looked at again after the document changes:
/// adding a picture of text that covers it turns it into a scan, and Edit then reads it (and does
/// so once).
#[test]
fn a_page_that_becomes_a_scan_while_edit_is_on_is_recognized() {
    need_models();
    let png = {
        let mut s = Session::new();
        let text = s.create_from_text("t", "Recognize these scanned words").unwrap();
        let id = s.open("text.pdf", None, text, None).unwrap();
        export::Exporter::new(s.get(id).unwrap()).png(0, 150.0).unwrap()
    };
    let blank = Session::new().create_blank(595.0, 842.0, 1).unwrap().to_vec();
    let mut h = edit_harness(blank);
    let id = h.state().active_ids().unwrap().1;
    assert!(h.execute("edit.edit_text"));
    h.run_steps(4);
    assert_eq!(h.state().session.get(id).unwrap().can_undo(), None, "a blank page is no scan: nothing happened");
    // The same page, now with a picture of text over all of it.
    h.state_mut()
        .session
        .apply(id, Edit::AddImage { page: 0, rect: Some([0.0, 0.0, 595.0, 842.0]), name: "scan.png".into(), bytes: std::sync::Arc::new(png) })
        .unwrap();
    h.run_steps(6);
    assert!(h.state().ocr_run.is_none(), "finished");
    assert_eq!(h.state().session.get(id).unwrap().can_undo(), Some("Recognize text"));
}

/// Edit changes the document only while the user is editing: not in Read mode (which leaves the Edit
/// tool picked), and not beneath a dialog. The page is recognized once those are gone.
#[test]
fn edit_recognizes_a_scan_only_outside_read_mode_and_beneath_no_dialog() {
    need_models();
    let mut h = edit_harness(scan());
    let id = h.state().active_ids().unwrap().1;
    let undo = |h: &Harness<'static, HaloPdfApp>| -> Option<String> { h.state().session.get(id).unwrap().can_undo().map(String::from) };
    // Read mode with the Edit tool still picked.
    assert!(h.execute("edit.edit_text"));
    h.set_option("mode", "read").unwrap();
    h.run_steps(5);
    assert_eq!(undo(&h), None, "not in Read mode");
    // A dialog over the window.
    h.set_option("mode", "edit").unwrap();
    assert!(h.execute("tools.document_js"));
    h.run_steps(5);
    assert_eq!(undo(&h), None, "not beneath a dialog");
    // Both gone: it is read now.
    h.key_press(egui::Key::Escape);
    h.run_steps(5);
    assert_eq!(undo(&h).as_deref(), Some("Recognize text"));
}

/// A placed word the review can hold (its box sits where a real one would).
fn placed(text: &str, confidence: f32) -> PlacedWord {
    PlacedWord { text: text.into(), origin: [40.0, 40.0], across: [50.0, 0.0], up: [0.0, 12.0], confidence: Some(confidence), source: "ocrs".into() }
}

/// The OCR Verify screen (Scan & OCR ▸ Correct recognized text) in the real shell: every
/// control is live, the keyboard walks the uncertain words, the inspector removes and restores
/// through clicks, and Accept applies the review as one undoable step. The recognition is
/// loaded directly, so this runs without the OCR models.
#[test]
fn ocr_verify_screen_controls_keyboard_and_accept() {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::support::apps::new_app();
            app.open_bytes(&egui::Context::default(), "scan.pdf", None, scan()).unwrap();
            app
        }
    });
    h.run_steps(4);
    assert!(h.execute("ocr.correct"));
    h.run_steps(3);
    // The screen's controls are all present (no dead controls).
    h.get_by_label("Run OCR");
    h.get_by_label("Reject");
    h.get_by_label("Next uncertain");
    h.get_by_label("Previous uncertain");
    h.get_by_label("Page verified");
    h.get_by_label("Exit");
    use halopdf_ui_egui::Phase;
    assert_eq!(h.state().ocr_verify.phase, Phase::Idle);
    // The guards hold in the real UI: Reject outside ReviewReady is ignored, not acted on.
    h.get_by_label("Reject").click();
    h.run_steps(2);
    assert_eq!(h.state().ocr_verify.phase, Phase::Idle);
    // A recognition result, as the worker would deliver it.
    {
        let app = h.state_mut();
        let id = app.active_ids().unwrap().1;
        let job = app.session.ocr_job(id, &[0], OcrSettings::default()).unwrap();
        let page = OcrPage {
            stacked: false,
            already_on_page: 0,
            page: 0,
            words: vec![placed("Helo", 40.0), placed("wrold", 95.0)],
            skipped: None,
            notes: Vec::new(),
        };
        app.ocr_verify.load(id, job.guard.clone(), vec![page]);
    }
    h.run_steps(3);
    assert_eq!(h.state().ocr_verify.phase, Phase::ReviewReady);
    // F8 walks to the Low-band word; the inspector shows it.
    h.key_press(egui::Key::F8);
    h.run_steps(2);
    assert_eq!(h.state().ocr_verify.selected, Some((0, 0)));
    h.get_by_label("Remove").click();
    h.run_steps(2);
    assert!(h.state().ocr_verify.is_removed((0, 0)), "Remove strikes the word out");
    h.get_by_label("Restore").click();
    h.run_steps(2);
    assert!(!h.state().ocr_verify.is_removed((0, 0)), "Restore brings it back");
    // Ctrl+T marks the page reviewed (the checkbox flips).
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::T);
    h.run_steps(2);
    assert!(h.state().ocr_verify.review.verified_pages.contains(&0), "Ctrl+T marks the page verified");
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::T);
    h.run_steps(2);
    assert!(!h.state().ocr_verify.review.verified_pages.contains(&0));
    // Accept applies the whole review as ONE undoable step on the open document.
    h.get_by_label("Accept").click();
    h.run_steps(3);
    assert_eq!(h.state().ocr_verify.phase, Phase::Idle, "a successful accept ends the review");
    let app = h.state();
    let id = app.active_ids().unwrap().1;
    assert_eq!(app.session.get(id).unwrap().can_undo(), Some("Recognize text"));
    let toast = notice(&h);
    assert!(toast.contains("one undoable step"), "{toast}");
}

/// F8 with nothing to review is a no-op: the walk never invents a selection. The recognition is
/// loaded directly (no models needed).
#[test]
fn ocr_verify_screen_empty_walk() {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::support::apps::new_app();
            app.open_bytes(&egui::Context::default(), "scan.pdf", None, scan()).unwrap();
            app
        }
    });
    h.run_steps(4);
    assert!(h.execute("ocr.correct"));
    h.run_steps(3);
    {
        let app = h.state_mut();
        let id = app.active_ids().unwrap().1;
        let job = app.session.ocr_job(id, &[0], OcrSettings::default()).unwrap();
        let page = OcrPage { stacked: false, already_on_page: 0, page: 0, words: vec![placed("Fine", 95.0)], skipped: None, notes: Vec::new() };
        app.ocr_verify.load(id, job.guard.clone(), vec![page]);
    }
    h.run_steps(3);
    // Nothing asks for review: F8 selects nothing instead of wrapping into an error.
    h.key_press(egui::Key::F8);
    h.run_steps(2);
    assert_eq!(h.state().ocr_verify.selected, None);
}

/// The languages the built-in engine reads are offered by their names in the interface's language.
#[test]
fn the_document_languages_are_named_in_chinese() {
    let name = "the_document_languages_are_named_in_chinese";
    if crate::support::skip_without_catalogs(name) || crate::support::skip_without_glyphs(name, "zh-hans", "") {
        return;
    }
    let mut h = edit_harness(scan());
    h.set_option("language", "zh-hans").unwrap();
    h.run_steps(2);
    assert!(h.execute("ocr.recognize"));
    h.run_steps(3);
    let chosen = h.query_all_by(|n| n.role() == egui::accesskit::Role::ComboBox && n.value().as_deref() == Some("英语")).next();
    chosen.expect("English is the language to begin with").click();
    h.run_steps(3);
    for language in ["英语", "中文", "日语"] {
        assert!(h.query_all_by_label(language).next().is_some(), "{language}");
    }
}
