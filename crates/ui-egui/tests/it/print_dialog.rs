//! The Print dialog as a person uses it: its cards and groups, the pages to print, presets, the PDF menu and the keys.

use crate::print::{Rig, list_printers, record_spooler, restore, rig_on, saves, shown_button};
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use halopdf_engine::print::{Binding, BookletSubset, Content, Orientation, PageOrder, SizeMode, Subset, spool::Duplex};
use halopdf_ui::dialog::HeldOk;
use halopdf_ui_egui::{HaloPdfApp, PrintDraft, PrintGroup, PrintHandling, PrintWhich};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

const GROUPS: [&str; 5] = ["pages", "paper", "layout", "sides", "more"];

/// The app with a document of `pages` pages and the printer "Office".
fn rig(pages: usize, setup: impl FnOnce(&mut HaloPdfApp) + 'static) -> Rig {
    let mut h = rig_on(saves(2), move |app| {
        let bytes = app.session.create_blank(200.0, 300.0, pages).unwrap();
        app.open_bytes(&egui::Context::default(), "report.pdf", None, bytes.as_ref().clone()).unwrap();
        setup(app);
    });
    list_printers(&mut h, &["Office"]);
    h
}

fn opened(pages: usize) -> Rig {
    let mut h = rig(pages, |_| {});
    h.open();
    h.settle();
    h
}

/// The dialog's rect on screen.
fn dialog_rect(h: &Rig) -> egui::Rect {
    h.get_by_role(Role::Dialog).rect()
}

fn pages_of(h: &Rig, count: usize) -> Result<Vec<usize>, String> {
    h.state().print_draft.settings(count, &[]).map(|s| s.pages)
}

/// An option of the dialog: what has to be chosen first for it to show, its key, a value other than the one it starts
/// with, and whether the draft has that value.
type OptionCase = (&'static [(&'static str, Value)], &'static str, Value, fn(&PrintDraft) -> bool);

