//! Pictures of the Print dialog, Preferences and About in the real shell, for looking at their layout: one run draws
//! every scene asked for in every language, theme and window size asked for.
//!
//! ```text
//! cargo run -p halopdf-ui-egui --example dialog_shots -- <out folder> <file.pdf> [--langs zh-Hans,en]
//!     [--themes light,dark] [--sizes 1440x900,1100x700] [--scenes print,prefs-view,…] [--crop on]
//! ```
//! `--crop on` keeps the dialog and a margin round it. The printers are made up, so none of this computer's is shown.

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
    if crop && let Some(dialog) = h.query_all_by_role(Role::Dialog).last() {
        let rect = dialog.rect().expand(24.0);
        let (x, y) = ((rect.left().max(0.0) * 2.0) as u32, (rect.top().max(0.0) * 2.0) as u32);
        let (w, height) = ((rect.width() * 2.0) as u32, (rect.height() * 2.0) as u32);
        image = image::imageops::crop_imm(&image, x, y, w.min(image.width() - x), height.min(image.height() - y)).to_image();
    }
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
    for size in &sizes {
        let (w, h) = size.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).ok_or("--sizes WxH")?;
        for lang in &langs {
            for theme in &themes {
                for scene in &scenes {
                    let mut shell = shell(&file, lang, theme, egui::vec2(w, h), scene != "print-no-printer");
                    open(&mut shell, scene)?;
                    draw(&mut shell, &format!("{folder}/{scene}-{lang}-{theme}-{size}.png"), crop)?;
                }
            }
        }
    }
    Ok(())
}
