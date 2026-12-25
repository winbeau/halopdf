//! Pages whose content the file holds only in part are named above the document: the page view draws what it can, and a
//! blank or half-drawn page looks like any other.

use std::sync::Arc;

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use halopdf_engine::Edit;
use halopdf_host::{ManualJobs, Picked, ScriptedFiles};
use halopdf_ui::dialog::dialog_id;
use halopdf_ui::patterns::form_dialogs::HostedParamDialog;
use halopdf_ui_egui::{HaloPdfApp, PropsTab};

use crate::support::AppHarness as _;
use crate::support::drive::run_jobs;
use crate::support::fixtures::{pdf_of, stream};

/// What the page's `/Contents` is: its text, nothing that can be read, or its text and a stream the file doesn't have.
#[derive(Clone, Copy)]
enum Page {
    Sound,
    Lost,
    Half,
}
use Page::{Half, Lost, Sound};

fn document(pages: &[Page]) -> Vec<u8> {
    let kids: Vec<String> = (0..pages.len()).map(|i| format!("{} 0 R", 6 + i)).collect();
    let mut objs = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!("<< /Type /Pages /Kids [{}] /Count {} /MediaBox [0 0 200 300] >>", kids.join(" "), pages.len()).into_bytes(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
        stream("", b"BT /F1 24 Tf 20 150 Td (Shown) Tj ET"),
        b"(no stream at all)".to_vec(),
    ];
    objs.extend(pages.iter().map(|page| {
        let contents = match page {
            Sound => "4 0 R",
            Lost => "5 0 R",
            Half => "[4 0 R 99 0 R]",
        };
        format!("<< /Type /Page /Parent 2 0 R /Contents {contents} /Resources << /Font << /F1 3 0 R >> >> >>").into_bytes()
    }));
    pdf_of(&objs)
}

/// The document open, and looked through.
fn harness(pages: &[Page]) -> (Harness<'static, HaloPdfApp>, Arc<ManualJobs>) {
    let bytes = document(pages);
    let (mut app, jobs) = crate::support::apps::app_with_manual_jobs();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "doc.pdf", None, bytes).unwrap();
        app
    });
    run_jobs(&mut h, &jobs);
    (h, jobs)
}

/// What the interface says of damaged pages.
fn told(h: &Harness<'static, HaloPdfApp>) -> Vec<String> {
    h.query_all_by_label_contains("damaged").filter_map(|node| node.accesskit_node().label()).collect()
}

/// `catalog` is what the document has beside its page, `own` its objects from 5 on.
fn harness_of(catalog: &str, own: &[&str]) -> (Harness<'static, HaloPdfApp>, Arc<ManualJobs>) {
    let mut objs = vec![
        format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>").into_bytes(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 300] >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>".to_vec(),
        stream("", b"0 0 9 9 re f"),
    ];
    objs.extend(own.iter().map(|own| own.as_bytes().to_vec()));
    let bytes = pdf_of(&objs);
    let (mut app, jobs) = crate::support::apps::app_with_manual_jobs();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "doc.pdf", None, bytes).unwrap();
        app
    });
    h.run_steps(2);
    (h, jobs)
}

/// What can't be read is told by what it is, in the words of the question before a save, not by how many objects it is.
#[test]
fn what_no_page_shows_as_missing_is_named_when_the_document_opens() {
    let bad = "<< /Length 3 /Kind (cut >>\nstream\nq Q\nendstream";
    let of = |h: &Harness<'static, HaloPdfApp>, part: &str| -> Vec<String> {
        h.query_all_by_label_contains(part).filter_map(|node| node.accesskit_node().label()).collect()
    };
    let cases = [
        ("/Outlines 5 0 R", "bookmarks"),
        ("/Names << /EmbeddedFiles 5 0 R >>", "attached files"),
        ("/AcroForm << /Fields [5 0 R] >>", "form fields"),
        ("/OpenAction 5 0 R", "other data"),
        ("/AcroForm << /Fields [5 0 R] >> /Names << /EmbeddedFiles 6 0 R >>", "attached files, form fields"),
    ];
    for (catalog, name) in cases {
        let (mut h, jobs) = harness_of(catalog, &[bad, bad]);
        assert_eq!(of(&h, "could not be read"), [""; 0], "{name}: nothing vague while it is looked into");
        run_jobs(&mut h, &jobs);
        assert_eq!(of(&h, "can't be read in full"), [format!("These can't be read in full: {name}.")]);
        assert_eq!(of(&h, "could not be read"), [""; 0], "{name}");
        h.get_by_label("Dismiss").click();
        h.run_steps(4);
        assert_eq!((of(&h, "can't be read"), of(&h, "could not be read")), (Vec::new(), Vec::new()), "{name}: put away for good");
    }
}

