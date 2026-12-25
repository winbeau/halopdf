//! Redact a PDF in the real shell (egui_kittest): the Redact tool, Redact pages, the apply
//! confirmation and Clear all.

use crate::support::AppHarness as _;
use crate::support::fixtures::{pdf_of, stream};
use std::sync::Arc;

use egui::Pos2;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use halopdf_host::{Picked, ScriptedFiles};
use halopdf_ui_egui::{HaloPdfApp, SaveTarget};

fn harness() -> Harness<'static, HaloPdfApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::support::apps::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "form.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
            app.set_option(&egui::Context::default(), "zoom", "150").unwrap();
            app
        }
    });
    crate::support::settle(&mut h);
    h
}

/// The app with the file at `path` open, whose file pickers answer from `files`: a Save writes into
/// `files` (read back with `files.file(..)`), not to disk.
fn harness_on_file(path: String, files: Arc<ScriptedFiles>) -> Harness<'static, HaloPdfApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::support::apps::app_with_files(files);
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_path(&path);
            app
        }
    });
    // Opening the file runs on a worker. There is nothing to render until the document attaches.
    crate::support::wait_until(&mut h, "the file to open before redaction", |app| app.active.is_some());
    crate::support::settle(&mut h);
    h
}

/// Answers the next pick with `path`.
fn pick(files: &ScriptedFiles, path: &std::path::Path) {
    files.queue(Picked::Paths(vec![path.to_owned()]));
}

/// The text of the newest notice card the main window shows.
fn latest_notice(h: &Harness<'static, HaloPdfApp>) -> String {
    crate::support::shown_notice(h).unwrap_or_default()
}

fn at(h: &Harness<'static, HaloPdfApp>, x: f32, y: f32) -> Pos2 {
    let r = h.state().views[0].page_screen_rect(0).expect("on screen");
    let k = r.width() / 300.0;
    r.min + egui::vec2(x * k, y * k)
}

fn marks(h: &Harness<'static, HaloPdfApp>) -> usize {
    let s = h.state();
    s.session.get(s.views[0].id).unwrap().redaction_marks()
}

#[test]
fn marking_applying_and_clearing() {
    let mut h = harness();
    let page = h.state().views[0].page_screen_rect(0);
    assert!(h.execute("redact.mark"));
    h.run_steps(2);
    assert_eq!(h.state().views[0].page_screen_rect(0), page, "the tool in hand leaves the page where it was");
    assert!(h.query_by_label("Redact a PDF").is_none(), "its panel stays closed");
    assert!(h.execute("redact.mark"));
    h.run_steps(2);
    assert!(h.query_all_by_label("Redact a PDF").count() >= 1, "asked for again, the panel shows");
    // Draw a box in an empty part of the page.
    let (a, b) = (at(&h, 40.0, 280.0), at(&h, 200.0, 320.0));
    h.hover_at(a);
    h.run_steps(1);
    h.drag_at(a);
    h.run_steps(1);
    for k in 1..=4 {
        h.hover_at(a + (b - a) * (k as f32 / 4.0));
        h.run_steps(1);
    }
    h.drop_at(b);
    h.run_steps(4);
    assert_eq!(marks(&h), 1);
    // Redact pages ▸ current page.
    h.execute("redact.pages");
    h.run_steps(2);
    h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Mark Page Range");
    h.get_by_label("Mark").click();
    h.run_steps(3);
    assert_eq!(marks(&h), 2);
    // Clear all, then undo it.
    h.get_by_label("Clear all").click();
    h.run_steps(3);
    assert_eq!(marks(&h), 0);
    h.execute("edit.undo");
    h.run_steps(3);
    assert_eq!(marks(&h), 2);
    // Redact all asks first; Apply removes the marks (and the page's fields under them).
    h.get_by_label("Redact all").click();
    h.run_steps(3);
    h.get_by_label("Apply");
    crate::support::press_apply(&mut h);
    h.run_steps(4);
    let s = h.state();
    let doc = s.session.get(s.views[0].id).unwrap();
    assert_eq!((doc.redaction_marks(), doc.can_undo()), (0, Some("Apply redactions")));
    assert!(doc.form.is_empty(), "the whole page was redacted, fields included");
}

/// A 300 × 200 page with a highlight, a reply to it far away, a link, a picture in a format that can't be cleared in
/// part, a broad line and a text field for each of `fields`, the first of them beside the highlight and the others in
/// a row at the top. `marks` are the rectangles of its redaction marks.
fn busy_page(fields: &[&str], marks: &[[u32; 4]]) -> Vec<u8> {
    let page_content = stream("", b"q 100 0 0 60 100 120 cm /Im Do Q 12 w 20 60 m 280 60 l S");
    let picture =
        stream("/Type /XObject /Subtype /Image /Width 8 /Height 8 /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /JPXDecode", b"\0\0\0\x0CjP  ");
    marked_page(page_content, picture, fields, marks)
}

fn marked_page(content: Vec<u8>, picture: Vec<u8>, fields: &[&str], marks: &[[u32; 4]]) -> Vec<u8> {
    let mut annotations: Vec<Vec<u8>> = vec![
        b"<< /Type /Annot /Subtype /Highlight /Rect [20 20 80 30] /QuadPoints [20 30 80 30 20 20 80 20] /Contents (too high) >>".to_vec(),
        b"<< /Type /Annot /Subtype /Text /Rect [270 180 290 200] /IRT 6 0 R /Contents (agreed) >>".to_vec(),
        b"<< /Type /Annot /Subtype /Link /Rect [30 20 60 30] /A << /S /URI /URI (https://example.org) >> >>".to_vec(),
    ];
    let first_field = 6 + annotations.len();
    for (i, name) in fields.iter().enumerate() {
        let rect = if i == 0 { "60 20 120 32".to_string() } else { format!("{} 185 {} 195", 10 * i, 10 * i + 8) };
        annotations.push(format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T ({name}) /V (Lee) /Rect [{rect}] >>").into_bytes());
    }
    for [x0, y0, x1, y1] in marks {
        annotations.push(
            format!("<< /Type /Annot /Subtype /Redact /Rect [{x0} {y0} {x1} {y1}] /QuadPoints [{x0} {y1} {x1} {y1} {x0} {y0} {x1} {y0}] >>")
                .into_bytes(),
        );
    }
    let refs = |range: std::ops::Range<usize>| range.map(|n| format!("{n} 0 R")).collect::<Vec<_>>().join(" ");
    let (all, fields) = (refs(6..6 + annotations.len()), refs(first_field..first_field + fields.len()));
    let mut objs = vec![
        format!("<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [{fields}] >> >>").into_bytes(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 200] >>".to_vec(),
        format!("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /XObject << /Im 5 0 R >> >> /Annots [{all}] >>").into_bytes(),
        content,
        picture,
    ];
    objs.append(&mut annotations);
    pdf_of(&objs)
}

fn harness_on(bytes: Vec<u8>) -> Harness<'static, HaloPdfApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::support::apps::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "busy.pdf", None, bytes).unwrap();
        app
    });
    crate::support::settle(&mut h);
    h
}

