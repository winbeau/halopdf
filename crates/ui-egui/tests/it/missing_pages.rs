//! Pages the file holds but nobody can read are not among the document's pages. That is told when the document opens, and
//! before any file is written without them the user is asked.

use std::path::Path;
use std::sync::Arc;

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use halopdf_engine::{DocId, Edit, Session, SplitBy};
use halopdf_host::{Picked, ScriptedFiles};
use halopdf_ui_egui::{ExtractOptions, FilePurpose, HaloPdfApp, SaveTarget, SplitPlan};

use crate::support::drive::page_texts;
use crate::support::fixtures::{numbered_pages, pdf_of, pdf_pages, stream};
use crate::support::{AppHarness as _, skip_without_catalogs, skip_without_glyphs};

const TITLE: &str = "Some content can't be read";
const KEPT: &str = "The new file will not have them. Saving over the original file keeps them.";
const LOST: &str = "The new file will not have them. Only the original file on disk still does: save under another name to keep it.";
const COPY: &str = "/scripted/copy.pdf";

/// `count` pages, as the file says; of the kids those at `cut` (0-based) have lost their end, and so have the two
/// annotations that follow the pages. Page 1 has `annots`.
fn file(kids: usize, cut: &[usize], count: usize, annots: &str) -> Vec<u8> {
    let refs: Vec<String> = (0..kids).map(|i| format!("{} 0 R", 5 + i)).collect();
    let mut objs = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!("<< /Type /Pages /Kids [{}] /Count {count} /MediaBox [0 0 200 300] >>", refs.join(" ")).into_bytes(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
        stream("", b"BT /F1 24 Tf 20 150 Td (Shown) Tj ET"),
    ];
    objs.extend((0..kids).map(|i| {
        let annots = if i == 0 { annots } else { "" };
        let end = if cut.contains(&i) { "" } else { " >>" };
        format!("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 3 0 R >> >> {annots}{end}").into_bytes()
    }));
    objs.extend((0..2).map(|_| b"<< /Type /Annot /Subtype /Text".to_vec()));
    pdf_of(&objs)
}

/// Two pages can be read, and two after the first one can't.
pub(crate) fn damaged() -> Vec<u8> {
    file(3, &[1], 4, "")
}

type App = Harness<'static, HaloPdfApp>;

/// `bytes` open as /docs/doc.pdf; every picker is answered with `picks`, one after the other.
fn harness(language: &'static str, bytes: Vec<u8>, picks: Vec<Picked>) -> (App, Arc<ScriptedFiles>) {
    let files = Arc::new(ScriptedFiles::answering(picks).with_file(Path::new("/docs/doc.pdf"), bytes.clone()));
    let app_files = files.clone();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::support::apps::app_with_files(app_files);
        app.set_option(&egui::Context::default(), "language", language).unwrap();
        app.open_bytes(&egui::Context::default(), "doc.pdf", Some("/docs/doc.pdf".into()), bytes).unwrap();
        app
    });
    h.run_steps(4);
    (h, files)
}

fn to(path: &str) -> Picked {
    Picked::Paths(vec![path.into()])
}

/// The labels of everything on screen that holds `text`.
fn told(h: &App, text: &str) -> Vec<String> {
    h.query_all_by_label_contains(text).filter_map(|node| node.accesskit_node().label()).collect()
}

fn asking(h: &App) -> bool {
    h.query_all_by_label(TITLE).next().is_some()
}

/// Whether the question is on screen with these two sentences.
fn asks(h: &App, first: &str, second: &str) -> bool {
    asking(h) && h.query_all_by_label_contains(first).next().is_some() && h.query_all_by_label_contains(second).next().is_some()
}

fn press(h: &mut App, key: egui::Key) {
    h.key_press(key);
    h.run_steps(4);
}

fn answer(h: &mut App, button: &str) {
    h.get_by_role_and_label(Role::Button, button).click();
    h.run_steps(6);
}

fn save(h: &mut App, target: SaveTarget) {
    let ctx = h.ctx.clone();
    h.state_mut().save_active(&ctx, target);
    h.run_steps(6);
}

fn active(h: &App) -> DocId {
    h.state().views[h.state().active.unwrap()].id
}