fn button<'h>(h: &'h Harness<'static, HaloPdfApp>, label: &'h str) -> Option<egui_kittest::Node<'h>> {
    h.query_by_role_and_label(Role::Button, label)
}

#[test]
fn a_page_that_cannot_be_read_is_named_until_the_notice_is_closed() {
    let (mut h, jobs) = harness(&[Sound, Sound, Lost]);
    assert_eq!(told(&h), ["Page 3 is damaged: its content can't be read, so it looks blank."]);
    button(&h, "Go to page 3").expect("a button to the page").click();
    h.run_steps(4);
    assert_eq!(h.state().views[0].current(), 2);
    assert_eq!(told(&h).len(), 1, "going there doesn't put the notice away");

    h.get_by_label("Dismiss").click();
    h.run_steps(4);
    assert!(told(&h).is_empty(), "{:?}", told(&h));
    // An edit has the pages looked through again, which doesn't bring back what was put away.
    let ctx = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx, Edit::RotatePages { pages: vec![0], degrees: 90 }));
    run_jobs(&mut h, &jobs);
    assert!(told(&h).is_empty(), "{:?}", told(&h));
}

#[test]
fn a_page_read_in_part_is_told_apart_from_a_blank_one() {
    let (h, _jobs) = harness(&[Half, Sound]);
    assert_eq!(told(&h), ["Page 1 is damaged: part of its content can't be read and may be missing or drawn wrongly."]);
}

#[test]
fn many_damaged_pages_are_counted_and_the_first_five_named() {
    let (h, _jobs) = harness(&[Half, Lost, Sound]);
    assert_eq!(told(&h), ["2 pages are damaged and may lack content: 1, 2."]);
    let (mut h, _jobs) = harness(&[Lost, Sound, Lost, Half, Lost, Lost, Lost, Half]);
    assert_eq!(told(&h), ["7 pages are damaged and may lack content: 1, 3, 4, 5, 6 and 2 more."]);
    assert!(button(&h, "Go to page 1").is_some());
    for (page, named) in [(2, false), (3, true), (4, true), (5, true), (6, true), (7, false), (8, false)] {
        assert_eq!(button(&h, &format!("Page {page}")).is_some(), named, "page {page}");
    }
    button(&h, "Page 5").unwrap().click();
    h.run_steps(4);
    assert_eq!(h.state().views[0].current(), 4);
}

#[test]
fn a_sound_document_has_no_notice() {
    let (h, jobs) = harness(&[Sound, Sound]);
    assert_eq!(jobs.waiting(), 0, "it was looked through");
    assert!(told(&h).is_empty(), "{:?}", told(&h));
}

/// The numbers are those the pages have now, and a page that is gone isn't named.
#[test]
fn the_notice_follows_the_pages_through_edits() {
    let (mut h, jobs) = harness(&[Sound, Sound, Lost]);
    let ctx = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx, Edit::DeletePages { pages: vec![0] }));
    run_jobs(&mut h, &jobs);
    assert_eq!(told(&h), ["Page 2 is damaged: its content can't be read, so it looks blank."]);
    assert!(h.state_mut().apply_edit(&ctx, Edit::DeletePages { pages: vec![1] }));
    run_jobs(&mut h, &jobs);
    assert!(told(&h).is_empty(), "{:?}", told(&h));
    assert!(h.execute("edit.undo"));
    run_jobs(&mut h, &jobs);
    assert_eq!(told(&h), ["Page 2 is damaged: its content can't be read, so it looks blank."]);
}