const LEAD: &str = "More than the marks cover is removed:";
const SAVE_AFTERWARDS: &str = "Save the document afterwards: saving rewrites the whole file so no trace of the removed content stays in it.";

/// The texts of the open prompt that name something the marks take beyond what they cover, in order.
fn told_losses(h: &Harness<'static, HaloPdfApp>) -> Vec<String> {
    let mut lines: Vec<(f32, String)> = h
        .query_all_by(|n| n.role() == Role::Label && n.value().is_some_and(|v| v == LEAD || v.starts_with("• ")))
        .map(|n| (n.rect().min.y, n.value().unwrap_or_default()))
        .collect();
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    lines.into_iter().map(|(_, text)| text).collect()
}

/// Applying a mark takes a comment, a link, a form field and some pictures and drawings with it although it only
/// touches them: the prompt says which and how many before anything goes, and Cancel leaves everything as it was.
#[test]
fn the_apply_prompt_tells_what_goes_beyond_the_marks() {
    // Over a corner of the highlight, the link and the first field; the middle of the line; a corner of the picture.
    let marked = busy_page(&["applicant", "date"], &[[50, 22, 70, 28], [140, 50, 160, 62], [90, 110, 120, 140]]);
    let mut h = harness_on(marked);
    let id = h.state().views[0].id;
    let before = h.state().session.get(id).unwrap().bytes.clone();
    assert_eq!(marks(&h), 3);
    assert!(h.execute("redact.apply"));
    h.run_steps(3);
    let expected = [
        LEAD,
        "• 2 comments, counting the replies to them",
        "• 1 link",
        "• 1 form field, with its value, on every page: applicant",
        "• 1 whole picture, because it can't be cut",
        "• 1 drawing that loses something beside the marks",
    ];
    assert_eq!(told_losses(&h), expected);
    // Between the question and what to do afterwards.
    let question = "You are about to apply 3 redaction marks. Text, images and drawings under the marks, and comments and form fields that overlap them, are removed permanently.";
    let (question, lead) = (h.get_by_label(question).rect(), h.get_by_label(LEAD).rect());
    let (last, afterwards) = (h.get_by_label(expected[5]).rect(), h.get_by_label(SAVE_AFTERWARDS).rect());
    assert!(question.max.y <= lead.min.y && last.max.y <= afterwards.min.y, "{question:?} {lead:?} {last:?} {afterwards:?}");

    h.get_by_label("Cancel").click();
    h.run_steps(4);
    assert!(h.query_by_label("Apply").is_none(), "Cancel closes the prompt");
    let s = h.state();
    let doc = s.session.get(id).unwrap();
    assert_eq!((doc.redaction_marks(), doc.form.len(), doc.can_undo(), doc.dirty), (3, 2, None, false));
    assert!(Arc::ptr_eq(&doc.bytes, &before), "the document is the one that was opened");
}

/// A form can lose any number of fields: the prompt names five and counts the rest, and a name keeps to its line
/// whatever the file put into it.
#[test]
fn the_apply_prompt_names_five_fields_and_counts_the_rest() {
    let long = "a".repeat(200);
    let names = ["applicant", "first\\nsecond", &long, "date", "city", "phone", "country"];
    let mut h = harness_on(busy_page(&names, &[[0, 15, 290, 199]]));
    assert!(h.execute("redact.apply"));
    h.run_steps(3);
    let told = told_losses(&h);
    let fields = told.iter().find(|line| line.contains("form field")).expect("the fields are told");
    let start = "• 7 form fields, with their values, on every page: applicant, first second, aaa";
    assert!(fields.starts_with(start) && fields.ends_with("aaa, date, city and 2 more"), "{fields}");
    assert!(fields.contains('…') && fields.chars().count() < 200, "a long name is shortened: {fields}");
}

/// Marks that take nothing but what they cover are asked about as before.
#[test]
fn the_apply_prompt_without_losses_reads_as_before() {
    let mut h = harness_on(busy_page(&["applicant"], &[[10, 100, 40, 140]]));
    assert!(h.execute("redact.apply"));
    h.run_steps(3);
    h.get_by_label("You are about to apply 1 redaction mark. Text, images and drawings under the marks, and comments and form fields that overlap them, are removed permanently.");
    h.get_by_label(SAVE_AFTERWARDS);
    assert_eq!(told_losses(&h), Vec::<String>::new());
    crate::support::press_apply(&mut h);
    h.run_steps(4);
    assert_eq!(marks(&h), 0);
}

/// Where the marks can't be applied, the reason is told at once, as applying them tells it, and nothing is asked.
#[test]
fn marks_that_cannot_be_applied_are_refused_before_the_prompt() {
    let broken = stream("/Filter /FlateDecode", b"this is not deflated data");
    let mut h = harness_on(marked_page(broken, stream("", b""), &["applicant"], &[[10, 100, 40, 140]]));
    let id = h.state().views[0].id;
    let reason = h.state().session.redaction_losses(id).expect_err("the page can't be read").to_string();
    assert!(h.execute("redact.apply"));
    h.run_steps(3);
    assert!(h.query_by_label("Apply").is_none(), "there is nothing to ask");
    let told = latest_notice(&h);
    assert_eq!(told, format!("Apply redactions failed: {reason}"));
    let ctx_h = h.ctx.clone();
    assert!(!h.state_mut().apply_edit(&ctx_h, halopdf_engine::Edit::ApplyRedactions { pages: None }));
    h.run_steps(3);
    assert_eq!(latest_notice(&h), told, "applying them says the same");
}

