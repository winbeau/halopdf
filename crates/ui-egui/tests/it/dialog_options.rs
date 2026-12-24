//! What the dialogs built from parameters ask for: every value and every choice they had before they were laid out as
//! Word's are, by the names automation and the remembered values know them by. And how they behave in common: Enter,
//! Escape, the line that says why the default button is off, and tabs that keep the dialog's size.

use crate::support::AppHarness as _;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use halopdf_ui_egui::HaloPdfApp;
use serde_json::{Value, json};

type App = Harness<'static, HaloPdfApp>;

/// A value of a dialog and the choices it takes; a value that is no choice has none.
type Row = (&'static str, &'static [&'static str]);

const PAGES: Row = ("pages", &[]);
const RANGE: Row = ("range", &[]);

/// The dialogs, by the name `set_option` or the command that opens them, with their values.
const DIALOGS: &[(&str, &[Row])] = &[
    ("export-image", &[("dpi", &["72", "96", "150", "300", "600"]), ("format", &["png", "jpeg", "tiff"]), ("quality", &[]), PAGES]),
    ("export-text", &[PAGES]),
    ("export-all-images", &[("min", &["0", "16", "32", "64", "128", "256"]), PAGES]),
    ("page.extract", &[PAGES, ("name", &[]), ("delete", &[]), ("separate", &[])]),
    ("page.rotate_dialog", &[("direction", &["90", "270", "180"]), PAGES, ("orientation", &["both", "landscape", "portrait"])]),
    (
        "number-pages",
        &[
            ("from", &[]),
            ("to", &[]),
            ("style", &["decimal", "lower_roman", "upper_roman", "lower_alpha", "upper_alpha", "none"]),
            ("prefix", &[]),
            ("start", &[]),
        ],
    ),
    (
        "page-boxes",
        &[
            ("box", &["crop", "trim", "bleed", "art", "media"]),
            ("unit", &["in", "mm", "cm", "pt"]),
            ("top", &[]),
            ("bottom", &[]),
            ("left", &[]),
            ("right", &[]),
            RANGE,
        ],
    ),
    ("page-properties", &[("tab_order", &["row", "column", "structure", "annotations"])]),
    (
        "header-footer",
        &[
            ("font", &["helvetica", "times", "courier"]),
            ("hf.size", &[]),
            ("hf.underline", &[]),
            ("marks.hf.colour", &[]),
            ("hf.margin.0", &[]),
            ("hf.margin.1", &[]),
            ("hf.margin.2", &[]),
            ("hf.margin.3", &[]),
            ("hf.text.0", &[]),
            ("hf.text.1", &[]),
            ("hf.text.2", &[]),
            ("hf.text.3", &[]),
            ("hf.text.4", &[]),
            ("hf.text.5", &[]),
            ("page_format", &["0", "1", "2", "3", "4"]),
            ("date_format", &["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10"]),
            ("hf.start", &[]),
            ("shrink", &[]),
            RANGE,
        ],
    ),
    (
        "watermark",
        &[
            ("source", &["text", "file"]),
            ("file.path", &[]),
            ("file.page", &[]),
            ("file.scale", &[]),
            ("wm.text", &[]),
            ("wm.fit", &[]),
            ("wm.size", &[]),
            ("marks.wm.colour", &[]),
            ("wm.rotation", &[]),
            ("wm.opacity", &[]),
            ("wm.behind", &["behind", "above"]),
            ("wm.offset.0", &[]),
            ("wm.offset.1", &[]),
            RANGE,
        ],
    ),
    (
        "background",
        &[
            ("source", &["colour", "file"]),
            ("marks.bg.colour", &[]),
            ("file.path", &[]),
            ("file.page", &[]),
            ("file.scale", &[]),
            ("bg.opacity", &[]),
            ("replace_backdrop", &[]),
            RANGE,
        ],
    ),
    (
        "printer-marks",
        &[
            ("trim", &[]),
            ("bleed", &[]),
            ("registration", &[]),
            ("color_bars", &[]),
            ("page_info", &[]),
            ("line_weight", &[]),
            ("make_room", &[]),
            ("room", &[]),
            RANGE,
        ],
    ),
    ("convert-colours", &[("target", &["gray", "rgb", "cmyk"]), ("preserve_black", &[]), ("images", &[]), ("annotations", &[]), RANGE]),
    ("fix-hairlines", &[("narrower", &[]), ("width", &[]), ("type3", &[]), ("patterns", &[]), RANGE]),
    (
        "edit.bates_files",
        &[
            ("files", &[]),
            ("prefix", &[]),
            ("start", &[]),
            ("digits", &[]),
            ("suffix", &[]),
            ("position", &["0", "1", "2", "3", "4", "5"]),
            ("ending", &[]),
            ("place", &["beside", "folder"]),
        ],
    ),
    (
        "recognize-text",
        &[
            PAGES,
            ("language", &["en"]),
            ("strategy", &["primary", "confidence", "rover"]),
            ("engine", &[]),
            ("output_mode", &[]),
            ("dpi", &["600", "300", "150", "72"]),
            ("text_pages", &[]),
            ("auto_rotate", &[]),
            ("deskew", &[]),
            ("denoise", &[]),
            ("binarize", &[]),
            ("skip_text_pages", &[]),
            ("skip_text_files", &[]),
            ("force_ocr", &[]),
            ("output_folder", &[]),
        ],
    ),
    ("enhance-scan", &[PAGES, ("level", &[]), ("edge_shadows", &[]), ("despeckle", &[])]),
    ("compare-files", &[("old", &[]), PAGES]),
    ("accessibility-options", &[("create_report", &[]), RANGE, ("category", &["Document"]), ("show_dialog", &[])]),
    (
        "optimize",
        &[
            ("preset", &["standard", "mobile", "custom"]),
            ("compatibility", &[]),
            ("merge_fragments", &[]),
            ("color.downsample", &[]),
            ("color.target_ppi", &[]),
            ("color.above_ppi", &[]),
            ("color.compression", &["jpeg", "flate", "retain"]),
            ("color.quality", &[]),
            ("gray.compression", &["jpeg", "flate", "retain"]),
            ("mono.downsample", &[]),
            ("mono.compression", &["ccitt", "jbig2", "retain"]),
            ("linksactionsscripts", &[]),
            ("discard_alternate_images", &[]),
            ("discard_thumbnails", &[]),
            ("discard_tags", &[]),
            ("discard_search_index", &[]),
            ("discard_print_settings", &[]),
            ("discard_form_actions", &[]),
            ("bookmarks", &[]),
            ("formfields", &[]),
            ("hiddenlayers", &[]),
            ("comments", &[]),
            ("metadata", &[]),
            ("attachments", &[]),
            ("discard_external_refs", &[]),
            ("privatedata", &[]),
            ("hiddentext", &[]),
            ("flate_unencoded", &[]),
            ("lzw_to_flate", &[]),
            ("remove_invalid_links", &[]),
            ("remove_unreferenced_dests", &[]),
            ("object_streams", &[]),
            ("unused_objects", &[]),
        ],
    ),
    (
        "properties",
        &[
            ("navigation", &["page-only", "bookmarks", "pages", "attachments", "layers"]),
            ("layout", &["default", "single", "single-continuous", "two-up", "two-up-continuous", "two-up-cover", "two-up-continuous-cover"]),
            ("magnification", &["default", "actual", "fit-page", "fit-width", "fit-height", "fit-visible", "percent:25", "percent:200"]),
            ("page", &[]),
            ("fit_window", &[]),
            ("center_window", &[]),
            ("full_screen", &[]),
            ("display_title", &["file", "title"]),
            ("hide_menubar", &[]),
            ("hide_toolbar", &[]),
            ("hide_window_ui", &[]),
            ("custom", &[]),
            ("binding", &["left", "right"]),
            ("language", &[]),
        ],
    ),
];

fn harness() -> App {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::support::apps::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "report.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
        app
    });
    h.run_steps(4);
    h
}

