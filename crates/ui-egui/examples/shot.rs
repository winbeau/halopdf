//! Headless screenshot of the real HaloPDF shell (egui_kittest + wgpu, no window needed).
//!
//! ```text
//! cargo run -p halopdf-ui-egui --example shot -- out.png [file.pdf] [--size 1440x900] [--scale 2] [--page 3 --panel pages …]
//! ```
//! `--run <command>` runs a command after the options (`--run print.dialog`), and `--open <name>` then presses the button of
//! that accessible name, to show the menu it opens; `--hover <name>` rests the pointer on it, or on a sample of a gallery,
//! to show its tooltip. Before that `--click <x>,<y>` clicks the first page there (points from
//! its top left), to select what is on it, and `--tab <name>` a tab of the ribbon. In the text that is then open,
//! `--select <words>` selects them and `--press <name>` presses a button, a sample or a row of an open menu
//! (`--select "a word" --press Bold`), as often and in
//! the order they are given. In the same order, `--drag <x>,<y>,<x>,<y>` drags from one place of the first page to another,
//! `--type <text>` types, `--key left` presses an arrow key or `enter`, `escape` or `tab` (`done` leaves the text with ⌘Enter), `--then <command>` runs a command,
//! `--rest <x>,<y>` rests the pointer on a place of the first page, `--wait <seconds>` waits for work in the background,
//! `--fill <name>=<text>` types over what a box of the dialog in front has, `--choose <name>=<option>` picks from a list of
//! it, `--check <name>` presses a check box of it, `--list <name>` opens the list of a combo box, and `--point <name>` rests the pointer on an option of it. `--font <family>`
//! puts a family among the recent ones. `--pull <x>,<y>,<x>,<y>` drags from one place of the window to another first. `--width N` downscales the image to N pixels wide (README screenshots). Any other
//! Home: `--recent <path>` puts a file on the Recent list (repeatable, newest first; it need not exist),
//! `--favourite <path>` one marked as a favourite, `--pin-folder <folder>` pins a folder and `--pin-tool <id>` a tool,
//! `--home-tab favourites|folders` shows that list, and `--over <name>` rests the pointer on the row whose name starts so.
//! `--key value` pair is passed to `HaloPdfApp::set_option`
//! (the same verbs as the desktop app's command-line flags and the future control channel).
//! `--ocr-verify on` ignores any file and instead builds a synthetic scanned page, recognizes
//! it with the real engines (models required: `cargo xtask models`) and opens the OCR Verify
//! screen on the result, as a reviewer sees it.

use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use halopdf_engine::ocr::{MergeStrategy, OcrSettings};
use halopdf_engine::{Session, export};
use halopdf_ui_egui::HaloPdfApp;

mod support;