fn dirty(h: &App) -> bool {
    h.state().session.get(active(h)).unwrap().dirty
}

/// How many pages `bytes` has, all of which can be read and are all it knows of.
fn whole(bytes: &[u8]) -> usize {
    let mut session = Session::new();
    let id = session.open("written.pdf", None, Arc::new(bytes.to_vec()), None).unwrap();
    let doc = session.get(id).unwrap();
    assert!(doc.page_check().unwrap().report().is_empty(), "nothing is missing from it");
    doc.info.pages.len()
}

#[test]
fn opening_tells_where_pages_are_missing_and_that_comments_cannot_be_read() {
    let cases = [
        (file(3, &[1], 3, ""), "A page after page 1 can't be read and isn't shown."),
        (file(3, &[1], 4, ""), "2 pages after page 1 can't be read and aren't shown."),
        (file(2, &[0], 2, ""), "A page before page 1 can't be read and isn't shown."),
        (file(5, &[1, 3], 5, ""), "Pages can't be read and aren't shown after pages 1, 2."),
        (file(4, &[0, 2], 4, ""), "Pages can't be read and aren't shown before page 1 and after page 1."),
        (file(14, &[1, 3, 5, 7, 9, 11, 13], 14, ""), "Pages can't be read and aren't shown after pages 1, 2, 3, 4, 5 and 2 more."),
        (file(1, &[], 1, "/Annots [6 0 R 7 0 R]"), "2 comments, links or form fields can't be read and aren't shown."),
        (file(1, &[], 1, "/Annots [6 0 R]"), "A comment, link or form field can't be read and isn't shown."),
        (file(1, &[], 1, "/Annots 6 0 R"), "Some comments, links or form fields can't be read and aren't shown."),
        (
            file(3, &[1], 3, "/Annots [8 0 R]"),
            "A page after page 1 can't be read and isn't shown. A comment, link or form field can't be read and isn't shown.",
        ),
    ];
    for (bytes, expected) in cases {
        let (h, _files) = harness("en", bytes, Vec::new());
        assert_eq!(told(&h, "can't be read"), [expected]);
    }
}

/// The place is counted in the pages there are now.
#[test]
fn the_place_of_missing_pages_follows_the_edits() {
    let (mut h, _files) = harness("en", damaged(), Vec::new());
    let ctx = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx, Edit::DeletePages { pages: vec![0] }));
    h.run_steps(4);
    assert_eq!(told(&h, "can't be read"), ["2 pages before page 1 can't be read and aren't shown."]);
}

#[test]
fn save_as_asks_first_and_writes_only_after_a_yes() {
    let (mut h, files) = harness("en", damaged(), (0..4).map(|_| to(COPY)).collect());
    let ctx = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx, Edit::RotatePages { pages: vec![0], degrees: 90 }));
    // Return and Escape both mean Cancel.
    for key in [egui::Key::Enter, egui::Key::Escape] {
        save(&mut h, SaveTarget::As);
        assert!(asks(&h, "2 pages after page 1 can't be read and aren't shown.", KEPT), "{key:?}");
        press(&mut h, key);
        assert!(!asking(&h), "{key:?} answers");
        assert!(files.file(Path::new(COPY)).is_none(), "nothing is written after {key:?}");
        assert!(dirty(&h));
    }
    save(&mut h, SaveTarget::As);
    answer(&mut h, "Save Without Them");
    assert!(!asking(&h));
    assert_eq!(whole(&files.file(Path::new(COPY)).expect("it is written")), 2);
    assert!(!dirty(&h));
    // The document is the new file now, which lacks nothing it knows of.
    assert!(told(&h, "can't be read").is_empty(), "{:?}", told(&h, "can't be read"));
    save(&mut h, SaveTarget::As);
    assert!(!asking(&h), "asked once");
}

/// Its own file keeps the pages when the changes are appended to it.
#[test]
fn an_ordinary_save_does_not_ask() {
    let original = damaged();
    let (mut h, files) = harness("en", original.clone(), Vec::new());
    let ctx = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx, Edit::RotatePages { pages: vec![0], degrees: 90 }));
    save(&mut h, SaveTarget::InPlace);
    assert!(!asking(&h));
    assert!(!dirty(&h));
    let written = files.file(Path::new("/docs/doc.pdf")).unwrap();
    assert!(written.len() > original.len() && written.starts_with(&original), "the changes are appended");
}