/// After Apply redactions, Save asks where instead of writing over the opened file, as Acrobat
/// shows Save As with `_Redacted` appended to the name. Once that copy is written, Save writes
/// it in place again.
#[test]
fn saving_after_applying_redactions_asks_where() {
    let dir = std::env::temp_dir().join(format!("halopdf-redacted-save-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let original = dir.join("contract.pdf");
    let source = include_bytes!("../data/form.pdf").to_vec();
    std::fs::write(&original, &source).unwrap();
    let path = original.to_string_lossy().into_owned();
    let files = Arc::new(ScriptedFiles::new());
    let mut h = harness_on_file(path, files.clone());
    h.execute("redact.pages");
    h.run_steps(2);
    h.get_by_label("Mark").click();
    h.run_steps(3);
    assert_eq!(marks(&h), 1);
    assert!(h.execute("redact.apply"));
    h.run_steps(2);
    crate::support::press_apply(&mut h);
    h.run_steps(4);
    assert_eq!(marks(&h), 0);
    assert_eq!(h.state().views[0].redactions_applied, 1);
    let copy = dir.join("contract_Redacted.pdf");
    pick(&files, &copy);
    let ctx_h = h.ctx.clone();
    assert!(!h.state_mut().save_active(&ctx_h, SaveTarget::InPlace), "Save asks where first");
    h.run_steps(3);
    assert_eq!(std::fs::read(&original).unwrap(), source, "the opened file is left as it was");
    assert!(files.file(&copy).is_some(), "the redacted copy is written where the user chose");
    let s = h.state();
    assert_eq!(s.session.get(s.views[0].id).unwrap().name, "contract_Redacted.pdf");
    assert_eq!(s.views[0].redactions_applied, 0);
    let ctx_h = h.ctx.clone();
    assert!(h.state_mut().save_active(&ctx_h, SaveTarget::InPlace), "the next Save writes the copy in place");
    let _ = std::fs::remove_dir_all(&dir);
}

/// In Chinese the copy is offered as `_已涂黑`, and is known by that name as `_Redacted` is: undoing the saved redactions
/// offers the document's own name, not the redacted copy's, and in English the copy keeps its one suffix.
#[test]
fn a_redacted_copy_is_named_in_the_language_of_the_interface() {
    if crate::support::skip_without_catalogs("a_redacted_copy_is_named_in_the_language_of_the_interface") {
        return;
    }
    let dir = std::env::temp_dir().join(format!("halopdf-redacted-named-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let original = dir.join("合同.pdf");
    std::fs::write(&original, include_bytes!("../data/form.pdf")).unwrap();
    let files = Arc::new(ScriptedFiles::new());
    let mut h = harness_on_file(original.to_string_lossy().into_owned(), files.clone());
    // Applies marks on the page, and saves to `to`; the name Save offers.
    let offered = |h: &mut Harness<'static, HaloPdfApp>, to: &std::path::Path| {
        pick(&files, to);
        let ctx = h.ctx.clone();
        assert!(!h.state_mut().save_active(&ctx, SaveTarget::InPlace), "Save asks where");
        h.run_steps(3);
        files.requests().last().and_then(|request| request.file_name.clone()).expect("a name is offered")
    };
    let apply = |h: &mut Harness<'static, HaloPdfApp>| {
        h.execute("redact.pages");
        h.run_steps(2);
        h.get_by_label("Mark").click();
        h.run_steps(3);
        assert!(h.execute("redact.apply"));
        h.run_steps(2);
        crate::support::press_apply(h);
        h.run_steps(4);
    };
    apply(&mut h);
    h.set_option("language", "zh-Hans").unwrap();
    h.run_steps(2);
    let copy = dir.join("合同_已涂黑.pdf");
    assert_eq!(offered(&mut h, &copy), "合同_已涂黑.pdf");
    h.execute("edit.undo");
    h.run_steps(3);
    assert_eq!(offered(&mut h, &dir.join("合同（还原）.pdf")), "合同.pdf", "the restored text isn't offered the redacted copy's name");
    h.execute("edit.redo");
    h.run_steps(3);
    assert_eq!(offered(&mut h, &copy), "合同（还原）_已涂黑.pdf");
    h.set_option("language", "en").unwrap();
    h.run_steps(2);
    apply(&mut h);
    assert_eq!(offered(&mut h, &copy), "合同_已涂黑.pdf", "the copy keeps its one suffix in English");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Undo past an Apply redactions that is already saved in the `_Redacted` copy makes Save ask
/// where, so the restored content is not written over the copy. Redo makes Save write in place.
#[test]
fn undoing_saved_redactions_does_not_save_over_the_redacted_copy() {
    let dir = std::env::temp_dir().join(format!("halopdf-redacted-saved-undo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let original = dir.join("contract.pdf");
    std::fs::write(&original, include_bytes!("../data/form.pdf")).unwrap();
    let path = original.to_string_lossy().into_owned();
    let files = Arc::new(ScriptedFiles::new());
    let mut h = harness_on_file(path, files.clone());
    h.execute("redact.pages");
    h.run_steps(2);
    h.get_by_label("Mark").click();
    h.run_steps(3);
    assert!(h.execute("redact.apply"));
    h.run_steps(2);
    crate::support::press_apply(&mut h);
    h.run_steps(4);
    let copy = dir.join("contract_Redacted.pdf");
    pick(&files, &copy);
    let ctx_h = h.ctx.clone();
    assert!(!h.state_mut().save_active(&ctx_h, SaveTarget::InPlace));
    h.run_steps(3);
    assert!(files.file(&copy).is_some());
    // Undo and Redo leave the saved redactions in effect: Save writes the copy in place.
    h.execute("edit.undo");
    h.run_steps(3);
    h.execute("edit.redo");
    h.run_steps(3);
    assert_eq!((h.state().views[0].redactions_applied, h.state().views[0].redactions_undone_after_save), (0, 0));
    let ctx_h = h.ctx.clone();
    assert!(h.state_mut().save_active(&ctx_h, SaveTarget::InPlace), "with the redactions back, Save writes the copy in place");
    let saved = files.file(&copy).unwrap();
    h.execute("edit.undo");
    h.run_steps(3);
    assert_eq!(h.state().views[0].redactions_undone_after_save, 1);
    let elsewhere = dir.join("contract_restored.pdf");
    pick(&files, &elsewhere);
    let ctx_h = h.ctx.clone();
    assert!(!h.state_mut().save_active(&ctx_h, SaveTarget::InPlace), "Save asks where instead of writing over the copy");
    h.run_steps(3);
    assert_eq!(files.file(&copy).unwrap(), saved, "the redacted copy is left as it was");
    assert!(files.file(&elsewhere).is_some(), "the restored version is written where the user chose");
    assert_eq!(h.state().views[0].redactions_undone_after_save, 0);
    // The restored version is now the saved one: Redo applies the redactions to it again.
    h.execute("edit.redo");
    h.run_steps(3);
    assert_eq!(h.state().views[0].redactions_applied, 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A new Apply redactions after Undo past a saved one clears Redo, so Undo and Redo of the new
/// step do not bring Save in place back over the `_Redacted` copy.
#[test]
fn redoing_a_new_apply_after_undoing_saved_redactions_still_asks_where() {
    let dir = std::env::temp_dir().join(format!("halopdf-redacted-branch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let original = dir.join("contract.pdf");
    std::fs::write(&original, include_bytes!("../data/form.pdf")).unwrap();
    let path = original.to_string_lossy().into_owned();
    let files = Arc::new(ScriptedFiles::new());
    let mut h = harness_on_file(path, files.clone());
    h.execute("redact.pages");
    h.run_steps(2);
    h.get_by_label("Mark").click();
    h.run_steps(3);
    assert!(h.execute("redact.apply"));
    h.run_steps(2);
    crate::support::press_apply(&mut h);
    h.run_steps(4);
    let copy = dir.join("contract_Redacted.pdf");
    pick(&files, &copy);
    let ctx_h = h.ctx.clone();
    assert!(!h.state_mut().save_active(&ctx_h, SaveTarget::InPlace));
    h.run_steps(3);
    let saved = files.file(&copy).unwrap();
    h.execute("edit.undo");
    h.run_steps(3);
    // Apply the marks again as a new step, then Undo and Redo it.
    assert!(h.execute("redact.apply"));
    h.run_steps(2);
    crate::support::press_apply(&mut h);
    h.run_steps(4);
    h.execute("edit.undo");
    h.run_steps(3);
    let view = &h.state().views[0];
    assert_eq!((view.redactions_applied, view.redactions_undone_after_save, view.saved_redactions_cut_off), (0, 0, true));
    h.execute("edit.redo");
    h.run_steps(3);
    let elsewhere = dir.join("contract_again.pdf");
    pick(&files, &elsewhere);
    let ctx_h = h.ctx.clone();
    assert!(!h.state_mut().save_active(&ctx_h, SaveTarget::InPlace), "Save asks where instead of writing over the copy");
    h.run_steps(3);
    assert_eq!(files.file(&copy).unwrap(), saved, "the redacted copy is left as it was");
    assert!(!h.state().views[0].saved_redactions_cut_off);
    let _ = std::fs::remove_dir_all(&dir);
}

/// In the web build a delivered save keeps `redactions_applied` and records it in
/// `redactions_downloaded`. Undo past a delivered Apply redactions, or a new Apply after it, makes
/// Save ask where, so a host does not write the restored content over the redacted copy.
#[test]
fn undoing_delivered_redactions_asks_where() {
    let dir = std::env::temp_dir().join(format!("halopdf-redacted-delivered-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let original = dir.join("contract.pdf");
    std::fs::write(&original, include_bytes!("../data/form.pdf")).unwrap();
    let path = original.to_string_lossy().into_owned();
    let files = Arc::new(ScriptedFiles::new());
    let mut h = harness_on_file(path, files.clone());
    h.execute("redact.pages");
    h.run_steps(2);
    h.get_by_label("Mark").click();
    h.run_steps(3);
    assert!(h.execute("redact.apply"));
    h.run_steps(2);
    crate::support::press_apply(&mut h);
    h.run_steps(4);
    // The state a web save leaves: the step is delivered and stays counted.
    h.state_mut().views[0].redactions_downloaded = 1;
    h.execute("edit.undo");
    h.run_steps(3);
    let elsewhere = dir.join("contract_restored.pdf");
    pick(&files, &elsewhere);
    let ctx_h = h.ctx.clone();
    assert!(!h.state_mut().save_active(&ctx_h, SaveTarget::InPlace), "Save asks where after Undo past a delivered step");
    h.run_steps(3);
    assert!(files.file(&elsewhere).is_some());
    // A new Apply after Undo past a delivered step cannot be redone back to the delivered one.
    h.state_mut().views[0].redactions_downloaded = 1;
    h.state_mut().views[0].redactions_applied = 0;
    h.execute("redact.pages");
    h.run_steps(2);
    h.get_by_label("Mark").click();
    h.run_steps(3);
    assert!(h.execute("redact.apply"));
    h.run_steps(2);
    crate::support::press_apply(&mut h);
    h.run_steps(4);
    assert!(h.state().views[0].saved_redactions_cut_off);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Once every Apply redactions step is delivered, Save writes in place again even though the web
/// build keeps the steps counted for the `_Redacted` name.
#[test]
fn delivered_redactions_save_in_place() {
    let dir = std::env::temp_dir().join(format!("halopdf-redacted-delivered-save-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let original = dir.join("contract.pdf");
    std::fs::write(&original, include_bytes!("../data/form.pdf")).unwrap();
    let path = original.to_string_lossy().into_owned();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::support::apps::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_path(&path);
            app
        }
    });
    crate::support::wait_until(&mut h, "the file to open before redaction", |app| app.active.is_some());
    crate::support::settle(&mut h);
    let opened = h.state().session.get(h.state().views[0].id).unwrap();
    assert!(!opened.form.is_empty(), "the source page contains form fields");
    let page_count = opened.info.pages.len();
    assert!(h.execute("redact.pages"));
    h.run_steps(2);
    h.get_by_label("Mark").click();
    h.run_steps(3);
    assert!(h.execute("redact.apply"));
    h.run_steps(2);
    crate::support::press_apply(&mut h);
    h.run_steps(4);
    // The state a web save leaves: the step is delivered and stays counted.
    h.state_mut().views[0].redactions_downloaded = 1;
    let ctx_h = h.ctx.clone();
    assert!(h.state_mut().save_active(&ctx_h, SaveTarget::InPlace), "Save writes in place after the step is delivered");
    let saved = std::fs::read(&original).unwrap();
    assert_ne!(saved.as_slice(), include_bytes!("../data/form.pdf").as_slice(), "the original path now holds the redacted PDF");
    let mut session = halopdf_engine::Session::new();
    let id = session.open("contract.pdf", None, Arc::new(saved), None).unwrap();
    let reopened = session.get(id).unwrap();
    assert_eq!(reopened.info.pages.len(), page_count);
    assert!(reopened.form.is_empty(), "the saved page reopens with its redacted form fields removed");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Undo past a saved Apply redactions while the Save dialog is open makes Save ask again, so the
/// restored content is not written to the redacted copy the dialog proposed.
#[test]
fn undoing_saved_redactions_while_the_save_dialog_is_open_asks_again() {
    let dir = std::env::temp_dir().join(format!("halopdf-redacted-dialog-undo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let original = dir.join("contract.pdf");
    std::fs::write(&original, include_bytes!("../data/form.pdf")).unwrap();
    let path = original.to_string_lossy().into_owned();
    // Picks stay open until answered: the Save dialog is on screen while Undo runs.
    let files = Arc::new(ScriptedFiles::held());
    let mut h = harness_on_file(path, files.clone());
    let apply = |h: &mut Harness<'static, HaloPdfApp>| {
        h.execute("redact.pages");
        h.run_steps(2);
        h.get_by_label("Mark").click();
        h.run_steps(3);
        assert!(h.execute("redact.apply"));
        h.run_steps(2);
        crate::support::press_apply(h);
        h.run_steps(4);
    };
    apply(&mut h);
    let copy = dir.join("contract_Redacted.pdf");
    pick(&files, &copy);
    let ctx_h = h.ctx.clone();
    assert!(!h.state_mut().save_active(&ctx_h, SaveTarget::InPlace));
    h.run_steps(3);
    let saved = files.file(&copy).unwrap();
    // A second Apply redactions makes Save ask where. Before the answer, Undo takes back the
    // second Apply, its marks and the saved Apply.
    apply(&mut h);
    let ctx_h = h.ctx.clone();
    assert!(!h.state_mut().save_active(&ctx_h, SaveTarget::InPlace));
    for _ in 0..3 {
        h.execute("edit.undo");
    }
    assert_eq!(h.state().views[0].redactions_undone_after_save, 1);
    let elsewhere = dir.join("contract_restored.pdf");
    assert!(files.answer(Picked::Paths(vec![copy.clone()])).is_some(), "first Save dialog is open");
    h.run_steps(3);
    assert_eq!(files.file(&copy).unwrap(), saved, "the first answer was discarded when redactions changed");
    assert!(files.answer(Picked::Paths(vec![elsewhere.clone()])).is_some(), "Save asked again and waits for the user");
    // The write runs on a worker: step until it has landed.
    crate::support::wait_until(&mut h, "the save to land", |_| files.file(&elsewhere).is_some());
    assert_eq!(files.file(&copy).unwrap(), saved, "the redacted copy is left as it was");
    assert!(files.file(&elsewhere).is_some(), "Save asked again and wrote where the user chose");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Undo of Apply redactions while the Save dialog that proposed the `_Redacted` name is open
/// makes Save ask again, so the unredacted content is not saved under that name.
#[test]
fn undoing_apply_redactions_while_the_save_dialog_is_open_asks_again() {
    let dir = std::env::temp_dir().join(format!("halopdf-redacted-dialog-unapply-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let original = dir.join("contract.pdf");
    std::fs::write(&original, include_bytes!("../data/form.pdf")).unwrap();
    let path = original.to_string_lossy().into_owned();
    // Picks stay open until answered: the Save dialog is on screen while Undo runs.
    let files = Arc::new(ScriptedFiles::held());
    let mut h = harness_on_file(path, files.clone());
    h.execute("redact.pages");
    h.run_steps(2);
    h.get_by_label("Mark").click();
    h.run_steps(3);
    assert!(h.execute("redact.apply"));
    h.run_steps(2);
    crate::support::press_apply(&mut h);
    h.run_steps(4);
    let copy = dir.join("contract_Redacted.pdf");
    let ctx_h = h.ctx.clone();
    assert!(!h.state_mut().save_active(&ctx_h, SaveTarget::InPlace));
    h.execute("edit.undo");
    assert_eq!(h.state().views[0].redactions_applied, 0);
    let elsewhere = dir.join("contract_copy.pdf");
    assert!(files.answer(Picked::Paths(vec![copy.clone()])).is_some(), "first Save dialog is open");
    h.run_steps(3);
    assert!(files.file(&copy).is_none(), "the first answer was discarded when redactions were undone");
    assert!(files.answer(Picked::Paths(vec![elsewhere.clone()])).is_some(), "Save asked again and waits for the user");
    // The write runs on a worker: step until it has landed.
    crate::support::wait_until(&mut h, "the save to land", |_| files.file(&elsewhere).is_some());
    assert!(files.file(&copy).is_none(), "the unredacted content is not saved under the _Redacted name");
    assert!(files.file(&elsewhere).is_some(), "Save asked again and wrote where the user chose");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Undo of Apply redactions brings back Save in place; Redo makes Save ask where again.
#[test]
fn undoing_apply_redactions_saves_in_place_again() {
    let dir = std::env::temp_dir().join(format!("halopdf-redacted-undo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let original = dir.join("contract.pdf");
    std::fs::write(&original, include_bytes!("../data/form.pdf")).unwrap();
    let path = original.to_string_lossy().into_owned();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::support::apps::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_path(&path);
            app
        }
    });
    crate::support::settle(&mut h);
    for _ in 0..2 {
        h.execute("redact.pages");
        h.run_steps(2);
        h.get_by_label("Mark").click();
        h.run_steps(3);
        assert!(h.execute("redact.apply"));
        h.run_steps(2);
        crate::support::press_apply(&mut h);
        h.run_steps(4);
    }
    assert_eq!(h.state().views[0].redactions_applied, 2);
    h.execute("edit.undo");
    h.run_steps(3);
    assert_eq!(h.state().views[0].redactions_applied, 1, "the first Apply redactions is still in effect");
    // Undoing the second mark leaves the first Apply redactions in effect.
    h.execute("edit.undo");
    h.run_steps(3);
    assert_eq!(h.state().views[0].redactions_applied, 1);
    h.execute("edit.undo");
    h.run_steps(3);
    assert_eq!(h.state().views[0].redactions_applied, 0);
    h.execute("edit.redo");
    h.run_steps(3);
    assert_eq!(h.state().views[0].redactions_applied, 1);
    h.execute("edit.undo");
    h.run_steps(3);
    let ctx_h = h.ctx.clone();
    assert!(h.state_mut().save_active(&ctx_h, SaveTarget::InPlace), "with the redactions undone, Save writes in place");
    let s = h.state();
    assert_eq!(s.session.get(s.views[0].id).unwrap().name, "contract.pdf");
    let _ = std::fs::remove_dir_all(&dir);
}

/// File ▸ Revert discards the applied redactions, so Save writes the opened file in place again.
#[test]
fn reverting_after_apply_redactions_saves_in_place_again() {
    let dir = std::env::temp_dir().join(format!("halopdf-redacted-revert-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let original = dir.join("contract.pdf");
    std::fs::write(&original, include_bytes!("../data/form.pdf")).unwrap();
    let path = original.to_string_lossy().into_owned();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::support::apps::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_path(&path);
            app
        }
    });
    crate::support::settle(&mut h);
    h.execute("redact.pages");
    h.run_steps(2);
    h.get_by_label("Mark").click();
    h.run_steps(3);
    assert!(h.execute("redact.apply"));
    h.run_steps(2);
    crate::support::press_apply(&mut h);
    h.run_steps(4);
    assert_eq!(h.state().views[0].redactions_applied, 1);
    assert!(h.execute("file.revert"));
    h.run_steps(2);
    h.get_all_by_label("Revert").last().expect("the button").click();
    h.run_steps(3);
    assert_eq!(h.state().views[0].redactions_applied, 0);
    let ctx_h = h.ctx.clone();
    assert!(h.state_mut().save_active(&ctx_h, SaveTarget::InPlace), "after Revert, Save writes in place");
    let s = h.state();
    assert_eq!(s.session.get(s.views[0].id).unwrap().name, "contract.pdf");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn redaction_codes_become_the_overlay_text() {
    let mut h = harness();
    assert!(h.execute("redact.properties"));
    h.run_steps(2);
    h.get_by_role_and_label(Role::Dialog, "Redaction Tool Properties");
    // The long properties dialog opens scrolled below this row; bring it into view first.
    h.get_by_label("Use overlay text").scroll_to_me();
    h.run_steps(3);
    assert!(h.get_by_role_and_label(Role::Dialog, "Redaction Tool Properties").rect().contains_rect(h.get_by_label("Use overlay text").rect()));
    h.get_by_label("Use overlay text").click();
    h.run_steps(2);
    h.get_by_label("Custom text").click();
    h.run_steps(1);
    h.get_by_label("Custom text").type_text("CONFIDENTIAL");
    h.run_steps(2);
    h.get_by_label("Redaction code:").click();
    h.run_steps(2);
    h.get_by_label("(b)(7)(C)").click();
    h.run_steps(2);
    h.get_by_label("(b)(6)").click();
    h.run_steps(2);
    h.get_by_label("Apply").click();
    h.run_steps(2);
    let prefs = &h.state().redact_prefs;
    assert_eq!(prefs.overlay_text(), "(b)(6), (b)(7)(C)", "codes in the set's order");
    let halopdf_engine::Edit::AddAnnotation(a) = prefs.mark(0, vec![halopdf_engine::rect_quad([10.0, 10.0, 50.0, 30.0])], "T") else {
        panic!("a mark adds an annotation")
    };
    assert!(matches!(a.shape, halopdf_engine::Shape::Redact { ref overlay, .. } if overlay == "(b)(6), (b)(7)(C)"));
    h.state_mut().redact_prefs.use_code = false;
    assert_eq!(h.state().redact_prefs.overlay_text(), "CONFIDENTIAL", "custom text is kept while codes are used");
}

/// The Redaction Tool Properties are the next run's too, like every other tool's defaults
/// (Acrobat's "Make Properties Default" without the box): fill, overlay text or codes, the
/// text's look, and the mark's outline colour and opacity all come back from the settings.
#[test]
fn redaction_properties_survive_a_restart() {
    let mut h = harness();
    {
        let p = &mut h.state_mut().redact_prefs;
        p.fill = None;
        p.use_overlay = true;
        p.use_code = true;
        p.code_set = halopdf_engine::REDACTION_CODE_SETS[0];
        p.codes = vec!["(b)(6)", "(b)(7)(C)"];
        p.overlay = "CONFIDENTIAL".into();
        p.look.font = halopdf_engine::OverlayFont::Courier;
        p.look.size = 12.0;
        p.look.color = [0.0, 0.0, 1.0];
        p.look.align = 2;
        p.look.repeat = true;
        p.outline = [0.0, 0.5, 0.0];
        p.hover_fill = [1.0, 1.0, 0.0];
        p.opacity = 0.4;
    }
    // The defaults are what OK with "Make properties default" ticked leaves: go through the
    // dialog.
    assert!(h.execute("redact.properties"));
    h.run_steps(6);
    h.get_by_label("Make properties default");
    h.get_by_label("Apply").click();
    h.run_steps(2);
    let saved = h.state().settings_snapshot();
    let mut fresh = crate::support::apps::new_app();
    fresh.apply_settings(&saved);
    let p = &fresh.redact_prefs;
    assert_eq!(p.fill, None, "no colour is a saved choice, not a missing one");
    assert_eq!(p.overlay_text(), "(b)(6), (b)(7)(C)");
    assert_eq!(p.overlay, "CONFIDENTIAL");
    assert_eq!(p.look.font, halopdf_engine::OverlayFont::Courier);
    assert_eq!((p.look.size, p.look.color, p.look.align, p.look.repeat), (12.0, [0.0, 0.0, 1.0], 2, true));
    assert_eq!((p.outline, p.hover_fill, p.opacity), ([0.0, 0.5, 0.0], [1.0, 1.0, 0.0], 0.4));
    // The next mark takes the outline and opacity.
    let halopdf_engine::Edit::AddAnnotation(a) = p.mark(0, vec![halopdf_engine::rect_quad([10.0, 10.0, 50.0, 30.0])], "T") else {
        panic!("a mark adds an annotation")
    };
    assert_eq!((a.style.color, a.style.opacity, a.style.fill), ([0.0, 0.5, 0.0], 0.4, None));
    // Settings are untrusted: a bad colour, an unknown code set and a code outside the set are
    // dropped, the rest kept.
    let mut odd = crate::support::apps::new_app();
    odd.apply_settings(
        &halopdf_ui_egui::settings::import_json(
            r#"{"redact_prefs":{"outline":[2,0,0],"opacity":0.7,"code_set":"nope","codes":["(b)(6)","bogus"],"use_overlay":true,"use_code":true,"size":500,"align":3}}"#,
        )
        .0,
    );
    let p = &odd.redact_prefs;
    assert_eq!((p.outline, p.opacity), ([0.89, 0.13, 0.13], 0.7));
    assert_eq!(p.code_set.id, halopdf_engine::REDACTION_CODE_SETS[0].id);
    assert_eq!(p.overlay_text(), "(b)(6)");
    let look = halopdf_engine::OverlayLook::default();
    assert_eq!((p.look.size, p.look.align), (look.size, look.align), "an out-of-range size and alignment keep the defaults");
}

/// "Make properties default" off: OK keeps the values for this run only, the saved defaults
/// stay what they were; Cancel puts back what the dialog opened with.
#[test]
fn redaction_properties_for_this_run_only_and_cancel() {
    let mut h = harness();
    assert!(h.execute("redact.properties"));
    h.run_steps(6);
    h.get_by_role_and_label(egui::accesskit::Role::Group, "Redaction mark appearance");
    // A colour row's name labels both its text and its swatch button.
    for row in ["Outline colour:", "Fill colour:", "Opacity:"] {
        assert!(h.get_all_by_label(row).count() > 0, "{row} is offered");
    }
    // The dialog's body scrolls; the check box is its last row, below the room the body shows.
    h.get_by_label("Make properties default").scroll_to_me();
    h.run_steps(3);
    h.get_by_label("Make properties default").click();
    h.run_steps(3);
    assert!(!h.state().redact_props.as_ref().unwrap().remember);
    h.state_mut().redact_props.as_mut().unwrap().outline = [0.0, 0.0, 1.0];
    h.get_by_label("Apply").click();
    h.run_steps(2);
    assert_eq!(h.state().redact_prefs.outline, [0.0, 0.0, 1.0], "used for this run");
    assert_eq!(h.state().redact_defaults.outline, [0.89, 0.13, 0.13], "not made the default");
    let mut fresh = crate::support::apps::new_app();
    fresh.apply_settings(&h.state().settings_snapshot());
    assert_eq!(fresh.redact_prefs.outline, [0.89, 0.13, 0.13], "the next run starts from the saved defaults");
    // Cancel discards the edits made while the dialog was open.
    assert!(h.execute("redact.properties"));
    h.run_steps(2);
    h.state_mut().redact_props.as_mut().unwrap().opacity = 0.2;
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    assert_eq!(h.state().redact_prefs.opacity, 1.0, "cancelled");
    assert_eq!(h.state().redact_prefs.outline, [0.0, 0.0, 1.0], "the run's values stay");
}

#[test]
fn redacting_an_imported_word_list() {
    let memo = halopdf_engine::Session::new().create_from_text("memo", "Call Ada today\nAda is private\nPublic line").unwrap().to_vec();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::support::apps::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "memo.pdf", None, memo.clone()).unwrap();
            app
        }
    });
    h.run_steps(4);
    h.execute("redact.search");
    h.run_steps(2);
    h.get_by_label("Multiple words or phrases");
    let list = b"  Ada \n\nprivate\nAda\nabsent\n".to_vec();
    let ctx_h = h.ctx.clone();
    h.state_mut().use_files(&ctx_h, halopdf_ui_egui::FilePurpose::RedactWords, vec![("names.txt".into(), list)]);
    let d = &h.state().redact_search;
    assert_eq!((d.mode, d.words.as_str()), (halopdf_ui_egui::RedactSearchMode::Words, "Ada\nprivate\nabsent"));
    h.run_steps(2);
    h.get_by_label("3 word(s) or phrase(s)");
    h.get_by_label("Mark all").click();
    h.run_steps(3);
    assert_eq!((marks(&h), h.state().redact_search.found), (3, Some(3)));
    let too_big = vec![b'a'; 2 << 20];
    let ctx_h = h.ctx.clone();
    h.state_mut().use_files(&ctx_h, halopdf_ui_egui::FilePurpose::RedactWords, vec![("huge.txt".into(), too_big)]);
    assert_eq!(h.state().redact_search.words, "Ada\nprivate\nabsent", "an oversized list changes nothing");
}

/// The numbers and dates of a Chinese document are marked whole, each kind by its own pattern, and the dialog says which
/// ways of writing it finds.
#[test]
fn chinese_numbers_and_dates_are_marked_by_pattern() {
    use halopdf_engine::RedactPattern;
    let text =
        "姓名：张三，手机：13812345678，座机 0571-88888888\n身份证号：110101199001011237\n签订日期：2026年12月24日，订单号 202612240013812345678";
    let memo = match halopdf_engine::Session::new().create_from_text("memo", text) {
        Ok(memo) => memo.to_vec(),
        Err(e) => {
            eprintln!("skipping: {e} (set CRAFT_FONTS_DIR)");
            return;
        }
    };
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::support::apps::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "memo.pdf", None, memo.clone()).unwrap();
            app
        }
    });
    h.run_steps(4);
    h.execute("redact.search");
    let mut marked = 0;
    for (pattern, found, says) in [
        (RedactPattern::Phone, 2, "Finds Chinese mobile numbers"),
        (RedactPattern::IdentityCard, 1, "Finds the 18-digit numbers"),
        (RedactPattern::Date, 1, "Finds 2026年12月24日"),
    ] {
        h.state_mut().redact_search.mode = halopdf_ui_egui::RedactSearchMode::Patterns;
        h.state_mut().redact_search.pattern = pattern;
        h.run_steps(3);
        h.get_by_label_contains(says);
        h.get_by_label_contains("look over the pages yourself");
        h.get_by_label("Mark all").click();
        h.run_steps(3);
        marked += found;
        assert_eq!((marks(&h), h.state().redact_search.found), (marked, Some(found)), "{pattern:?}");
    }
}

#[test]
fn redaction_search_can_match_case_and_whole_words() {
    let memo = halopdf_engine::Session::new().create_from_text("memo", "Ada ada Adaline\nAda beta betamax").unwrap().to_vec();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::support::apps::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "memo.pdf", None, memo.clone()).unwrap();
            app
        }
    });
    h.run_steps(4);
    h.execute("redact.search");
    h.state_mut().redact_search.text = "Ada".into();
    h.run_steps(2);
    h.get_by_label("Whole words only").click();
    h.get_by_label("Case-sensitive").click();
    h.run_steps(2);
    assert!(h.state().redact_search.whole_words && h.state().redact_search.case_sensitive);
    h.get_by_label("Mark all").click();
    h.run_steps(3);
    assert_eq!((marks(&h), h.state().redact_search.found), (2, Some(2)));
}

#[test]
fn removing_hidden_information_and_sanitizing() {
    let mut h = harness();
    h.execute("protect.remove_hidden");
    h.run_steps(2);
    h.get_by_role_and_label(Role::Dialog, "Remove hidden information");
    {
        let d = h.state().hidden_draft.as_ref().unwrap();
        let fields = d.found.iter().find(|f| f.0 == halopdf_engine::Hidden::FormFields).unwrap();
        assert_eq!((fields.1, fields.2), (5, true), "five fields, checked");
    }
    h.get_by_label("Remove").click();
    h.run_steps(3);
    {
        let s = h.state();
        let doc = s.session.get(s.views[0].id).unwrap();
        assert!(doc.form.is_empty());
        assert_eq!(doc.can_undo(), Some("Remove hidden information"));
    }
    h.execute("redact.sanitize");
    h.run_steps(2);
    h.get_by_label("Sanitize").click();
    h.run_steps(3);
    let s = h.state();
    assert_eq!(s.session.get(s.views[0].id).unwrap().can_undo(), Some("Sanitize document"));
}

/// A one-page PDF showing "Codename BLUEFIN report", with bookmarks "Bluefin plans" and
/// "Annual figures".
fn bookmarked_pdf() -> Vec<u8> {
    let content = "BT /F1 18 Tf 20 150 Td (Codename BLUEFIN report) Tj ET";
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R /Outlines 6 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_string(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_string(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /Outlines /First 7 0 R /Last 8 0 R /Count 2 >>".to_string(),
        "<< /Title (Bluefin plans) /Parent 6 0 R /Next 8 0 R /Dest [3 0 R /Fit] >>".to_string(),
        "<< /Title (Annual figures) /Parent 6 0 R /Prev 7 0 R /Dest [3 0 R /Fit] >>".to_string(),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
    out
}

/// #2539 review: applying redactions says when the removed text is still in a place it leaves
/// as it is (here a bookmark title), in the same notification as the count of marks applied.
#[test]
fn applying_says_where_the_removed_text_is_still_held() {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::support::apps::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "bluefin.pdf", None, bookmarked_pdf()).unwrap();
            app
        }
    });
    crate::support::settle(&mut h);
    assert!(h.execute("redact.mark"));
    h.run_steps(2);
    // Redact pages ▸ current page, then the count of marks in the status bar ▸ Apply.
    h.execute("redact.pages");
    h.run_steps(2);
    h.get_by_label("Mark").click();
    h.run_steps(3);
    assert_eq!(marks(&h), 1);
    h.get_by_label("1 area to redact").click();
    h.run_steps(3);
    crate::support::press_apply(&mut h);
    h.run_steps(4);
    assert_eq!(marks(&h), 0);
    let toast = latest_notice(&h);
    assert_eq!(
        toast,
        "Applied 1 redaction mark. Save to remove the content from the file. The redacted text also appears in 1 bookmark title, which redaction doesn't change. Remove hidden information removes them."
    );
}

/// #2539 review: applying redactions that remove the document's XMP packet, which named the
/// redacted word and said the file conforms to PDF/A, says that the identification was written
/// back, in the same notification as the count of marks applied.
#[test]
fn applying_says_the_pdfa_identification_was_written_back() {
    let xmp = r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:pdfaid="http://www.aiim.org/pdfa/ns/id/" pdfaid:part="2" pdfaid:conformance="B"/><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Bluefin report</dc:title></rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end="w"?>"#;
    let content = "BT /F1 18 Tf 20 150 Td (Codename BLUEFIN report) Tj ET";
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R /Metadata 6 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_string(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_string(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        format!("<< /Type /Metadata /Subtype /XML /Length {} >>\nstream\n{xmp}\nendstream", xmp.len()),
    ];
    let mut bytes = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(bytes.len());
        bytes.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = bytes.len();
    bytes.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offsets {
        bytes.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    bytes.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::support::apps::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "pdfa.pdf", None, bytes).unwrap();
            app
        }
    });
    crate::support::settle(&mut h);
    assert!(h.execute("redact.mark"));
    h.run_steps(2);
    h.execute("redact.pages");
    h.run_steps(2);
    h.get_by_label("Mark").click();
    h.run_steps(3);
    assert_eq!(marks(&h), 1);
    h.get_by_label("1 area to redact").click();
    h.run_steps(3);
    crate::support::press_apply(&mut h);
    h.run_steps(4);
    assert_eq!(marks(&h), 0);
    let toast = latest_notice(&h);
    assert_eq!(
        toast,
        "Applied 1 redaction mark. Save to remove the content from the file. The document's XMP metadata held the redacted text and was removed. Its PDF/A identification was written back on its own."
    );
}