/// Build a one-page PDF that is only a picture of a sentence (as a scanner would produce),
/// recognize it with the engines named in `settings` and open the OCR Verify screen on the
/// result — the same path the review tests use, with a real recognition behind it. The toolbar
/// dropdowns are seeded to the ensemble the shot ran.
fn load_ocr_verify(app: &mut HaloPdfApp) -> Result<(), String> {
    let mut s = Session::new();
    let text = s
        .create_from_text(
            "t",
            "Scanned pages are pictures of words.\nThe Verify screen reads them back before anything is applied.\nReview the uncertain words, then Accept.",
        )
        .map_err(|e| e.to_string())?;
    let id = s.open("text.pdf", None, text, None).map_err(|e| e.to_string())?;
    let png = export::Exporter::new(s.get(id).ok_or("the document is gone")?).png(0, 150.0).map_err(|e| e.to_string())?;
    // Keep the text block of the rendered page, so the scan is a short note-sized picture:
    // the whole page and the confidence legend fit in the shot's source-page pane.
    let page = halopdf_image_codecs::decode(&png).map_err(|e| e.to_string())?;
    let crop_h = ((page.height() as f32 * 0.34) as u32).max(1);
    let bpp = page.layout().channels() as usize;
    let row_bytes = page.width() as usize * bpp;
    let cropped_data = page.as_u8().ok_or("expected 8-bit PNG")?[..crop_h as usize * row_bytes].to_vec();
    let cropped = halopdf_image_codecs::Image::from_u8(page.width(), crop_h, page.layout(), cropped_data).map_err(|e| e.to_string())?;
    let scan_png = halopdf_image_codecs::encode(&cropped, halopdf_image_codecs::Format::Png, &halopdf_image_codecs::EncodeOptions::default())
        .map_err(|e| e.to_string())?;
    let scan = s.create_from_images(&[("scan.png".into(), scan_png)]).map_err(|e| e.to_string())?.to_vec();
    let settings =
        OcrSettings { engine: halopdf_engine::ocr::EngineChoice::Auto, strategy: MergeStrategy::ConfidenceWeighted, ..OcrSettings::default() };
    app.ocr_draft.engine = settings.engine;
    app.ocr_draft.strategy = settings.strategy;
    app.open_bytes(&egui::Context::default(), "scan.pdf", None, scan).map_err(|e| e.to_string())?;
    if !app.execute(&egui::Context::default(), "ocr.correct") {
        return Err("ocr.correct did not run".into());
    }
    let Some((_, id)) = app.active_ids() else { return Err("no open document".into()) };
    let job = app.session.ocr_job(id, &[], settings.clone()).ok_or("the OCR job could not be captured")?;
    let recognizers = halopdf_engine::ocr::recognizers(&settings)?;
    let guard = job.guard.clone();
    let pages = job.run(&recognizers, |_, _| true);
    app.ocr_verify.load(id, guard, pages);
    Ok(())
}

type App = Harness<'static, HaloPdfApp>;

/// The main button pressed or let go at `pos`.
fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }
}

/// Where the place `at` of the first page is on screen, in points from its top left.
fn page_place(harness: &App, at: egui::Vec2) -> Option<egui::Pos2> {
    let app = harness.state();
    let width = app.session.docs().first().and_then(|doc| doc.info.pages.first()).map(|page| page.width)?;
    let page = app.views.first().and_then(|view| view.page_screen_rect(0))?;
    Some(page.min + at * (page.width() / width))
}

/// `--drag` over the first page, or `--pull` over the window.
fn drag(harness: &mut App, step: &str, what: &str) -> Result<(), String> {
    let places: Vec<f32> = what.split(',').filter_map(|v| v.parse().ok()).collect();
    let [x0, y0, x1, y1] = places[..] else { return Err(format!("--{step} {what}: x,y,x,y")) };
    let place = |x: f32, y: f32| if step == "pull" { Some(egui::pos2(x, y)) } else { page_place(harness, egui::vec2(x, y)) };
    let from = place(x0, y0).ok_or("--drag: no page")?;
    let to = place(x1, y1).ok_or("--drag: no page")?;
    harness.hover_at(from);
    harness.run_steps(2);
    harness.event(button(from, true));
    harness.run_steps(2);
    for part in 1..=6 {
        harness.hover_at(from + (to - from) * (part as f32 / 6.0));
        harness.run_steps(1);
    }
    harness.event(button(to, false));
    Ok(())
}

/// `--wait` for work in the background, or `--rest` with the pointer on the first page, or `--now` click there as soon as its text
/// is to be edited, while a scan is still being read, which is the last thing done.
fn stay(harness: &mut App, step: &str, what: &str) -> Result<(), String> {
    if step == "wait" {
        let until = Instant::now() + Duration::from_secs_f32(what.parse().map_err(|_| "bad --wait")?);
        while Instant::now() < until {
            harness.run_steps(1);
            std::thread::sleep(Duration::from_millis(30));
        }
        return Ok(());
    }
    let (x, y) = what.split_once(',').ok_or("--rest x,y")?;
    let at = egui::vec2(x.parse().map_err(|_| "bad x")?, y.parse().map_err(|_| "bad y")?);
    let at = page_place(harness, at).ok_or("--rest: no page")?;
    harness.hover_at(at);
    if step == "now" {
        let ctx = harness.ctx.clone();
        harness.state_mut().execute(&ctx, "edit.edit_text");
        for event in [None, Some(button(at, true)), Some(button(at, false))] {
            event.into_iter().for_each(|event| harness.event(event));
            harness.run_steps(3);
        }
        harness.run_steps(6);
    }
    Ok(())
}