/// A deleted page has every save write the file anew, over the only file that still has the pages.
#[test]
fn an_ordinary_save_that_writes_the_file_anew_asks() {
    let original = damaged();
    let (mut h, files) = harness("en", original.clone(), Vec::new());
    let ctx = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx, Edit::DeletePages { pages: vec![0] }));
    save(&mut h, SaveTarget::InPlace);
    assert!(asks(&h, "2 pages before page 1 can't be read and aren't shown.", LOST));
    answer(&mut h, "Cancel");
    assert_eq!(files.file(Path::new("/docs/doc.pdf")).as_deref(), Some(&original[..]), "the file is as it was");
    assert!(dirty(&h));
    save(&mut h, SaveTarget::InPlace);
    answer(&mut h, "Save Without Them");
    assert_eq!(whole(&files.file(Path::new("/docs/doc.pdf")).unwrap()), 1);
    assert!(!dirty(&h));
}

/// A recovered copy was written without the pages.
#[test]
fn a_recovered_copy_asks_before_it_replaces_the_original() {
    let mut session = Session::new();
    let id = session.open("doc.pdf", None, Arc::new(damaged()), None).unwrap();
    session.apply(id, Edit::DeletePages { pages: vec![0] }).unwrap();
    let copy = session.recovery_snapshot(id).unwrap().bytes.to_vec();
    let (mut h, files) = harness("en", copy.clone(), Vec::new());
    let id = active(&h);
    h.state_mut().session.mark_recovered(id, Some("/docs/doc.pdf".into()));
    save(&mut h, SaveTarget::InPlace);
    assert!(asks(&h, "2 pages before page 1 can't be read and aren't shown.", LOST));
    answer(&mut h, "Cancel");
    assert_eq!(files.file(Path::new("/docs/doc.pdf")).as_deref(), Some(&copy[..]));
}

#[test]
fn closing_a_document_waits_for_the_answer_and_stops_at_a_no() {
    let (mut h, _files) = harness("en", damaged(), Vec::new());
    let ctx = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx, Edit::DeletePages { pages: vec![0] }));
    for (button, left) in [("Cancel", 1), ("Save Without Them", 0)] {
        assert!(h.execute("file.close"));
        h.run_steps(4);
        // The question about unsaved changes, over a ribbon and a title bar with buttons of the same name.
        let question = h.query_all_by(|n| matches!(n.role(), Role::Dialog | Role::AlertDialog)).last();
        question.expect("the question about unsaved changes").get_by_label("Save").click();
        h.run_steps(6);
        assert!(asking(&h));
        answer(&mut h, button);
        assert_eq!(h.state().views.len(), left, "after {button}");
    }
}

/// Extracting every page, splitting and reducing: each is done as it was asked for after a yes, and not at all after a no.
#[test]
fn every_way_to_a_whole_file_asks_and_then_does_what_was_asked() {
    type Way = (&'static str, fn(&mut App, &egui::Context), &'static str);
    let ways: [Way; 4] = [
        ("extract", |h, ctx| h.state_mut().extract_selection(ctx, ExtractOptions { pages: "1-2".into(), ..Default::default() }), ""),
        ("split", |h, ctx| h.state_mut().split_active(ctx, &SplitPlan::By(SplitBy::PageCount(5))), "/scripted/doc (pages 1-2).pdf"),
        ("split by size", |h, ctx| h.state_mut().split_active(ctx, &SplitPlan::Size(1 << 20)), "/scripted/doc (pages 1-2).pdf"),
        ("reduce", |h, _| assert!(h.execute("optimize.reduce")), COPY),
    ];
    for (what, start, target) in ways {
        for yes in [false, true] {
            // Reducing asks where to save before anything is known to be missing.
            let pick = if what == "reduce" { to(COPY) } else { to("/scripted") };
            let (mut h, files) = harness("en", damaged(), vec![pick]);
            let ctx = h.ctx.clone();
            start(&mut h, &ctx);
            h.run_steps(8);
            // Reducing runs away from the interface.
            assert!(crate::support::step_until(&mut h, |h| asking(h)), "{what}: it asks");
            assert!(asks(&h, "2 pages after page 1 can't be read and aren't shown.", KEPT), "{what}");
            answer(&mut h, if yes { "Save Without Them" } else { "Cancel" });
            h.run_steps(8);
            assert!(!asking(&h), "{what}");
            if target.is_empty() {
                assert_eq!(h.state().views.len(), if yes { 2 } else { 1 }, "{what}");
                if yes {
                    assert_eq!(whole(&h.state().session.get(active(&h)).unwrap().bytes), 2, "{what}");
                }
            } else {
                // What is reduced is written away from the interface too.
                assert!(!yes || crate::support::step_until(&mut h, |_| files.file(Path::new(target)).is_some()), "{what}: it is written");
                assert_eq!(files.file(Path::new(target)).map(|bytes| whole(&bytes)), yes.then_some(2), "{what}");
            }
        }
    }
}