/// Opens the dialog `name`: a command, when it has a dot, or a name of the option `dialog`.
fn open(h: &mut App, name: &str) {
    if name.contains('.') {
        h.execute(name);
    } else {
        h.set_option("dialog", name).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    h.run_steps(4);
}

fn fields(h: &App, name: &str) -> Value {
    let open = h.state().dialogs.open_dialogs();
    open.last().and_then(|dialog| dialog.fields.clone()).unwrap_or_else(|| panic!("{name} is not open"))
}

fn set(h: &mut App, key: &str, value: Value) -> Result<(), String> {
    let ctx = h.ctx.clone();
    let id = h.state().dialogs.open_dialogs().last().ok_or("no dialog is open")?.id;
    h.state_mut().dialogs.set_json_field(&ctx, id, key, value).map_err(|e| e.to_string())
}

#[test]
fn every_value_and_every_choice_is_still_there() {
    let mut lost = Vec::new();
    for (name, rows) in DIALOGS {
        let mut h = harness();
        open(&mut h, name);
        let held = fields(&h, name);
        for (key, choices) in *rows {
            if held.get(*key).is_none() && *key != "source" {
                lost.push(format!("{name}: {key}"));
            }
            for choice in *choices {
                if let Err(e) = set(&mut h, key, json!(choice)) {
                    lost.push(format!("{name}: {key} = {choice}: {e}"));
                }
            }
            // A row the dialog draws itself holds whatever automation gives it.
            if !choices.is_empty() && *key != "orientation" {
                assert!(set(&mut h, key, json!("no such choice")).is_err(), "{name}: {key} takes anything, so its choices prove nothing");
            }
        }
    }
    assert!(lost.is_empty(), "lost:\n{}", lost.join("\n"));
}

/// The default button says what it does; the dialogs whose title is their action are no exception.
#[test]
fn no_dialog_answers_with_ok() {
    for (name, _) in DIALOGS {
        let mut h = harness();
        open(&mut h, name);
        let dialog = h.get_by_role(Role::Dialog);
        assert!(dialog.query_by_role_and_label(Role::Button, "OK").is_none(), "{name} has a button that only says OK");
    }
}

/// Escape closes each dialog and changes nothing.
#[test]
fn escape_closes_each_dialog_and_changes_nothing() {
    for (name, _) in DIALOGS {
        let mut h = harness();
        open(&mut h, name);
        assert!(!h.state().dialogs.open_dialogs().is_empty(), "{name} opens");
        h.key_press(egui::Key::Escape);
        h.run_steps(4);
        assert!(h.state().dialogs.open_dialogs().is_empty(), "Escape closes {name}");
        let app = h.state();
        assert!(!app.session.get(app.views[0].id).unwrap().dirty, "{name} changed the document");
    }
}

/// While the default button is off, the dialog says why in a line over the buttons; the line then says what the button
/// will do, and the buttons stay where they were.
#[test]
fn a_dialog_says_why_its_default_button_is_off() {
    let mut h = harness();
    open(&mut h, "watermark");
    fn button(h: &App) -> egui_kittest::Node<'_> {
        h.get_by_role(Role::Dialog).get_by_role_and_label(Role::Button, "Add")
    }
    assert!(button(&h).accesskit_node().is_disabled());
    h.get_by_label("Type the watermark's text.");
    let before = button(&h).rect();
    set(&mut h, "wm.text", json!("DRAFT")).unwrap();
    h.run_steps(4);
    assert!(!button(&h).accesskit_node().is_disabled());
    assert!(h.query_by_label("Type the watermark's text.").is_none(), "the reason goes with the fault");
    assert_eq!(button(&h).rect(), before, "the button stays under the pointer");
}