/// `--fill`, `--choose` and `--check` in the open dialog.
fn fill(harness: &mut App, step: &str, what: &str) -> Result<(), String> {
    let (name, value) = what.split_once('=').unwrap_or((what, ""));
    let rows = [Role::Group, Role::Label];
    let field = harness.query_all_by_role(Role::Dialog).last().and_then(|dialog| {
        let named = dialog.query_all_by(|n| n.label().as_deref() == Some(name) && !rows.contains(&n.role())).next();
        named.map(|n| n.rect())
    });
    let field = field.ok_or_else(|| format!("--{step} {what}: the dialog has no such box"))?;
    let press = |harness: &mut Harness<'static, HaloPdfApp>, at: egui::Pos2| {
        harness.hover_at(at);
        harness.run_steps(2);
        for pressed in [true, false] {
            harness.event(button(at, pressed));
            harness.run_steps(3);
        }
    };
    press(harness, if step == "check" { field.left_center() + egui::vec2(8.0, 0.0) } else { field.left_center() + egui::vec2(24.0, 0.0) });
    if step == "fill" {
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.event(egui::Event::Text(value.to_owned()));
        harness.run_steps(2);
        harness.key_press(egui::Key::Tab);
    } else if step == "choose" {
        let options = [Role::ListBoxOption, Role::MenuItem, Role::TreeItem];
        let option = harness.query_all_by(|n| n.label().as_deref() == Some(value) && options.contains(&n.role())).next();
        let at = option.ok_or_else(|| format!("--choose {what}: no such option"))?.rect().center();
        press(harness, at);
    }
    // The picture at its foot is made in the background.
    for _ in 0..40 {
        harness.run_steps(1);
        std::thread::sleep(Duration::from_millis(25));
    }
    Ok(())
}