/// Some of the pages are no claim to be all of them.
#[test]
fn extracting_one_page_does_not_ask() {
    let (mut h, _files) = harness("en", damaged(), Vec::new());
    let ctx = h.ctx.clone();
    h.state_mut().extract_selection(&ctx, ExtractOptions { pages: "2".into(), ..Default::default() });
    h.run_steps(4);
    assert!(!asking(&h));
    assert_eq!(h.state().views.len(), 2);
}

/// Each file with missing pages is asked about by its name; the list is still there after a no.
#[test]
fn combining_asks_about_each_file_by_name() {
    let (mut h, _files) = harness("en", pdf_pages(1), Vec::new());
    let ctx = h.ctx.clone();
    let list = vec![("one.pdf".to_string(), damaged()), ("sound.pdf".into(), pdf_pages(1)), ("two.pdf".into(), damaged())];
    h.state_mut().use_files(&ctx, FilePurpose::Combine, list);
    h.run_steps(3);
    let second = "The combined file will not have them.";
    h.state_mut().combine_staged(&ctx);
    h.run_steps(4);
    assert!(asks(&h, "one has pages that can't be read.", second));
    answer(&mut h, "Cancel");
    assert_eq!((h.state().views.len(), h.state().combine_draft.len()), (1, 3), "nothing is combined, and the list stays");

    h.state_mut().combine_staged(&ctx);
    h.run_steps(4);
    answer(&mut h, "Combine Without Them");
    assert!(asks(&h, "two has pages that can't be read.", second));
    answer(&mut h, "Combine Without Them");
    assert!(!asking(&h));
    assert_eq!(h.state().views.len(), 2);
    assert_eq!(whole(&h.state().session.get(active(&h)).unwrap().bytes), 5);
}

/// The files keep their order, whatever the answers are, and the pages that came are selected.
#[test]
fn inserting_asks_about_each_file_and_goes_on_with_the_rest() {
    let second = "The inserted pages will not include them.";
    for (answers, pages) in [(["Insert Without Them"; 2], 7), (["Cancel", "Insert Without Them"], 5), (["Cancel"; 2], 3)] {
        let (mut h, _files) = harness("en", numbered_pages(2), Vec::new());
        let ctx = h.ctx.clone();
        let list = vec![("one.pdf".to_string(), damaged()), ("sound.pdf".into(), numbered_pages(1)), ("two.pdf".into(), damaged())];
        h.state_mut().insert_files(&ctx, list);
        h.run_steps(4);
        for (name, button) in ["one.pdf", "two.pdf"].into_iter().zip(answers) {
            assert!(asks(&h, &format!("{name} has pages that can't be read."), second), "{name}, {answers:?}");
            answer(&mut h, button);
        }
        assert!(!asking(&h));
        let texts = page_texts(h.state());
        assert_eq!(texts.len(), pages, "{answers:?}");
        // "Shown" is on every page of the damaged files.
        let first = if answers[0] == "Cancel" { 0 } else { 2 };
        let damaged: Vec<usize> = texts.iter().enumerate().filter(|(_, text)| text.contains("Shown")).map(|(at, _)| at).collect();
        let expected: Vec<usize> = (1..1 + first).chain(2 + first..pages - 1).collect();
        assert_eq!(damaged, expected, "{answers:?}");
        assert_eq!(h.state().views[0].target_pages(), (1..pages - 1).collect::<Vec<_>>(), "{answers:?}");
    }
}