/// Once a dialog has opened it stays as it is until something is done to it: nothing in it moves from frame to frame.
#[test]
fn an_open_dialog_stands_still() {
    let mut moving = Vec::new();
    for name in DIALOGS.iter().map(|(name, _)| *name).chain(["split", "protect", "merge", "word-count", "pdfa", "document-js", "action-wizard"]) {
        let mut h = harness();
        open(&mut h, name);
        h.run_steps(8);
        let mut rects = Vec::new();
        for _ in 0..6 {
            rects.push(h.get_by_role(Role::Dialog).rect());
            h.run_steps(1);
        }
        rects.dedup();
        if rects.len() > 1 {
            moving.push(format!("{name}: {rects:?}"));
        }
    }
    assert!(moving.is_empty(), "{}", moving.join("\n"));
}

/// A dialog with tabs is as large on one as on another.
#[test]
fn tabs_do_not_resize_their_dialog() {
    for (name, tabs) in [
        ("properties", &["Description", "Initial View", "Security", "Fonts", "Custom", "Advanced", "Space Audit"][..]),
        ("optimize", &["Color Images", "Grayscale Images", "Monochrome Images", "Discard Objects", "Discard User Data", "Clean Up"][..]),
    ] {
        let mut h = harness();
        open(&mut h, name);
        let mut sizes = Vec::new();
        for tab in tabs {
            h.get_by_role(Role::Dialog).get_by_role_and_label(Role::Tab, tab).click();
            h.run_steps(4);
            sizes.push(h.get_by_role(Role::Dialog).rect().size());
        }
        assert!(sizes.iter().all(|size| (*size - sizes[0]).length() < 1.0), "{name} changes its size: {sizes:?}");
    }
}