/// Passes until the pages are drawn and nothing is being worked out any more. A scan is recognized as soon as its text is to be edited.
fn settle(harness: &mut App, start: Instant) {
    let busy = |harness: &App| harness.state().render_pending() || harness.state().ocr_run.is_some();
    while start.elapsed() < Duration::from_secs(40) {
        harness.run_steps(2);
        if !busy(harness) {
            harness.run_steps(3);
            if !busy(harness) {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// Does one of the steps in the open text.
fn act(harness: &mut App, step: &str, what: &str, start: Instant) -> Result<(), String> {
    if step == "drag" || step == "pull" {
        drag(harness, step, what)?;
    } else if matches!(step, "wait" | "rest" | "now") {
        stay(harness, step, what)?;
    } else if step == "type" {
        harness.event(egui::Event::Text(what.to_owned()));
    } else if step == "key" {
        let (name, times) = what.split_once('*').map_or((what, 1), |(name, times)| (name, times.parse().unwrap_or(1)));
        if name == "done" {
            harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Enter);
            return Ok(());
        }
        let key = match name {
            "left" => egui::Key::ArrowLeft,
            "right" => egui::Key::ArrowRight,
            "enter" => egui::Key::Enter,
            "tab" => egui::Key::Tab,
            "escape" => egui::Key::Escape,
            _ => return Err(format!("--key {what}: no such key")),
        };
        for _ in 0..times {
            harness.key_press(key);
            harness.run_steps(2);
        }
    } else if step == "then" {
        let ctx = harness.ctx.clone();
        if !harness.state_mut().execute(&ctx, what) {
            return Err(format!("--then {what}: the command did not run"));
        }
    } else if matches!(step, "fill" | "choose" | "check") {
        fill(harness, step, what)?;
    } else if step == "list" {
        let boxes = [Role::ComboBox, Role::EditableComboBox];
        let field = harness.query_all_by(|n| n.label().as_deref() == Some(what) && boxes.contains(&n.role())).next();
        let field = field.ok_or_else(|| format!("--list {what}: no such box"))?.rect();
        let arrow = field.right_center() - egui::vec2(8.0, 0.0);
        // The installed fonts are looked for in the background.
        while harness.state().installed_fonts_pending() && start.elapsed() < Duration::from_secs(60) {
            harness.run_steps(1);
            std::thread::sleep(Duration::from_millis(30));
        }
        harness.run_steps(4);
        harness.hover_at(arrow);
        harness.run_steps(2);
        for pressed in [true, false] {
            harness.event(button(arrow, pressed));
            harness.run_steps(2);
        }
        // The rows' faces are read in the background.
        for _ in 0..60 {
            harness.run_steps(1);
            std::thread::sleep(Duration::from_millis(30));
        }
    } else if step == "point" {
        let row = harness.query_all_by_role(Role::TreeItem).find(|n| n.accesskit_node().label().is_some_and(|l| l == what));
        let at = row.ok_or_else(|| format!("--point {what}: no such option"))?.rect().center();
        harness.hover_at(at);
        for _ in 0..60 {
            harness.run_steps(1);
            std::thread::sleep(Duration::from_millis(30));
        }
    } else if step == "select" {
        let editor = harness.state_mut().views.first_mut().and_then(|view| view.session.line_editor.as_mut()).ok_or("--select: no text is open")?;
        let at = editor.text.find(what).ok_or_else(|| format!("--select {what}: not in {:?}", editor.text))?;
        let start = editor.text.get(..at).map_or(0, |before| before.chars().count());
        editor.selection = Some(halopdf_text::ui::editor::TextSelection::new(start, start + what.chars().count()));
        editor.focus = true;
    } else {
        let named = [Role::Button, Role::RadioButton, Role::MenuItem, Role::MenuItemCheckBox, Role::ColorWell]
            .into_iter()
            .find_map(|role| harness.query_all_by_role_and_label(role, what).next());
        // Of what else has a name, such as a cell of a palette, the one there is.
        let named = named.or_else(|| harness.query_all_by_label(what).next());
        // A button that fits no line of its own is clicked with the pointer, which a drag before may have left elsewhere.
        let at = named.ok_or_else(|| format!("--press {what}: no such button"))?.rect().center();
        harness.hover_at(at);
        harness.run_steps(1);
        for pressed in [true, false] {
            harness.event(button(at, pressed));
            harness.run_steps(1);
        }
    }
    Ok(())
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let out = args.next().ok_or("usage: shot <out.png> [file.pdf …] [--option value …]")?;
    let (mut files, mut opts) = (Vec::new(), Vec::new());
    let (mut size, mut scale) = (egui::vec2(1440.0, 900.0), 2.0f32);
    let mut width: Option<u32> = None;
    let mut ocr_verify = false;
    // `--run <command>`: commands run after the options, as a menu click would (`--run print.dialog`).
    let mut runs: Vec<String> = Vec::new();
    // `--open <name>`: the button pressed before the picture is taken.
    let mut open: Option<String> = None;
    let mut hover: Option<String> = None;
    // `--click <x>,<y>`: a place of the first page that is clicked, and `--tab <name>`: the tab then brought to the front.
    let mut click: Option<egui::Vec2> = None;
    let mut tab: Option<String> = None;
    // What is done in the open text, in order: `select`, `press`, `drag`, `list` or `point`, and with what.
    let mut steps: Vec<(String, String)> = Vec::new();
    let mut fonts: Vec<String> = Vec::new();
    // Home: the files of the Recent list with whether each is a favourite, what is pinned, the list in front and the
    // row under the pointer.
    let mut recent: Vec<(String, bool)> = Vec::new();
    let (mut folders, mut tools, mut home_tab, mut over) = (Vec::new(), Vec::new(), None, None);
    while let Some(a) = args.next() {
        match a.strip_prefix("--") {
            Some("size") => {
                let v = args.next().unwrap_or_default();
                let (w, h) = v.split_once('x').ok_or("--size WxH")?;
                size = egui::vec2(w.parse().map_err(|_| "bad width")?, h.parse().map_err(|_| "bad height")?);
            }
            Some("scale") => scale = args.next().and_then(|v| v.parse().ok()).ok_or("bad --scale")?,
            Some("width") => width = Some(args.next().and_then(|v| v.parse().ok()).ok_or("bad --width")?),
            Some("ocr-verify") => ocr_verify = args.next().is_some_and(|v| v == "on"),
            Some("run") => runs.push(args.next().unwrap_or_default()),
            Some("open") => open = args.next(),
            Some("hover") => hover = args.next(),
            Some("tab") => tab = args.next(),
            Some(
                step @ ("select" | "press" | "drag" | "pull" | "list" | "point" | "type" | "key" | "then" | "fill" | "choose" | "check" | "rest"
                | "wait" | "now"),
            ) => steps.push((step.to_owned(), args.next().unwrap_or_default())),
            Some("font") => fonts.push(args.next().unwrap_or_default()),
            Some("click") => {
                let v = args.next().unwrap_or_default();
                let (x, y) = v.split_once(',').ok_or("--click x,y")?;
                click = Some(egui::vec2(x.parse().map_err(|_| "bad x")?, y.parse().map_err(|_| "bad y")?));
            }
            Some("recent") => recent.push((args.next().unwrap_or_default(), false)),
            Some("favourite") => recent.push((args.next().unwrap_or_default(), true)),
            Some("pin-folder") => folders.push(args.next().unwrap_or_default()),
            Some("pin-tool") => tools.push(args.next().unwrap_or_default()),
            Some("home-tab") => home_tab = args.next(),
            Some("over") => over = args.next(),
            Some(k) => opts.push((k.to_string(), args.next().unwrap_or_default())),
            None => files.push(a),
        }
    }
    let mut harness = Harness::builder().with_size(size).with_pixels_per_point(scale).allow_missing_glyphs().build_eframe(move |cc| {
        // The framework runtime, as the app's window installs it: without it the theme, the root values and the
        // commands never reach the pass, and the shot shows the framework's defaults.
        let spec = halopdf_ui::InstallSpec::new(halopdf_host::target::ShellInfo::default(), std::sync::Arc::new(halopdf_window::system::NoWindows));
        halopdf_ui::shell::embed::install(&cc.egui_ctx, spec, &halopdf_ui_egui::fonts::ui_fonts(halopdf_ui_egui::i18n::Lang::EN))
            .expect("the runtime installs on a fresh context");
        let mut app = support::app(&cc.egui_ctx);
        if ocr_verify {
            if let Err(e) = load_ocr_verify(&mut app) {
                eprintln!("shot: --ocr-verify: {e}");
                // an empty Verify screen must not pass for the documentation's screenshot
                std::process::exit(1);
            }
        } else {
            for f in &files {
                let bytes = std::fs::read(f).unwrap_or_default();
                let name = std::path::Path::new(f).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                if let Err(e) = app.open_bytes(&cc.egui_ctx, &name, Some(f.clone()), bytes) {
                    eprintln!("shot: {f}: {e}");
                }
            }
        }
        for (k, v) in &opts {
            if let Err(e) = app.set_option(&egui::Context::default(), k, v) {
                eprintln!("shot: --{k} {v}: {e}");
            }
        }
        for folder in &folders {
            app.pin_folder(folder);
        }
        for tool in &tools {
            app.pin_tool(tool);
        }
        let mut settings = halopdf_ui_egui::settings::HaloPdfSettings::default();
        settings.recent.recent_fonts = Some(fonts.clone());
        app.apply_settings(&settings);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        // Just now, hours, days, weeks and years ago, so that every way of writing a time shows.
        let ago = [20, 3 * 3600, 86_400, 3 * 86_400, 20 * 86_400, 40 * 86_400, 400 * 86_400];
        for (at, (path, favourite)) in recent.iter().enumerate() {
            let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let opened = Some(now - ago[at.min(ago.len() - 1)] - at as i64);
            let file = halopdf_ui_egui::RecentFile { name, path: path.clone(), pages: 3, size: 120_000, opened, favorite: *favourite };
            app.recent.push(file);
        }
        match home_tab.as_deref() {
            Some("favourites") => app.home.tab = halopdf_ui_egui::HomeTab::Favourites,
            Some("folders") => app.home.tab = halopdf_ui_egui::HomeTab::Folders,
            _ => app.home.tab = halopdf_ui_egui::HomeTab::Recent,
        }
        app
    });
    // Let fonts install, layout settle and background renders arrive.
    let start = Instant::now();
    harness.run_steps(4);
    // Once the interface is drawn: a dialog is worded in the language of the last pass.
    for command in &runs {
        let ctx = harness.ctx.clone();
        if !harness.state_mut().execute(&ctx, command) {
            eprintln!("shot: --run {command}: the command did not run");
        }
    }
    settle(&mut harness, start);
    if let Some(at) = click {
        let app = harness.state();
        let width = app.session.docs().first().and_then(|doc| doc.info.pages.first()).ok_or("--click: no page")?.width;
        let page = app.views.first().and_then(|view| view.page_screen_rect(0)).ok_or("--click: the first page isn't on screen")?;
        let pos = page.min + at * (page.width() / width);
        harness.hover_at(pos);
        harness.run_steps(2);
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
            harness.run_steps(2);
        }
        settle(&mut harness, start);
    }
    if let Some(name) = &tab {
        harness.query_all_by_role_and_label(Role::Tab, name).next().ok_or_else(|| format!("--tab {name}: no such tab"))?.click();
        settle(&mut harness, start);
    }
    for (step, what) in &steps {
        act(&mut harness, step, what, start)?;
        if step == "now" {
            break;
        }
        harness.run_steps(6);
        settle(&mut harness, start);
    }
    if let Some(name) = &open {
        harness.query_by_role_and_label(Role::Button, name).ok_or_else(|| format!("--open {name}: no such button"))?.click();
        harness.run_steps(6);
    }
    if let Some(name) = &hover {
        // A sample of a gallery is a radio button.
        let button = [Role::Button, Role::RadioButton].into_iter().find_map(|role| harness.query_all_by_role_and_label(role, name).next());
        let at = button.ok_or_else(|| format!("--hover {name}: no such button"))?.rect().center();
        harness.hover_at(at);
        harness.run_steps(30);
    }
    if let Some(name) = &over {
        let row = harness.query_all_by_role(Role::ListItem).find(|row| row.accesskit_node().label().is_some_and(|l| l.starts_with(name)));
        let at = row.ok_or_else(|| format!("--over {name}: no such row"))?.rect().left_center() + egui::vec2(60.0, 0.0);
        harness.hover_at(at);
        harness.run_steps(3);
    }
    let mut image = harness.render()?;
    if let Some(w) = width.filter(|w| *w < image.width()) {
        let h = (image.height() as f64 * w as f64 / image.width() as f64).round() as u32;
        image = image::imageops::resize(&image, w, h, image::imageops::FilterType::Lanczos3);
    }
    let (w, h) = (image.width(), image.height());
    let out_img =
        halopdf_image_codecs::Image::from_u8(w, h, halopdf_image_codecs::ChannelLayout::Rgba, image.into_raw()).map_err(|e| e.to_string())?;
    let encoded = halopdf_image_codecs::encode(&out_img, halopdf_image_codecs::Format::Png, &halopdf_image_codecs::EncodeOptions::default())
        .map_err(|e| e.to_string())?;
    std::fs::write(&out, encoded).map_err(|e| e.to_string())?;
    eprintln!("shot: wrote {out} ({w}×{h})");
    Ok(())
}