/// Every page of a file copied and pasted into another document is a whole file inserted; some of them are not.
#[test]
fn pasting_all_the_pages_of_a_damaged_document_asks() {
    for (select, asked) in [(vec![0, 1], true), (vec![0], false)] {
        let (mut h, _files) = harness("en", damaged(), Vec::new());
        h.state_mut().views[0].select_pages(&select);
        assert!(h.execute("page.copy"));
        let ctx = h.ctx.clone();
        h.state_mut().open_bytes(&ctx, "other.pdf", None, pdf_pages(1)).unwrap();
        h.run_steps(4);
        assert!(h.execute("page.paste"));
        h.run_steps(4);
        assert_eq!(asking(&h), asked, "{select:?}");
        if asked {
            answer(&mut h, "Insert Without Them");
        }
        assert_eq!(h.state().session.get(active(&h)).unwrap().info.pages.len(), 1 + select.len(), "{select:?}");
    }
}

/// Two files of the same name, one of them sound: agreeing is about the other one.
#[test]
fn files_of_one_name_are_told_apart() {
    let (mut h, _files) = harness("en", pdf_pages(1), Vec::new());
    let ctx = h.ctx.clone();
    h.state_mut().use_files(&ctx, FilePurpose::Combine, vec![("scan.pdf".into(), pdf_pages(1)), ("scan.pdf".into(), damaged())]);
    h.run_steps(3);
    h.state_mut().combine_staged(&ctx);
    h.run_steps(4);
    assert!(asking(&h));
    answer(&mut h, "Combine Without Them");
    assert!(!asking(&h));
    assert_eq!(whole(&h.state().session.get(active(&h)).unwrap().bytes), 3);
}

#[test]
fn a_pdf_made_from_several_files_asks_about_each_that_lacks_pages() {
    let (mut h, _files) = harness("en", pdf_pages(1), Vec::new());
    let ctx = h.ctx.clone();
    let list = vec![("one.pdf".to_string(), damaged()), ("two.pdf".into(), damaged())];
    h.state_mut().use_files(&ctx, FilePurpose::CreateMultiple, list);
    h.run_steps(4);
    for name in ["one", "two"] {
        assert!(asks(&h, &format!("{name} has pages that can't be read."), "The combined file will not have them."), "{name}");
        answer(&mut h, "Combine Without Them");
    }
    assert!(!asking(&h));
    assert_eq!(h.state().views.len(), 2);
    assert_eq!(whole(&h.state().session.get(active(&h)).unwrap().bytes), 4);
}

/// The open documents go into the list in the order of their tabs, whether they had to be asked about or not.
#[test]
fn adding_open_documents_to_the_merge_list_asks_first() {
    for (button, files) in [("Combine Without Them", 2), ("Cancel", 1)] {
        let (mut h, _files) = harness("en", damaged(), Vec::new());
        let ctx = h.ctx.clone();
        h.state_mut().open_bytes(&ctx, "sound.pdf", None, pdf_pages(1)).unwrap();
        h.state_mut().open_merge_dialog();
        h.run_steps(4);
        h.get_by_role_and_label(Role::Button, "Add open files").click();
        h.run_steps(4);
        assert!(asks(&h, "doc.pdf has pages that can't be read.", "The combined file will not have them."), "{button}");
        // The merge dialog under the question has a Cancel of its own.
        let question = h.get_by_role_and_label(Role::Dialog, TITLE);
        question.get_by_role_and_label(Role::Button, button).click();
        h.run_steps(6);
        assert!(!asking(&h), "{button}");
        let list = h.get_by_role_and_label(Role::Dialog, "Combine files");
        let row = |name: &'static str| list.query_all_by_label_contains(name).map(|node| node.rect().top()).next();
        assert!(row("sound.pdf").is_some(), "{button}");
        assert_eq!(row("doc.pdf").is_some(), files == 2, "{button}");
        if let (Some(first), Some(second)) = (row("doc.pdf"), row("sound.pdf")) {
            assert!(first < second, "the order of the tabs");
        }
    }
}

