//! Nothing on screen is left in English in a Chinese window: the tabs, the panels, the tools and the dialogs.

use std::collections::BTreeSet;

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use halopdf_system_print::ui::HostedPrint;
use halopdf_ui_egui::HaloPdfApp;

use crate::support::AppHarness as _;
use crate::support::{skip_without_catalogs, skip_without_glyphs};

type App = Harness<'static, HaloPdfApp>;

/// Names that are the same in every language: products, formats, engines, fonts, keys, units, standards and themes; and
/// what the document itself says.
const NAMES: &[&str] = &[
    "HaloPDF",
    "PdfCraft",
    "PDF",
    "Microsoft Word",
    "Word",
    "Excel",
    "PowerPoint",
    "PPT",
    "HTML",
    "RTF",
    "CSV",
    "XML",
    "FDF",
    "JPEG",
    "PNG",
    "TIFF",
    "PostScript",
    "EPS",
    "JavaScript",
    "GitHub",
    "Tesseract",
    "OCR",
    "Unicode",
    "XMP",
    "ICC",
    "RGB",
    "CMYK",
    "http",
    "https",
    ".docx",
    ".xlsx",
    ".rtf",
    "Shift",
    "Ctrl",
    "Alt",
    "Tab",
    "Enter",
    "Escape",
    "Esc",
    ".pptx",
    "i、ii、iii",
    "Backspace",
    "Delete",
    "macOS",
    "Bates",
    "DPI",
    "dpi",
    "ppi",
    "Type 3",
    "en-US",
    "Inter",
    "JetBrains Mono",
    "Dancing Script",
    "Helvetica",
    "Rust",
    "MIT",
    "Apache",
    "OFL",
    "ISC",
    "Lucide",
    "Fluent UI System Icons",
    "egui",
    "hayro",
    "Adwaita",
    "ArtCraft",
    "Breeze",
    "Classic",
    "Graphite",
    "Pro Light Gray",
    "Pro",
    "Soft",
    "Solarized Dark",
    "Studio",
    "report.pdf",
    "signed.pdf",
    "Command",
    "URL",
    "event.value",
    "agree",
    "city",
    "country",
    "size",
    "Your name",
    "name",
    // What a signature and its certificate say.
    "Ada Lovelace",
    "Grace Hopper",
    "Test Signer RSA",
    "PrintCraft Tests",
    "OpenSSL",
    "Oracle fixture",
    "Adobe",
    "RSA",
    "SHA",
    "ECDSA",
    "UTC",
    ".pfx",
    "U.S. FOIA",
    "U.S. Privacy Act",
    "Canada",
    "France",
    "Received.png",
    "{time}",
    "{date}",
    "{seq}",
    "{row}",
    "{col}",
];

