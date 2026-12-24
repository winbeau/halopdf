//! Pictures of the dialogs in the real shell, for looking at their layout: one run draws every scene asked for in every
//! language, theme and window size asked for.
//!
//! ```text
//! cargo run -p halopdf-ui-egui --example dialog_shots -- <out folder> <file.pdf> [--langs zh-Hans,en]
//!     [--themes light,dark] [--sizes 1440x900,1100x700] [--scenes print,prefs-view,rest,…] [--crop on]
//! cargo run -p halopdf-ui-egui --example dialog_shots -- sheet <out.png> <columns> <picture.png>…
//! ```
//! `--crop on` keeps the dialog and a margin round it. The scene `rest` stands for every dialog but Print, Preferences
//! and About; those take their other files from the folder of `file.pdf`. `sheet` puts pictures on one, at half their
//! size. The printers are made up, so none of this computer's is shown.

use std::sync::Arc;

use craft::print::ui::HostedPrint;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use halopdf_engine::print::spool;
use halopdf_ui_egui::HaloPdfApp;
use serde_json::{Value, json};

mod support;

type Shell = Harness<'static, HaloPdfApp>;

/// What the scenes of the Print dialog do in it: fields set as automation sets them, and buttons pressed by their action.
enum Step {
    Set(&'static str, Value),
    Do(&'static str),
}

/// The scenes: their names, and how each is reached.
const SCENES: [&str; 19] = [
    "print",
    "print-paper",
    "print-layout",
    "print-booklet",
    "print-sides",
    "print-more",
    "print-all",
    "print-error",
    "print-preset",
    "print-no-printer",
    "prefs",
    "prefs-search",
    "prefs-general",
    "prefs-appearance",
    "prefs-language",
    "prefs-view",
    "prefs-edit",
    "prefs-comment",
    "prefs-fill",
];
const MORE_SCENES: [&str; 2] = ["prefs-print", "about"];

/// What is done to a dialog of [`REST`] once it is open.
enum Act {
    /// Presses the control with this name, given in English.
    Press(&'static str),
    /// Sets a value of a dialog with parameters, as automation does.
    Value(&'static str, Value),
    /// Types into the field with the focus.
    Type(&'static str),
}

/// How a scene of [`REST`] comes up.
enum Opens {
    Named(&'static str),
    Command(&'static str),
    /// By closing a document with changes.
    Closing,
    /// By opening the file, which needs a password.
    Opening,
    /// From the menu of the document's tab.
    Renaming,
    /// By choosing the file to replace pages with.
    Replacing,
}

/// A dialog that is not Print, Preferences or About.
struct Rest {
    name: &'static str,
    /// The file it is opened over; `None` for the one named on the command line.
    file: Option<&'static str>,
    opens: Opens,
    acts: Vec<Act>,
}

/// The files the scenes take beside the one named on the command line: one with comments, one with a form, one with
/// tagged figures, one that needs a password, and an older version to compare with.
const COMMENTS: &str = "带批注的报告.pdf";
const FORM: &str = "登记表.pdf";
const FIGURES: &str = "带图的报告.pdf";
const LOCKED: &str = "加密文件.pdf";
const OLDER: &str = "去年的报告.pdf";

/// The scenes of every other dialog, the ones used most first.
fn rest() -> Vec<Rest> {
    use Act::{Press, Type, Value};
    use Opens::{Closing, Command, Named, Opening, Renaming, Replacing};
    let scene = |name, opens| Rest { name, file: None, opens, acts: Vec::new() };
    let acting = |name, opens, acts| Rest { name, file: None, opens, acts };
    vec![
        scene("protect", Named("protect")),
        acting("protect-advanced", Named("protect"), vec![Press("Advanced Options")]),
        acting("protect-both", Named("protect"), vec![Press("Advanced Options"), Press("Restrict editing and printing of the document")]),
        scene("properties", Named("properties")),
        scene("properties-security", Named("security")),
        scene("properties-fonts", Named("fonts")),
        scene("properties-custom", Named("custom")),
        scene("properties-advanced", Named("advanced")),
        acting("properties-initial-view", Named("properties"), vec![Press("Initial View")]),
        scene("export-image", Named("export-image")),
        acting("export-image-jpeg", Named("export-image"), vec![Value("format", json!("jpeg"))]),
        scene("export-text", Named("export-text")),
        scene("export-all-images", Named("export-all-images")),
        scene("optimize", Named("optimize")),
        scene("space-audit", Named("space-audit")),
        scene("merge", Named("merge")),
        acting("merge-files", Named("merge"), vec![Press("Add open files")]),
        scene("header-footer", Named("header-footer")),
        scene("watermark", Named("watermark")),
        scene("background", Named("background")),
        scene("insert", Command("page.insert")),
        scene("insert-blank", Command("page.insert_blank")),
        scene("extract", Command("page.extract")),
        acting("extract-wrong", Command("page.extract"), vec![Value("pages", json!("7-9"))]),
        scene("split", Named("split")),
        acting("split-ranges", Named("split"), vec![Press("Page ranges")]),
        acting("split-file", Named("split"), vec![Press("File")]),
        scene("replace", Replacing),
        scene("rename", Renaming),
        acting("rename-wrong", Renaming, vec![Value("name", json!("报告?"))]),
        scene("rotate", Command("page.rotate_dialog")),
        scene("number-pages", Named("number-pages")),
        scene("page-boxes", Named("page-boxes")),
        scene("page-properties", Named("page-properties")),
        scene("recognize-text", Named("recognize-text")),
        scene("enhance-scan", Named("enhance-scan")),
        scene("compare-files", Named("compare-files")),
        Rest { name: "comment-props", file: Some(COMMENTS), opens: Named("comment-props"), acts: Vec::new() },
        Rest { name: "comment-props-colour", file: Some(COMMENTS), opens: Named("comment-props"), acts: vec![Press("Colour")] },
        Rest { name: "comment-props-general", file: Some(COMMENTS), opens: Named("comment-props"), acts: vec![Press("General")] },
        Rest { name: "summarize", file: Some(COMMENTS), opens: Command("comment.summarize"), acts: Vec::new() },
        scene("bookmark-styles", Command("bookmark.from_text_styles")),
        scene("close", Closing),
        scene("revert", Command("file.revert")),
        scene("delete-pages", Command("page.delete")),
        Rest { name: "alternate-text", file: Some(FIGURES), opens: Command("a11y.alt_text"), acts: Vec::new() },
        Rest { name: "password", file: Some(LOCKED), opens: Opening, acts: Vec::new() },
        Rest { name: "password-wrong", file: Some(LOCKED), opens: Opening, acts: vec![Type("1234"), Press("Open")] },
        scene("word-count", Named("word-count")),
        scene("pdfa", Named("pdfa")),
        scene("bates-files", Command("edit.bates_files")),
        scene("bates", Command("edit.bates")),
        scene("printer-marks", Named("printer-marks")),
        scene("convert-colours", Named("convert-colours")),
        scene("fix-hairlines", Named("fix-hairlines")),
        scene("accessibility-options", Named("accessibility-options")),
        scene("action-wizard", Named("action-wizard")),
        acting("action-new", Named("action-wizard"), vec![Type("归档"), Press("Create")]),
        scene("document-js", Named("document-js")),
        scene("shortcuts", Named("shortcuts")),
        scene("signature", Named("signature")),
        Rest { name: "field-properties", file: Some(FORM), opens: Named("field-properties:name"), acts: Vec::new() },
        scene("sign", Named("sign")),
        scene("redact-pages", Command("redact.pages")),
        scene("redact-properties", Command("redact.properties")),
        scene("redact-search", Command("redact.search")),
        scene("redact-hidden", Command("protect.remove_hidden")),
    ]
}

fn print_steps(scene: &str) -> Vec<Step> {
    use Step::{Do, Set};
    match scene {
        "print-paper" => vec![Do("fold.paper")],
        "print-layout" => vec![Do("fold.layout"), Set("size", json!("custom"))],
        "print-booklet" => vec![Do("fold.layout"), Set("handling", json!("booklet"))],
        "print-sides" => vec![Do("fold.sides"), Set("duplex_ui", json!("long_edge"))],
        "print-more" => vec![Do("fold.more"), Set("as_image", json!(true))],
        "print-all" => vec![Do("fold.paper"), Do("fold.layout"), Do("fold.sides"), Do("fold.more"), Set("handling", json!("multiple"))],
        "print-error" => vec![Set("which", json!("range")), Set("range", json!("3-99"))],
        "print-preset" => vec![Set("color_mode", json!("grayscale")), Set("preset", json!("save"))],
        _ => Vec::new(),
    }
}

fn settle(h: &mut Shell) {
    for _ in 0..200 {
        h.run_steps(2);
        if !h.state().render_pending() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    h.run_steps(4);
}

/// Opens `name`, a file in the folder of the document, and goes back to the document.
fn open_beside(h: &mut Shell, name: &str) -> Result<(), String> {
    let ctx = h.ctx.clone();
    let path = h.state().session.docs().first().and_then(|doc| doc.path.clone()).ok_or("the document has no file")?;
    let path = std::path::Path::new(&path).with_file_name(name);
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    h.state_mut().open_bytes(&ctx, name, Some(path.to_string_lossy().into_owned()), bytes)?;
    settle(h);
    h.state_mut().active = Some(0);
    settle(h);
    Ok(())
}

/// Opens the scene `rest` and does what it asks for. What can't be done is told, and the picture shows how far it came.
fn open_rest(h: &mut Shell, rest: &Rest) -> Result<(), String> {
    let ctx = h.ctx.clone();
    match rest.opens {
        Opens::Named("comment-props") => {
            // Not every comment has properties: the first that has.
            for index in 1..20 {
                h.state_mut().set_option(&ctx, "comment", &format!("1:{index}"))?;
                h.run_steps(2);
                h.state_mut().set_option(&ctx, "dialog", "comment-props")?;
                h.run_steps(2);
                if !h.state().dialogs.open_dialogs().is_empty() {
                    break;
                }
            }
        }
        Opens::Named(name) => {
            if name == "compare-files" {
                open_beside(h, OLDER)?;
            }
            h.state_mut().set_option(&ctx, "dialog", name)?;
        }
        Opens::Command(command) => {
            if command == "file.revert" {
                h.state_mut().execute(&ctx, "page.rotate");
                settle(h);
            }
            h.state_mut().execute(&ctx, command);
        }
        Opens::Closing => {
            h.state_mut().execute(&ctx, "page.rotate");
            settle(h);
            h.state_mut().request_close_tab(&ctx, 0);
        }
        Opens::Opening => {}
        Opens::Renaming => {
            open_beside(h, OLDER)?;
            let tab = h.query_all_by_role(Role::Tab).find(|tab| tab.accesskit_node().label().is_some_and(|name| name.ends_with(".pdf")));
            tab.ok_or("no document tab")?.click_secondary();
            settle(h);
            let said = halopdf_ui_egui::i18n::t("Rename…").to_owned();
            h.query_by_label(&said).ok_or("the tab's menu has no Rename")?.click();
        }
        Opens::Replacing => {
            let bytes = std::fs::read(h.state().session.docs().first().and_then(|doc| doc.path.clone()).ok_or("no file")?);
            h.state_mut().start_replace(&ctx, OLDER.to_owned(), bytes.map_err(|e| e.to_string())?);
        }
    }
    settle(h);
    for act in &rest.acts {
        match act {
            Act::Press(name) => {
                let said = halopdf_ui_egui::i18n::t(name).to_owned();
                let named = |node: &egui_kittest::Node<'_>| {
                    let node = node.accesskit_node();
                    [node.label(), node.value()].into_iter().flatten().any(|text| text.trim_end_matches('…') == said.trim_end_matches('…'))
                };
                let within = h.query_all_by_role(Role::Dialog).chain(h.query_all_by_role(Role::AlertDialog)).last();
                let found = within.and_then(|dialog| {
                    [Role::RadioButton, Role::CheckBox, Role::Tab, Role::DisclosureTriangle, Role::ColorWell, Role::Button]
                        .into_iter()
                        .flat_map(|role| dialog.query_all_by_role(role).collect::<Vec<_>>())
                        .find(named)
                });
                match found {
                    Some(node) => node.click(),
                    None => eprintln!("dialog_shots: {}: nothing is called “{said}”", rest.name),
                }
            }
            Act::Value(field, value) => {
                let id = h.state().dialogs.open_dialogs().last().map(|dialog| dialog.id).ok_or("no dialog is open")?;
                if let Err(e) = h.state_mut().dialogs.set_json_field(&ctx, id, field, value.clone()) {
                    eprintln!("dialog_shots: {}: {field}: {e}", rest.name);
                }
            }
            Act::Type(text) => h.event(egui::Event::Text((*text).to_owned())),
        }
        settle(h);
    }
    Ok(())
}

/// Puts `pictures` on one, in `columns` columns, each at half its size.
fn sheet(out: &str, columns: usize, pictures: &[String]) -> Result<(), String> {
    const GAP: u32 = 16;
    let mut placed = Vec::new();
    let (mut tops, mut widths) = (vec![GAP; columns.max(1)], vec![0_u32; columns.max(1)]);
    for (at, path) in pictures.iter().enumerate() {
        let image = craft_image_codecs::decode(&std::fs::read(path).map_err(|e| format!("{path}: {e}"))?).map_err(|e| format!("{path}: {e}"))?;
        let (w, h) = (image.width(), image.height());
        let samples = image.as_u8().ok_or("the picture is not of 8 bits")?;
        let whole = match image.layout() {
            craft_image_codecs::ChannelLayout::Rgba => image::RgbaImage::from_raw(w, h, samples.to_vec()),
            craft_image_codecs::ChannelLayout::Rgb => {
                image::RgbaImage::from_raw(w, h, samples.chunks(3).flat_map(|rgb| [rgb[0], rgb[1], rgb[2], 255]).collect())
            }
            other => return Err(format!("{path}: {other:?}")),
        }
        .ok_or("the picture's size is wrong")?;
        let half = image::imageops::resize(&whole, w / 2, h / 2, image::imageops::FilterType::Triangle);
        // Two columns are pairs, so they stay level; more are packed.
        let column = if columns == 2 { at % 2 } else { (0..tops.len()).min_by_key(|c| tops[*c]).unwrap_or(0) };
        let top = if columns == 2 && column == 0 { tops.iter().copied().max().unwrap_or(GAP) } else { tops[column] };
        let top = if columns == 2 && column == 1 { placed.last().map_or(top, |(_, last, _): &(usize, u32, image::RgbaImage)| *last) } else { top };
        tops[column] = top + half.height() + GAP;
        widths[column] = widths[column].max(half.width());
        placed.push((column, top, half));
    }
    let width = widths.iter().map(|w| w + GAP).sum::<u32>() + GAP;
    let height = tops.iter().copied().max().unwrap_or(GAP);
    let mut all = image::RgbaImage::from_pixel(width, height, image::Rgba([120, 120, 124, 255]));
    for (column, top, picture) in placed {
        let left = GAP + widths[..column].iter().map(|w| w + GAP).sum::<u32>();
        image::imageops::overlay(&mut all, &picture, i64::from(left), i64::from(top));
    }
    save(all, out)
}

fn open(h: &mut Shell, scene: &str) -> Result<(), String> {
    let ctx = h.ctx.clone();
    if scene.starts_with("print") {
        h.state_mut().execute(&ctx, "print.dialog");
        settle(h);
        for step in print_steps(scene) {
            match step {
                Step::Do(action) => {
                    let dialog = h.state_mut().dialogs.get_mut::<HostedPrint>().ok_or("the Print dialog is not open")?;
                    dialog.requests_mut().request_action(action.to_owned());
                }
                Step::Set(field, value) => {
                    let id = h.state().dialogs.open_dialogs().last().map(|dialog| dialog.id).ok_or("no dialog is open")?;
                    h.state_mut().dialogs.set_json_field(&ctx, id, field, value)?;
                }
            }
            h.run_steps(3);
        }
    } else if scene == "about" {
        h.state_mut().set_option(&ctx, "dialog", "about")?;
    } else if let Some(page) = scene.strip_prefix("prefs-").filter(|page| *page != "search") {
        h.state_mut().open_preferences_at(page);
    } else {
        h.state_mut().open_preferences();
        h.run_steps(4);
        if scene == "prefs-search" {
            let dialog = h.query_by_role(Role::Dialog).ok_or("Preferences is not open")?;
            let field = dialog.query_all_by_role(Role::TextInput).find(|field| !field.accesskit_node().is_hidden()).ok_or("no search field")?;
            field.click();
            h.run_steps(2);
            h.event(egui::Event::Text(if h.state().language == "en" { "page" } else { "页面" }.to_owned()));
        }
    }
    settle(h);
    Ok(())
}

fn printer(name: &str, default: bool) -> spool::Printer {
    spool::Printer { name: name.into(), default, two_sided: Some(true), description: String::new() }
}

fn shell(file: &str, lang: &str, theme: &str, size: egui::Vec2, printers: bool) -> Shell {
    let (file, lang, theme) = (file.to_owned(), lang.to_owned(), theme.to_owned());
    let mut h = Harness::builder().with_size(size).with_pixels_per_point(2.0).build_eframe(move |cc| {
        let spec = craft::ui::InstallSpec::new(craft::host::target::ShellInfo::default(), Arc::new(craft::window::system::NoWindows));
        craft::ui::shell::embed::install(&cc.egui_ctx, spec, &halopdf_ui_egui::fonts::ui_fonts(halopdf_ui_egui::i18n::Lang::EN))
            .expect("the runtime installs on a fresh context");
        let mut app = support::app(&cc.egui_ctx);
        let listed = if printers { vec![printer("Office LaserJet", true), printer("Studio Photo", false)] } else { Vec::new() };
        app.printer_source = Some(Arc::new(move || listed.clone()));
        app.printer_papers_source = Some(Arc::new(|_| Vec::new()));
        app.default_paper_source = Some(Arc::new(|_| Some(("A4".into(), (595.28, 841.89)))));
        app.set_units(Some(halopdf_ui_egui::units::Unit::Millimetres));
        // The author's name is this computer's user name until it is set.
        for (option, value) in [("language", lang.as_str()), ("theme", theme.as_str()), ("author", "Ada")] {
            if let Err(e) = app.set_option(&cc.egui_ctx, option, value) {
                eprintln!("dialog_shots: {option} {value}: {e}");
            }
        }
        let name = std::path::Path::new(&file).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if let Err(e) = app.open_bytes(&cc.egui_ctx, &name, Some(file.clone()), std::fs::read(&file).unwrap_or_default()) {
            eprintln!("dialog_shots: {file}: {e}");
        }
        app
    });
    settle(&mut h);
    h
}

fn draw(h: &mut Shell, out: &str, crop: bool) -> Result<(), String> {
    let mut image = h.render()?;
    if crop && let Some(dialog) = h.query_all_by_role(Role::Dialog).chain(h.query_all_by_role(Role::AlertDialog)).last() {
        let rect = dialog.rect().expand(24.0);
        let (x, y) = ((rect.left().max(0.0) * 2.0) as u32, (rect.top().max(0.0) * 2.0) as u32);
        let (w, height) = ((rect.width() * 2.0) as u32, (rect.height() * 2.0) as u32);
        image = image::imageops::crop_imm(&image, x, y, w.min(image.width() - x), height.min(image.height() - y)).to_image();
    }
    save(image, out)
}

fn save(image: image::RgbaImage, out: &str) -> Result<(), String> {
    let (w, height) = (image.width(), image.height());
    let picture =
        craft_image_codecs::Image::from_u8(w, height, craft_image_codecs::ChannelLayout::Rgba, image.into_raw()).map_err(|e| e.to_string())?;
    let png = craft_image_codecs::encode(&picture, craft_image_codecs::Format::Png, &craft_image_codecs::EncodeOptions::default());
    std::fs::write(out, png.map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    println!("{out} ({w}×{height})");
    Ok(())
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let usage = "usage: dialog_shots <out folder> <file.pdf> [--langs …] [--themes …] [--sizes …] [--scenes …] [--crop on]";
    let (folder, file) = (args.next().ok_or(usage)?, args.next().ok_or(usage)?);
    if folder == "sheet" {
        let columns = args.next().and_then(|n| n.parse().ok()).ok_or(usage)?;
        return sheet(&file, columns, &args.collect::<Vec<_>>());
    }
    let list = |text: &str| text.split(',').map(str::to_owned).collect::<Vec<_>>();
    let (mut langs, mut themes, mut sizes) = (list("zh-Hans"), list("light"), list("1440x900"));
    let mut scenes: Vec<String> = SCENES.iter().chain(&MORE_SCENES).map(|scene| (*scene).to_owned()).collect();
    let mut crop = false;
    while let Some(option) = args.next() {
        let value = args.next().ok_or(usage)?;
        match option.as_str() {
            "--langs" => langs = list(&value),
            "--themes" => themes = list(&value),
            "--sizes" => sizes = list(&value),
            "--scenes" => scenes = list(&value),
            "--crop" => crop = value == "on",
            _ => return Err(usage.into()),
        }
    }
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let rest = rest();
    if let Some(at) = scenes.iter().position(|scene| scene == "rest") {
        scenes.splice(at..=at, rest.iter().map(|scene| scene.name.to_owned()));
    }
    let beside = std::path::Path::new(&file).parent().map(std::path::Path::to_path_buf).unwrap_or_default();
    for size in &sizes {
        let (w, h) = size.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).ok_or("--sizes WxH")?;
        for lang in &langs {
            for theme in &themes {
                for scene in &scenes {
                    let known = rest.iter().find(|rest| rest.name == scene);
                    let file = known.and_then(|rest| rest.file).map_or(file.clone(), |name| beside.join(name).to_string_lossy().into_owned());
                    let mut shell = shell(&file, lang, theme, egui::vec2(w, h), scene != "print-no-printer");
                    match known {
                        Some(rest) => open_rest(&mut shell, rest).unwrap_or_else(|e| eprintln!("dialog_shots: {scene}: {e}")),
                        None => open(&mut shell, scene)?,
                    }
                    draw(&mut shell, &format!("{folder}/{scene}-{lang}-{theme}-{size}.png"), crop)?;
                }
            }
        }
    }
    Ok(())
}