/// Every option the dialog had before it was arranged in groups, and the ones added since. Each has to be there, reach
/// the job and come back to its row.
fn every_option() -> Vec<OptionCase> {
    const NONE: &[(&str, Value)] = &[];
    fn first(rows: Vec<(&'static str, Value)>) -> &'static [(&'static str, Value)] {
        Vec::leak(rows)
    }
    let way = |way: &str| first(vec![("handling", json!(way))]);
    vec![
        (NONE, "copies", json!(3), |d| d.copies == 3),
        (NONE, "collate", json!(false), |d| !d.collate),
        (NONE, "which", json!("current"), |d| d.which == PrintWhich::Current),
        (NONE, "first_page", json!(2), |d| d.which == PrintWhich::Span && d.first_page == 2),
        (NONE, "last_page", json!(3), |d| d.which == PrintWhich::Span && d.last_page == 3),
        (first(vec![("which", json!("range"))]), "range", json!("1-2"), |d| d.which == PrintWhich::Range && d.range == "1-2"),
        (NONE, "paper", json!("A3"), |d| d.paper_name() == "A3"),
        (NONE, "orientation", json!("landscape"), |d| d.orientation == Orientation::Landscape),
        (NONE, "handling", json!("poster"), |d| d.handling == PrintHandling::Poster),
        (NONE, "size", json!("shrink"), |d| d.size == SizeMode::Shrink),
        (first(vec![("size", json!("custom"))]), "custom_scale", json!(85.0), |d| matches!(d.size, SizeMode::Custom(_)) && d.custom_scale == 85.0),
        (way("poster"), "poster_scale", json!(150.0), |d| d.poster_scale == 150.0),
        (way("poster"), "overlap", json!(9.0), |d| d.overlap == 9.0),
        (way("poster"), "cut_marks", json!(false), |d| !d.cut_marks),
        (way("multiple"), "per_sheet", json!("6"), |d| d.per_sheet == 6 && !d.custom_grid),
        (first(vec![("handling", json!("multiple")), ("per_sheet", json!("custom"))]), "cols", json!(3), |d| d.custom_grid && d.cols == 3),
        (first(vec![("handling", json!("multiple")), ("per_sheet", json!("custom"))]), "rows", json!(4), |d| d.custom_grid && d.rows == 4),
        (way("multiple"), "order", json!("vertical"), |d| d.order == PageOrder::Vertical),
        (way("multiple"), "border", json!(true), |d| d.border),
        (way("multiple"), "auto_rotate", json!(false), |d| !d.auto_rotate),
        (way("booklet"), "booklet_subset", json!("front"), |d| d.booklet_subset == BookletSubset::FrontOnly),
        (way("booklet"), "binding", json!("right"), |d| d.binding == Binding::Right),
        (way("booklet"), "creep", json!(0.25), |d| d.creep == 0.25),
        (way("label"), "label_flip", json!(true), |d| d.label_flip),
        (NONE, "duplex_ui", json!("long_edge"), |d| d.duplex == Some(Duplex::LongEdge)),
        (NONE, "color_mode", json!("grayscale"), |d| d.grayscale),
        (NONE, "content", json!("document_and_stamps"), |d| d.content == Content::DocumentAndStamps),
        (NONE, "subset", json!("even"), |d| d.subset == Subset::Even),
        (NONE, "reverse", json!(true), |d| d.reverse),
        (NONE, "as_image", json!(true), |d| d.as_image),
        (first(vec![("as_image", json!(true))]), "dpi", json!("600"), |d| d.dpi == 600.0),
    ]
}

/// The keys the dialog's fields had before the groups, but for the rows of the form for a paper of one's own.
const OLD_KEYS: [&str; 29] = [
    "copies",
    "collate",
    "which",
    "range",
    "subset",
    "reverse",
    "handling",
    "size",
    "custom_scale",
    "per_sheet",
    "cols",
    "rows",
    "order",
    "border",
    "auto_rotate",
    "booklet_subset",
    "binding",
    "creep",
    "poster_scale",
    "overlap",
    "cut_marks",
    "label_flip",
    "orientation",
    "content",
    "as_image",
    "dpi",
    "paper",
    "color_mode",
    "duplex_ui",
];

#[test]
fn every_option_is_still_there_and_reaches_the_job() {
    let cases = every_option();
    for key in OLD_KEYS {
        assert!(cases.iter().any(|(_, k, ..)| *k == key), "{key} is not tried");
    }
    for (before, key, value, reached) in cases {
        let mut h = opened(5);
        assert!(!reached(&h.state().print_draft), "{key} starts at another value");
        for (key, value) in before {
            h.set(key, value.clone());
        }
        h.set(key, value.clone());
        h.run_steps(2);
        assert!(reached(&h.state().print_draft), "{key} reaches the draft");
        let listed = h.listed()[key].clone();
        let same = listed == value || listed.as_f64().zip(value.as_f64()).is_some_and(|(a, b)| a == b);
        assert!(same, "{key} shows {listed}, not {value}");
        assert!(h.state().print_draft.settings(5, &[]).is_ok(), "{key} leaves a job that can print");
    }
}

/// Every choice stands under a name, a caption beside it, in the group its heading opens; the radio buttons of a choice
/// are one group for a screen reader.
#[test]
fn every_choice_has_a_name_in_its_group() {
    let mut h = opened(5);
    h.set_size(egui::vec2(1400.0, 1500.0));
    let groups: [(&str, &[&str], &[&str]); 5] = [
        ("pages", &["Pages"], &["Copies", "First page", "Last page"]),
        ("paper", &["Orientation"], &["Paper size"]),
        ("layout", &["Scale"], &["Layout"]),
        ("sides", &["Two-sided", "Colour"], &[]),
        ("more", &["Comments & Forms", "Subset"], &["Reverse pages", "Print as image"]),
    ];
    for (group, radios, others) in groups {
        if group != "pages" {
            assert!(radios.iter().all(|name| h.query_by_role_and_label(Role::RadioGroup, name).is_none()), "{group} starts closed");
            h.action(&format!("fold.{group}"));
        }
        h.run_steps(2);
        for name in radios {
            let row = h.get_by_role_and_label(Role::RadioGroup, name);
            let options: Vec<_> = row.query_all_by_role(Role::RadioButton).collect();
            assert!((2..=6).contains(&options.len()), "{name}: {} options", options.len());
            assert!(options.iter().all(|option| option.accesskit_node().label().is_some_and(|label| !label.is_empty())), "{name}");
        }
        for name in others {
            assert!(h.query_all_by_label(name).next().is_some(), "{group} has {name}");
        }
    }
}

/// From and To count pages as the pager does, whatever their labels; a first page after the last, or a page past the end,
/// is said beside them and Print says why it is off.
#[test]
fn pages_from_one_to_another_print_and_a_wrong_pair_is_explained() {
    let mut h = opened(12);
    assert_eq!((h.state().print_draft.first_page, h.state().print_draft.last_page), (1, 12), "the whole document to start with");
    h.set("first_page", json!(3));
    h.set("last_page", json!(5));
    assert_eq!(pages_of(&h, 12), Ok(vec![2, 3, 4]));
    assert_eq!(h.pager(), (1, 3));
    h.get_by_label("1 / 3");

    h.set("first_page", json!(9));
    let why = "The first page comes after the last one.";
    let said = h.query_all_by_label_contains(why).next().expect("the reason stands in the dialog").rect();
    let field = h.get_by_role_and_label(Role::SpinButton, "Last page").rect();
    assert!(said.top() >= field.bottom() && said.top() - field.bottom() < 90.0, "right under the pages: {said:?} {field:?}");
    let print = shown_button(&h, "Print");
    assert!(print.accesskit_node().is_disabled());
    print.hover();
    h.run_steps(40);
    assert!(h.query_all_by_label_contains(why).count() > 1, "the disabled button's tooltip says why too");
    assert!(h.state_mut().print_now(&egui::Context::default()).is_err());
    h.set("last_page", json!(9));
    assert_eq!(pages_of(&h, 12), Ok(vec![8]), "one page");
    // The field holds what is typed inside the document; a number from elsewhere is refused with its reason.
    h.state_mut().print_draft.last_page = 40;
    assert!(pages_of(&h, 12).unwrap_err().contains("40"));
}

#[test]
fn a_page_range_takes_every_way_of_writing_it() {
    let mut h = opened(9);
    h.set("which", json!("range"));
    for (typed, pages) in [
        ("4", Some(vec![3])),
        ("2-4", Some(vec![1, 2, 3])),
        (" 1 , 3-4 , 9 ", Some(vec![0, 2, 3, 8])),
        ("8-", Some(vec![7, 8])),
        ("10", None),
        ("two", None),
        ("", Some((0..9).collect())),
    ] {
        h.set("range", json!(typed));
        assert_eq!(pages_of(&h, 9).ok(), pages, "{typed:?}");
        assert_eq!(shown_button(&h, "Print").accesskit_node().is_disabled(), pages.is_none(), "{typed:?}");
        assert_eq!(h.query_all_by_label("1 / 1").next().is_some(), typed == "4", "{typed:?}");
    }
}

/// A reason belongs beside the settings to blame; while their group is closed the preview says it.
#[test]
fn a_layout_that_cannot_print_says_so_in_its_group_or_the_preview() {
    let mut h = opened(8);
    h.set("duplex_ui", json!("long_edge"));
    h.set("handling", json!("multiple"));
    h.set("order", json!("cut_stack"));
    let why = "Cut and stack needs Two-sided: Off";
    let preview = h.get_by_label("Print preview image").rect();
    let said = h.get_by_label_contains(why).rect();
    assert!(preview.expand(1.0).contains_rect(said), "in the preview's place: {said:?} {preview:?}");
    h.action("fold.layout");
    let said = h.get_by_label_contains(why).rect();
    assert!(said.top() > preview.bottom(), "in the open group: {said:?}");
    h.set("duplex_ui", json!("off"));
    assert!(h.query_by_label_contains(why).is_none());
}

/// Which groups are open is kept while the app runs and across a restart; a name another version saved is left out.
#[test]
fn the_open_groups_are_remembered() {
    let mut h = opened(3);
    h.action("fold.layout");
    h.action("fold.pages");
    assert!(h.query_by_label("Print preview image").is_none(), "the preview folds with its group");
    h.reopen();
    assert_eq!(h.state().print_draft.open_groups, [PrintGroup::Layout]);
    let saved = h.state().settings_snapshot();
    let mut h = rig(3, move |app| app.apply_settings(&saved));
    h.open();
    assert_eq!(h.state().print_draft.open_groups, [PrintGroup::Layout]);
    let mut fresh = crate::support::apps::new_app();
    restore(&mut fresh, r#"{"print": {"open_groups": ["sides", "gone"]}}"#);
    assert_eq!(fresh.print_draft.open_groups, [PrintGroup::Sides]);
}

/// Opening and closing groups leaves the dialog as wide as it is, in both languages; a small window scrolls the cards, and
/// the buttons stay in sight.
#[test]
fn folding_keeps_the_width_and_the_buttons_in_sight() {
    for language in ["en", "zh-hans"] {
        let mut h = rig(12, move |app| app.set_option(&egui::Context::default(), "language", language).unwrap());
        h.open();
        h.settle();
        h.set_size(egui::vec2(1440.0, 900.0));
        h.run_steps(4);
        let width = dialog_rect(&h).width();
        for way in ["size", "multiple", "booklet", "poster", "label"] {
            h.set("handling", json!(way));
            for group in GROUPS {
                h.action(&format!("fold.{group}"));
                h.run_steps(2);
                assert_eq!(dialog_rect(&h).width(), width, "{language}: {way}, {group}");
            }
        }
        for group in ["pages", "paper", "layout", "sides", "more"] {
            if !h.state().print_draft.is_open(group_of(group)) {
                h.action(&format!("fold.{group}"));
            }
        }
        h.set_size(egui::vec2(1100.0, 700.0));
        h.run_steps(6);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1100.0, 700.0));
        assert!(screen.contains_rect(dialog_rect(&h)), "{language}: {:?}", dialog_rect(&h));
        // This host has no catalog for the component library, whose words stay English.
        for button in ["PDF", "Cancel", "Print"] {
            assert!(screen.contains_rect(shown_button(&h, button).rect()), "{language}: {button}");
        }
    }
}

fn group_of(id: &str) -> PrintGroup {
    PrintGroup::from_id(id).expect("a group of the dialog")
}

#[test]
fn enter_prints_and_escape_cancels() {
    let mut h = rig(2, |_| {});
    let jobs = record_spooler(&mut h);
    h.open();
    h.settle();
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(!h.is_open() && jobs.lock().unwrap().is_empty(), "Escape prints nothing");
    h.open();
    h.settle();
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    h.run_print();
    assert!(!h.is_open());
    assert_eq!(jobs.lock().unwrap().len(), 1);
}

/// The name of a preset is typed and saved with Enter, which prints nothing; the preset brings its settings back, is
/// kept across a restart and can be deleted.
#[test]
fn a_preset_is_named_with_enter_and_brings_its_settings_back() {
    let mut h = rig(4, |_| {});
    let jobs = record_spooler(&mut h);
    h.open();
    h.settle();
    assert_eq!(h.listed()["preset"], "default");
    h.set("color_mode", json!("grayscale"));
    h.set("subset", json!("odd"));
    assert_eq!(h.listed()["preset"], "none", "no preset has these settings");
    h.set("preset", json!("save"));
    assert!(shown_button(&h, "Print").accesskit_node().is_disabled(), "Print waits for the name");
    let name = h.get_by_role_and_label(Role::TextInput, "Preset name");
    name.click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, "Preset name").type_text("Grey, odd");
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    h.run_print();
    assert!(h.is_open() && jobs.lock().unwrap().is_empty(), "Enter saved the preset and printed nothing");
    assert_eq!(h.listed()["preset"], "preset.Grey, odd");
    h.set("preset", json!("default"));
    assert!(!h.state().print_draft.grayscale && h.state().print_draft.subset == Subset::All);

    let saved = h.state().settings_snapshot();
    let mut h = rig(4, move |app| app.apply_settings(&saved));
    h.open();
    h.settle();
    h.set("preset", json!("preset.Grey, odd"));
    assert!(h.state().print_draft.grayscale && h.state().print_draft.subset == Subset::Odd);
    h.set("preset", json!("delete"));
    assert!(h.state().print_draft.presets.is_empty());
    assert!(h.state().print_draft.grayscale, "the settings stay as they are");
}

/// "Save as preset" brings up the name with the cursor in it: it is typed without a press on the field first.
#[test]
fn the_name_of_a_new_preset_is_typed_at_once() {
    let mut h = opened(4);
    h.set("color_mode", json!("grayscale"));
    h.set("preset", json!("save"));
    h.run_steps(2);
    assert!(h.get_by_role_and_label(Role::TextInput, "Preset name").accesskit_node().is_focused(), "the cursor is in the name");
    h.event(egui::Event::Text("Grey".into()));
    h.run_steps(2);
    assert_eq!(h.state().print_draft.preset_name.as_deref(), Some("Grey"));
}

/// The PDF menu saves without changing the printer; a cancelled pick leaves the dialog as it was.
#[test]
fn the_pdf_menu_saves_a_pdf_and_keeps_the_printer() {
    let mut h = rig(3, |_| {});
    let jobs = record_spooler(&mut h);
    h.open();
    h.settle();
    h.set("which", json!("current"));
    shown_button(&h, "PDF").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::MenuItem, "Save as PDF…").click();
    h.run_steps(4);
    assert!(!h.is_open(), "a saved PDF is the job done");
    let doc = halopdf_cos::Document::open(h.saved(0)).unwrap();
    assert_eq!(halopdf_model::pages(&doc).len(), 1);
    assert!(jobs.lock().unwrap().is_empty(), "nothing went to the printer");
    assert_eq!(h.state().print_draft.printer.as_deref(), Some("Office"));

    let mut h = rig_on(halopdf_host::ScriptedFiles::answering([halopdf_host::Picked::Unavailable("no picker".into())]), |app| {
        app.open_bytes(&egui::Context::default(), "form.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
    });
    list_printers(&mut h, &["Office"]);
    h.open();
    h.settle();
    h.action("pdf.save");
    let id = h.state().dialogs.open_dialogs().last().unwrap().id;
    assert!(matches!(h.state().dialogs.held_state(id), Some(HeldOk::Refused(_))), "why it was not saved is shown");
}

/// Open in Preview hands the print-ready PDF over as a file only this user can read; what goes wrong is shown and keeps
/// the dialog open.
#[cfg(target_os = "macos")]
#[test]
fn open_in_preview_hands_over_the_print_ready_pdf() {
    use std::os::unix::fs::PermissionsExt as _;
    let mut h = opened(4);
    h.set("which", json!("current"));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    h.state_mut().preview_opener = Some(Arc::new(move |path| {
        let folder = std::fs::metadata(path.parent().unwrap()).unwrap().permissions().mode();
        log.lock().unwrap().push((path.to_path_buf(), std::fs::read(path).unwrap(), folder & 0o077));
        Ok(())
    }));
    h.action("pdf.preview");
    h.run_steps(3);
    assert!(!h.is_open());
    let (path, bytes, others) = seen.lock().unwrap().pop().expect("Preview got a file");
    assert_eq!(path.file_name().unwrap(), "report (print).pdf");
    assert_eq!(others, 0, "no other user can read it");
    assert_eq!(halopdf_model::pages(&halopdf_cos::Document::open(Arc::new(bytes)).unwrap()).len(), 1);
    drop(h);
    assert!(!path.exists(), "the file goes with the app");

    let mut h = opened(1);
    h.state_mut().preview_opener = Some(Arc::new(|_| Err("no such app".into())));
    h.action("pdf.preview");
    h.run_steps(3);
    assert!(h.is_open());
    h.get_by_label_contains("no such app");
}

/// The keys of the dialog: Tab goes from the top down and from left to right.
#[test]
fn tab_goes_down_the_dialog() {
    let mut h = opened(3);
    let mut places: Vec<egui::Pos2> = Vec::new();
    // Up to the printer list, the first stop, then once through the dialog.
    shown_button(&h, "Print").focus();
    h.run_steps(2);
    for _ in 0..40 {
        h.key_press(egui::Key::Tab);
        h.run_steps(2);
        let focused = h.get_by(|node| node.is_focused());
        let at = focused.rect().min;
        if places.first() == Some(&at) {
            break;
        }
        places.push(at);
    }
    assert!(places.len() > 8, "{places:?}");
    // The preview's column comes before the pages beside it; every other stop is lower than, or right of, the last.
    let back: Vec<_> = places.windows(2).filter(|pair| pair[1].y + 4.0 < pair[0].y).collect();
    assert!(back.len() <= 1, "Tab goes back up {} times: {places:?}", back.len());
}