fn harness() -> App {
    let mut h = Harness::builder().with_size(egui::vec2(1600.0, 1000.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::support::apps::new_app();
        app.set_option(&egui::Context::default(), "language", "zh-hans").unwrap();
        app.set_option(&egui::Context::default(), "author", "Ada Lovelace").unwrap();
        app.open_bytes(&egui::Context::default(), "report.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
        app
    });
    h.run_steps(6);
    h
}

/// The texts on screen, and the names and hints of what is, that hold an English word.
fn english(h: &App) -> BTreeSet<String> {
    let said = h.query_all_by(|_| true).flat_map(|n| {
        let node = n.accesskit_node();
        [node.label(), node.description(), node.placeholder().map(str::to_owned)]
    });
    said.flatten()
        .filter(|text| {
            // The tools' hints end with the id their command has in scripts, date patterns are letters to type, and a stamp
            // is written on the page as it is.
            let text = text.rsplit_once(" — ").filter(|(_, id)| id.contains('.') && !id.contains(' ')).map_or(text.as_str(), |(text, _)| text);
            if text.contains("yyyy") || text.chars().all(|c| c.is_ascii_uppercase() || c == ' ') {
                return false;
            }
            let left = NAMES.iter().fold(text.to_owned(), |left, name| left.replace(name, " "));
            left.split(|c: char| !c.is_ascii_alphabetic()).any(|word| word.len() > 2)
        })
        .collect()
}

#[test]
fn a_chinese_window_shows_no_english() {
    let name = "a_chinese_window_shows_no_english";
    if skip_without_catalogs(name) || skip_without_glyphs(name, "zh-hans", "") {
        return;
    }
    let mut h = harness();
    let mut found: BTreeSet<(String, String)> = BTreeSet::new();
    let mut look = |h: &mut App, place: &str| {
        h.run_steps(6);
        found.extend(english(h).into_iter().map(|text| (text, place.to_owned())));
    };
    for tab in ["home", "insert", "draw", "layout", "forms", "review", "convert", "view"] {
        h.set_option("ribbon-tab", tab).unwrap();
        look(&mut h, tab);
    }
    for panel in ["comments", "bookmarks", "pages", "fields", "layers", "attachments", "signatures", "accessibility", "tags", "search", "compare"] {
        h.set_option("panel", panel).unwrap();
        look(&mut h, panel);
    }
    h.set_option("panel", "none").unwrap();
    for group in halopdf_engine::catalog::TOOL_GROUPS {
        h.set_option("tool", group.id).unwrap();
        look(&mut h, group.id);
    }
    h.set_option("left", "closed").unwrap();
    for dialog in [
        "properties",
        "security",
        "fonts",
        "custom",
        "advanced",
        "space-audit",
        "shortcuts",
        "guide",
        "split",
        "protect",
        "page-boxes",
        "header-footer",
        "watermark",
        "background",
        "printer-marks",
        "export-image",
        "word-count",
        "export-text",
        "accessibility-options",
        "recognize-text",
        "enhance-scan",
        "document-js",
        "preferences",
        "compare-files",
        "action-wizard",
        "pdfa",
        "optimize",
        "number-pages",
        "convert-colours",
        "fix-hairlines",
        "page-properties",
        "merge",
        "about",
    ] {
        h.set_option("dialog", dialog).unwrap_or_else(|e| panic!("{dialog}: {e}"));
        look(&mut h, dialog);
        h.set_option("dialog", "none").unwrap();
        h.run_steps(3);
    }
    for command in ["print.dialog", "redact.search", "redact.properties", "edit.bates_files", "page.rotate_dialog", "page.insert", "view.palette"] {
        h.execute(command);
        look(&mut h, command);
        h.set_option("dialog", "none").unwrap();
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
    }
    for page in ["general", "appearance", "language", "view", "edit", "comment", "fill", "print"] {
        h.state_mut().open_preferences_at(page);
        look(&mut h, &format!("preferences, {page}"));
        h.set_option("dialog", "none").unwrap();
        h.run_steps(3);
    }
    // The dialogs the tools open, each in a window of its own.
    for dialog in crate::tool_dialogs::LOOKS {
        let mut h = harness();
        crate::tool_dialogs::show(&mut h, dialog);
        look(&mut h, dialog.name);
    }
    // The find bar with its Replace row, and the pane of a signed document.
    h.execute("edit.find");
    look(&mut h, "find bar");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    // The Print dialog with every group open, laid out in each way, and with what it says of a page range that is wrong.
    h.execute("print.dialog");
    h.run_steps(3);
    for group in ["paper", "layout", "sides", "more"] {
        h.state_mut().dialogs.get_mut::<HostedPrint>().expect("Print is open").requests_mut().request_action(format!("fold.{group}"));
        h.run_steps(3);
    }
    let ctx = h.ctx.clone();
    for (field, value) in [
        ("handling", "poster"),
        ("handling", "multiple"),
        ("order", "cut_stack"),
        ("handling", "booklet"),
        ("handling", "label"),
        ("handling", "size"),
        ("size", "custom"),
        ("which", "range"),
        ("range", "7-9"),
        ("preset", "save"),
    ] {
        let id = h.state().dialogs.open_dialogs().last().expect("Print is open").id;
        h.state_mut().dialogs.set_json_field(&ctx, id, field, value.into()).unwrap_or_else(|e| panic!("{field}: {e}"));
        look(&mut h, &format!("print, {field} {value}"));
    }
    h.set_option("dialog", "none").unwrap();
    h.run_steps(3);
    // Home, with files of Chinese names, a pinned tool and each of its lists.
    h.state_mut().recent = vec![halopdf_ui_egui::RecentFile {
        name: "报告".into(),
        path: "/文档/报告".into(),
        pages: 3,
        size: 100,
        opened: Some(1_700_000_000),
        favorite: true,
    }];
    h.state_mut().pinned_tools = vec!["edit".into()];
    h.state_mut().active = None;
    for tab in [halopdf_ui_egui::HomeTab::Recent, halopdf_ui_egui::HomeTab::Favourites, halopdf_ui_egui::HomeTab::Folders] {
        h.state_mut().home.tab = tab;
        look(&mut h, "home page");
    }
    h.state_mut().home.tab = halopdf_ui_egui::HomeTab::Recent;
    h.state_mut().home.filter = "无".into();
    look(&mut h, "home filtered");

    let mut seen = BTreeSet::new();
    let left: Vec<String> = found.iter().filter(|(text, _)| seen.insert(text.clone())).map(|(text, place)| format!("{place}\t{text:?}")).collect();
    assert!(left.is_empty(), "{} texts in English:\n{}", left.len(), left.join("\n"));
}