/// A file that isn't open is split into files of their own, and stays as it is.
#[test]
fn splitting_a_file_that_is_not_open_asks_by_its_name() {
    let source = Path::new("/scripted/report.pdf");
    let files = Arc::new(ScriptedFiles::answering([to("/scripted/report.pdf"), to("/scripted/out")]).with_file(source, damaged()));
    let app_files = files.clone();
    let mut h = Harness::builder().with_size(egui::vec2(1200.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::support::apps::app_with_files(app_files);
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app
    });
    let ctx = h.ctx.clone();
    h.state_mut().open_split(&ctx, false);
    h.run_steps(4);
    h.get_all_by_role_and_label(Role::Button, "Browse…").next().unwrap().click();
    h.run_steps(4);
    h.get_by_role_and_label(Role::Button, "Split").click();
    h.run_steps(6);
    assert!(asks(&h, "report.pdf has pages that can't be read.", "The new file will not have them. The original file stays as it is."));
    let part = Path::new("/scripted/out/report (pages 1-2).pdf");
    let single = Path::new("/scripted/out/report (page 1).pdf");
    assert!(files.file(part).is_none() && files.file(single).is_none(), "nothing is written before the answer");
    answer(&mut h, "Save Without Them");
    assert!(files.file(part).or_else(|| files.file(single)).is_some(), "the file is split");
    assert_eq!(files.file(source), Some(damaged()), "the original is as it was");
}

/// The copies are files of their own, so the originals keep what can't be read.
#[test]
fn numbered_copies_are_asked_about_by_name() {
    let source = Path::new("case").join("a.pdf");
    let (mut h, files) = {
        let files = Arc::new(ScriptedFiles::answering([Picked::Paths(vec![source.clone()])]).with_file(&source, damaged()));
        let app_files = files.clone();
        let h = Harness::builder().with_size(egui::vec2(1200.0, 900.0)).build_eframe(move |cc| {
            crate::support::install_runtime(&cc.egui_ctx);
            let mut app = crate::support::apps::app_with_files(app_files);
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app
        });
        (h, files)
    };
    crate::bates_files::number(&mut h);
    assert!(asks(&h, "a.pdf has pages that can't be read.", "The new file will not have them. The original file stays as it is."));
    let copy = Path::new("case").join("a_Bates.pdf");
    assert!(files.file(&copy).is_none());
    answer(&mut h, "Save Without Them");
    assert_eq!(files.file(&copy).map(|bytes| whole(&bytes)), Some(2));
    assert_eq!(files.file(&source), Some(damaged()), "the original is as it was");
}

#[test]
fn the_question_and_the_notice_are_in_chinese() {
    let name = "the_question_and_the_notice_are_in_chinese";
    if skip_without_catalogs(name) || skip_without_glyphs(name, "zh-hans", "") {
        return;
    }
    let (mut h, _files) = harness("zh-hans", file(3, &[1], 4, "/Annots [8 0 R 9 0 R]"), vec![to(COPY)]);
    let notice = "第 1 页后面有 2 页无法读取，没有显示。有 2 处批注、链接或表单域无法读取，没有显示。";
    assert!(told(&h, "无法读取").iter().any(|text| text == notice), "{:?}", told(&h, "无法读取"));
    // The renderer's own warning of the same objects.
    h.get_by_label("文件里有 3 个对象无法读取，其中的内容没有列出。");
    save(&mut h, SaveTarget::As);
    h.get_by_role_and_label(Role::Dialog, "有内容无法读取");
    h.get_by_label_contains("新文件里不会有这些内容。直接保存到原文件则会保留它们。");
    h.get_by_role_and_label(Role::Button, "舍弃这些内容并保存");
    h.get_by_role_and_label(Role::Button, "取消");
}