#[test]
fn document_properties_list_the_damaged_pages() {
    for (pages, listed) in [(&[Lost, Sound, Half][..], true), (&[Sound][..], false)] {
        let (mut h, _jobs) = harness(pages);
        assert!(h.execute("file.properties"));
        h.run_steps(2);
        let dialog = h.state_mut().dialogs.get_mut_by_id::<HostedParamDialog>(dialog_id("file.properties")).expect("the dialog is open");
        dialog.set_tab(PropsTab::Advanced.index());
        h.run_steps(4);
        assert_eq!(h.query_all_by_label("Damaged pages").next().is_some(), listed);
        assert_eq!(h.query_all_by_label("1, 3").next().is_some() || h.query_all_by_value("1, 3").next().is_some(), listed);
    }
}

/// A copy of such a page would lose what can't be read, so pasting one is refused. Cutting it would then leave the
/// document without the page and the clipboard with one that can't be used.
#[test]
fn a_page_that_cannot_be_pasted_is_not_cut() {
    for lost in [Lost, Half] {
        let (mut h, jobs) = harness(&[Sound, Sound, lost]);
        let pages = |h: &Harness<'static, HaloPdfApp>| h.state().session.docs()[0].info.pages.len();
        h.state_mut().views[0].select_pages(&[1, 2]);
        h.execute("page.cut");
        run_jobs(&mut h, &jobs);
        h.state_mut().views[0].select_pages(&[0]);
        h.execute("page.paste");
        run_jobs(&mut h, &jobs);
        assert_eq!(pages(&h), 3, "no page is gone");
        // One that can be read is cut and pasted as ever.
        h.state_mut().views[0].select_pages(&[0]);
        assert!(h.execute("page.cut"));
        assert_eq!(pages(&h), 2);
        assert!(h.execute("page.paste"));
        assert_eq!(pages(&h), 3);
    }
}

#[test]
fn a_page_that_is_not_cut_is_named_with_what_to_do_instead() {
    let (mut h, _jobs) = harness(&[Sound, Lost]);
    h.state_mut().views[0].select_pages(&[1]);
    h.execute("page.cut");
    h.run_steps(3);
    assert_eq!(
        crate::support::shown_notice(&h).as_deref(),
        Some("Page 2 wasn't cut: its content can't be read in full, and a pasted copy would lose it. Drag the page to move it.")
    );
    assert!(h.state().page_clipboard.is_none(), "nothing to paste");
}

/// Printing changes no file, so it isn't refused, but a page can print blank that looks right on the screen.
#[test]
fn the_print_dialog_names_the_pages_to_print_that_cannot_be_read() {
    let files = ScriptedFiles::answering([(); 0].map(|()| Picked::Paths(Vec::new())));
    let mut rig = crate::print::rig_on(files, |app| {
        app.open_bytes(&egui::Context::default(), "doc.pdf", None, document(&[Sound, Lost, Half, Sound])).unwrap();
    });
    let said = |rig: &crate::print::Rig| -> Vec<String> {
        rig.query_all_by_label_contains("read in full").filter_map(|node| node.accesskit_node().label()).collect()
    };
    rig.open();
    rig.settle();
    assert_eq!(said(&rig), ["2 of the pages to print can't be read in full and may print blank or incomplete: 2, 3."]);
    rig.set("which", serde_json::json!("range"));
    rig.set("range", serde_json::json!("1-2"));
    rig.settle();
    assert_eq!(said(&rig), ["Page 2 can't be read in full, so it may print blank or incomplete."]);
    rig.set("range", serde_json::json!("1,4"));
    rig.settle();
    assert!(said(&rig).is_empty(), "neither page is damaged: {:?}", said(&rig));
    rig.set("which", serde_json::json!("all"));
    rig.settle();
    assert_eq!(said(&rig).len(), 1);
    rig.set("content", serde_json::json!("form_fields_only"));
    rig.settle();
    assert!(said(&rig).is_empty(), "no page content is printed: {:?}", said(&rig));
}