/// Three pages with the same resources, whose picture can't be read; `drawn` are the pages that draw it.
fn sharing_a_picture(drawn: &[usize]) -> Vec<u8> {
    let mut objs = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [8 0 R 9 0 R 10 0 R] /Count 3 /MediaBox [0 0 200 300] >>".to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
        b"<< /Font << /F1 3 0 R >> /XObject << /Im 5 0 R >> >>".to_vec(),
        b"<< /Type /XObject /Subtype /Image".to_vec(),
        stream("", b"BT /F1 24 Tf 20 150 Td (Shown) Tj ET"),
        stream("", b"BT /F1 24 Tf 20 150 Td (Shown) Tj ET /Im Do"),
    ];
    let page = |i: usize| format!("<< /Type /Page /Parent 2 0 R /Contents {} 0 R /Resources 4 0 R >>", if drawn.contains(&i) { 7 } else { 6 });
    objs.extend((0..3).map(|i| page(i).into_bytes()));
    pdf_of(&objs)
}

/// One picture that pages share is told as one, with the pages that draw it, and there is a way to a new file: no page
/// could be deleted to get one when all of them draw it.
#[test]
fn a_shared_picture_that_cannot_be_read_is_told_once_and_asked_about() {
    let cases: [(&[usize], &str); 2] =
        [(&[1], "A picture on page 2 can't be read and isn't shown."), (&[0, 1, 2], "A picture on pages 1, 2, 3 can't be read and isn't shown.")];
    for (drawn, said) in cases {
        let (mut h, files) = harness("en", sharing_a_picture(drawn), vec![to(COPY), to(COPY)]);
        assert_eq!(told(&h, "can't be read"), [said]);
        let first = format!("Go to page {}", drawn[0] + 1);
        assert!(h.query_by_role_and_label(Role::Button, &first).is_some());
        save(&mut h, SaveTarget::As);
        assert!(asks(&h, said, KEPT));
        answer(&mut h, "Cancel");
        assert!(files.file(Path::new(COPY)).is_none());
        save(&mut h, SaveTarget::As);
        answer(&mut h, "Save Without Them");
        assert_eq!(whole(&files.file(Path::new(COPY)).unwrap()), 3);
    }
}

#[test]
fn a_part_of_a_page_is_told_in_chinese() {
    let name = "a_part_of_a_page_is_told_in_chinese";
    if skip_without_catalogs(name) || skip_without_glyphs(name, "zh-hans", "") {
        return;
    }
    for (drawn, said) in [(&[1][..], "第 2 页有 1 张图片无法读取，没有显示。"), (&[0, 2], "以下各页（1, 3）有 1 张图片无法读取，没有显示。")]
    {
        let (mut h, _files) = harness("zh-hans", sharing_a_picture(drawn), vec![to(COPY)]);
        assert!(told(&h, "无法读取").iter().any(|text| text == said), "{:?}", told(&h, "无法读取"));
        save(&mut h, SaveTarget::As);
        h.get_by_role_and_label(Role::Dialog, "有内容无法读取");
        h.get_by_label_contains("新文件里不会有这些内容。直接保存到原文件则会保留它们。");
    }
}

/// A field that a script of the file calculates stays as it is, which is said once.
#[test]
fn fields_that_only_a_script_calculates_are_told_once() {
    let field = |name: &str, more: &str| {
        format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T ({name}) /Rect [20 20 180 40] /P 3 0 R /F 4 {more} >>").into_bytes()
    };
    let script = "/AA << /C << /S /JavaScript /JS (event.value = 2 * getField\\(\"a\"\\).value;) >> >>";
    let bytes = pdf_of(&[
        b"<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R 5 0 R] /CO [5 0 R] >> >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 300] >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Annots [4 0 R 5 0 R] >>".to_vec(),
        field("a", ""),
        field("twice", script),
    ]);
    let (mut h, _files) = harness("en", bytes, Vec::new());
    let said = "A form field is calculated by a script. HaloPDF runs no scripts, so it keeps its value when you change others.";
    assert_eq!(told(&h, "calculated by a script"), [said]);
    h.get_by_label(said).get_by_label("Dismiss").click();
    h.run_steps(4);
    let ctx = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx, Edit::RotatePages { pages: vec![0], degrees: 90 }));
    h.run_steps(8);
    assert_eq!(told(&h, "calculated by a script"), [""; 0], "it stays away");
}
