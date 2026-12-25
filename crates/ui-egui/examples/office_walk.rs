//! Does a task in the real shell as a user does it, with the pointer and the keyboard alone, counts what it takes and
//! pictures each step.
//!
//! ```text
//! cargo run -p halopdf-ui-egui --example office_walk -- <out-folder> [zh-hans] [dark] [1440x900] [scale=2] < walk.txt
//! ```
//! The walk is read a line at a time, so it can also be typed while the app waits for the next line. A name is that of the
//! accessibility tree: whole, or a part of it when nothing has it whole; `Button:Save` asks for a role, `Save#2` for the
//! second of that name. Places on the page are in points from its top left.
//!
//! ```text
//! open <file> | recent <file> | option <name> <value> | run <command>       set the walk up; not counted
//! click|double|triple|right|hover <name>        click-at|double-at|triple-at|right-at|hover-at <x>,<y>
//! page|page-double|page-triple|page-right <x>,<y>[,<page>]      page-drag|drag <x>,<y>,<x>,<y>      drop <file>
//! key <cmd+shift+c>[*times]    type <text>      pick <file>     the next file panel answers with it (counted as a click on it and ⏎)
//! wheel <x>,<y>,<lines>        wait <ms>        say <what the step does>
//! start                        counting starts, and every counted step is pictured
//! shot <name>    list [part of a name]    focus    save <name>    count    page-of <n>
//! ```

use std::collections::VecDeque;
use std::io::BufRead as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui::{Modifiers, PointerButton, Pos2, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use halopdf_desktop::clipboard::{Clipboard, MemoryClipboard};
use halopdf_desktop::open::FileIntake;
use halopdf_desktop::watch::FileWatch;
use halopdf_engine::office::{OfficeProblem, Program, Step};
use halopdf_engine::print::spool::Printer;
use halopdf_host::{FileError, Files, PickId, PickKind, PickRequest, Picked, WriteIntent};
use halopdf_host::{Host, Wake};
use halopdf_ui_egui::i18n::Lang;
use halopdf_ui_egui::{APP_INFO, AppServices, HaloPdfApp};

type App = Harness<'static, HaloPdfApp>;

/// File panels that answer with the files the walk names, and the folder of the walk for a save; the files are real.
#[derive(Default)]
struct WalkFiles {
    state: Mutex<Panels>,
    folder: PathBuf,
}

#[derive(Default)]
struct Panels {
    next: u64,
    answers: VecDeque<PathBuf>,
    given: Vec<(PickId, Picked)>,
    asked: Vec<String>,
}

impl WalkFiles {
    fn state(&self) -> std::sync::MutexGuard<'_, Panels> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn ask(&self, request: &PickRequest, bytes: Option<Vec<u8>>) -> PickId {
        let mut state = self.state();
        state.next += 1;
        let id = PickId(state.next);
        let name = request.file_name.clone().unwrap_or_default();
        state.asked.push(format!("{:?} {:?} {name}", request.kind, request.title));
        let picked = match (request.kind, state.answers.pop_front()) {
            (PickKind::Save, answer) => Some(answer.unwrap_or_else(|| self.folder.join(&name))),
            (_, answer) => answer,
        };
        if let (Some(path), Some(bytes)) = (&picked, bytes)
            && let Err(e) = std::fs::write(path, bytes)
        {
            eprintln!("{}: {e}", path.display());
        }
        state.given.push((id, picked.map_or(Picked::Cancelled, |path| Picked::Paths(vec![path]))));
        id
    }
}

impl Files for WalkFiles {
    fn pick(&self, request: PickRequest) -> PickId {
        self.ask(&request, None)
    }

    fn take_answer(&self, id: PickId) -> Option<Picked> {
        let mut state = self.state();
        let at = state.given.iter().position(|(given, _)| *given == id)?;
        Some(state.given.remove(at).1)
    }

    fn forget(&self, id: PickId) {
        self.state().given.retain(|(given, _)| *given != id);
    }

    fn pick_pending(&self) -> bool {
        false
    }

    fn read(&self, path: &Path) -> Result<Vec<u8>, FileError> {
        std::fs::read(path).map_err(FileError::from)
    }

    fn write(&self, path: &Path, bytes: &[u8], _intent: WriteIntent) -> Result<bool, FileError> {
        std::fs::write(path, bytes).map(|()| false).map_err(FileError::from)
    }

    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn last_folder(&self, _purpose: &str) -> Option<PathBuf> {
        None
    }

    fn save(&self, request: PickRequest, bytes: Vec<u8>) -> PickId {
        self.ask(&request, Some(bytes))
    }

    fn can_pick(&self) -> bool {
        true
    }

    fn browser_saves(&self) -> bool {
        false
    }
}

#[derive(Default)]
struct Count {
    on: bool,
    clicks: usize,
    drags: usize,
    keys: usize,
    steps: usize,
    say: String,
    log: Vec<serde_json::Value>,
}

struct Walk {
    folder: PathBuf,
    files: Arc<WalkFiles>,
    count: Count,
    pointer: Pos2,
}

fn numbers(text: &str) -> Result<Vec<f32>, String> {
    text.split(',').map(|v| v.trim().parse().map_err(|_| format!("{text}: not numbers"))).collect()
}

fn place(text: &str) -> Result<Pos2, String> {
    match numbers(text)?[..] {
        [x, y] => Ok(Pos2::new(x, y)),
        _ => Err(format!("{text}: x,y")),
    }
}

fn settle(h: &mut App) {
    let start = Instant::now();
    h.run_steps(3);
    while start.elapsed() < Duration::from_secs(40) {
        if !h.state().render_pending() && h.state().ocr_run.is_none() {
            std::thread::sleep(Duration::from_millis(15));
            h.run_steps(3);
            if !h.state().render_pending() && h.state().ocr_run.is_none() {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(15));
        h.run_steps(1);
    }
}

/// The place `x`, `y` of page `page`, in points from its top left, on screen.
fn on_page(h: &App, text: &str) -> Result<Vec<Pos2>, String> {
    let given = numbers(text)?;
    let (places, page) = if given.len() == 3 { (&given[..2], given[2] as usize) } else { (&given[..], 0) };
    let app = h.state();
    let index = app.active.ok_or("no document is in front")?;
    let view = app.views.get(index).ok_or("no document is in front")?;
    let rect = view.page_screen_rect(page).ok_or("the page isn't on screen")?;
    let width = app.session.get(view.id).and_then(|doc| doc.info.pages.get(page)).ok_or("no such page")?.width;
    Ok(places.as_chunks::<2>().0.iter().map(|at| rect.min + vec2(at[0], at[1]) * (rect.width() / width)).collect())
}

struct Found {
    role: Role,
    label: String,
    value: String,
    rect: Rect,
    disabled: bool,
    focused: bool,
    selected: Option<bool>,
}

fn nodes(h: &App) -> Vec<Found> {
    let window = h.ctx.content_rect();
    h.query_all_by(|_| true)
        .filter_map(|n| {
            let node = n.accesskit_node();
            // Some nodes only hold others and have no place of their own.
            node.bounding_box()?;
            Some(Found {
                role: node.role(),
                label: node.label().unwrap_or_default(),
                value: node.value().unwrap_or_default(),
                rect: n.rect(),
                disabled: node.is_disabled(),
                focused: node.is_focused(),
                selected: node.is_selected(),
            })
        })
        .filter(|n| n.rect.is_positive() && n.rect.intersects(window))
        .collect()
}

/// The control that is called `name`: the last of them, which is the one in front, or the one asked for with `#n`.
fn find(h: &App, name: &str) -> Result<Rect, String> {
    let (name, nth) = match name.rsplit_once('#') {
        Some((name, n)) if n.parse::<usize>().is_ok() => (name, n.parse::<usize>().ok()),
        _ => (name, None),
    };
    let (role, name) = match name.split_once(':') {
        Some((role, rest)) if role.chars().next().is_some_and(char::is_uppercase) => (Some(role), rest),
        _ => (None, name),
    };
    let all = nodes(h);
    // Text beside a control carries its name as well, and a group the name of what is in it.
    let passive = [Role::Label, Role::Group, Role::Paragraph, Role::TextRun, Role::Window, Role::Dialog, Role::TabPanel, Role::Toolbar];
    let matching = |whole: bool, passive_too: bool| -> Vec<&Found> {
        all.iter()
            .filter(|n| role.map_or(passive_too || !passive.contains(&n.role), |role| format!("{:?}", n.role) == role))
            .filter(
                |n| if whole { n.label == name || n.label.is_empty() && n.value == name } else { n.label.contains(name) || n.value.contains(name) },
            )
            .collect()
    };
    let found = [(true, false), (false, false), (true, true), (false, true)].into_iter().map(|(w, p)| matching(w, p)).find(|f| !f.is_empty());
    let found = found.ok_or_else(|| format!("nothing is called {name}"))?;
    let chosen = nth.map_or(found.last(), |n| found.get(n.saturating_sub(1))).ok_or_else(|| format!("only {} are called {name}", found.len()))?;
    if found.len() > 1 && nth.is_none() {
        println!("  ({} are called {name}: {:?})", found.len(), found.iter().map(|n| (n.role, n.rect.center())).collect::<Vec<_>>());
    }
    if chosen.disabled {
        println!("  ({name} is disabled)");
    }
    Ok(chosen.rect)
}

fn key(text: &str) -> Result<(Modifiers, egui::Key), String> {
    let (mut modifiers, mut key) = (Modifiers::NONE, None);
    for part in text.split('+') {
        match part {
            "cmd" => modifiers |= Modifiers { mac_cmd: true, command: true, ..Modifiers::NONE },
            "shift" => modifiers |= Modifiers::SHIFT,
            "alt" => modifiers |= Modifiers::ALT,
            "ctrl" => modifiers |= Modifiers::CTRL,
            "esc" => key = Some(egui::Key::Escape),
            "left" => key = Some(egui::Key::ArrowLeft),
            "right" => key = Some(egui::Key::ArrowRight),
            "up" => key = Some(egui::Key::ArrowUp),
            "down" => key = Some(egui::Key::ArrowDown),
            other => {
                let mut name = other.to_owned();
                if let Some(first) = name.get_mut(..1) {
                    first.make_ascii_uppercase();
                }
                key = egui::Key::from_name(&name);
            }
        }
    }
    key.map(|key| (modifiers, key)).ok_or_else(|| format!("{text}: no such key"))
}

impl Walk {
    fn button(&self, h: &mut App, pos: Pos2, button: PointerButton, pressed: bool) {
        h.input_mut().events.push(egui::Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE });
        h.step();
    }

    /// Clicks at `at` `times` times, as fast as a double click asks for.
    fn click(&mut self, h: &mut App, at: Pos2, times: usize, button: PointerButton) {
        self.pointer = at;
        h.hover_at(at);
        h.run_steps(3);
        for _ in 0..times {
            for pressed in [true, false] {
                if times > 1 {
                    h.input_mut().time = Some(h.ctx.input(|i| i.time) + 1.0 / 60.0);
                }
                self.button(h, at, button, pressed);
            }
        }
        h.input_mut().time = None;
        h.run_steps(3);
        self.count.clicks += if self.count.on { times } else { 0 };
    }

    fn drag(&mut self, h: &mut App, from: Pos2, to: Pos2) {
        h.hover_at(from);
        h.run_steps(2);
        self.button(h, from, PointerButton::Primary, true);
        for step in 1..=8 {
            h.hover_at(from.lerp(to, step as f32 / 8.0));
            h.run_steps(1);
        }
        self.button(h, to, PointerButton::Primary, false);
        self.pointer = to;
        self.count.drags += usize::from(self.count.on);
    }

    fn shot(&self, h: &mut App, name: &str) -> Result<(), String> {
        settle(h);
        let path = self.folder.join(format!("{name}.png"));
        h.render()?.save(&path).map_err(|e| e.to_string())?;
        println!("  {}", path.display());
        Ok(())
    }

    /// One line of the walk; whether it was a step that counts.
    fn line(&mut self, h: &mut App, verb: &str, what: &str) -> Result<bool, String> {
        let ctx = h.ctx.clone();
        let on = self.count.on;
        match verb {
            "open" => {
                let bytes = std::fs::read(what).map_err(|e| format!("{what}: {e}"))?;
                let name = Path::new(what).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                h.state_mut().open_bytes(&ctx, &name, Some(what.to_owned()), bytes)?;
            }
            "recent" => {
                let name = Path::new(what).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
                let opened = Some(now - 3600 * (1 + 20 * h.state().recent.len() as i64));
                let file = halopdf_ui_egui::RecentFile { name, path: what.to_owned(), pages: 3, size: 120_000, opened, favorite: false };
                h.state_mut().recent.push(file);
            }
            "option" => {
                let (name, value) = what.split_once(' ').unwrap_or((what, ""));
                h.state_mut().set_option(&ctx, name, value)?;
            }
            "run" => {
                if !h.state_mut().execute(&ctx, what) {
                    return Err(format!("{what} did not run"));
                }
            }
            "click" | "double" | "triple" | "right" | "hover" => {
                let at = find(h, what)?.center();
                self.pointed(h, verb, at);
                return Ok(on && verb != "hover");
            }
            "click-at" | "double-at" | "triple-at" | "right-at" | "hover-at" => {
                self.pointed(h, verb.trim_end_matches("-at"), place(what)?);
                return Ok(on && verb != "hover-at");
            }
            "page" | "page-double" | "page-triple" | "page-right" | "page-hover" => {
                let at = *on_page(h, what)?.first().ok_or("x,y")?;
                self.pointed(h, verb.trim_start_matches("page").trim_start_matches('-'), at);
                return Ok(on && verb != "page-hover");
            }
            "page-drag" | "drag" => {
                let ends = if verb == "drag" {
                    numbers(what)?.as_chunks::<2>().0.iter().map(|p| Pos2::new(p[0], p[1])).collect()
                } else {
                    on_page(h, what)?
                };
                let [from, to] = ends[..] else { return Err("x,y,x,y".into()) };
                self.drag(h, from, to);
                return Ok(on);
            }
            "drop" => {
                return Err("not yet".into());
            }
            "key" => {
                let (name, times) = what.split_once('*').map_or((what, 1), |(name, times)| (name, times.parse().unwrap_or(1)));
                let (modifiers, key) = key(name)?;
                for _ in 0..times {
                    h.key_press_modifiers(modifiers, key);
                    h.run_steps(3);
                }
                self.count.keys += if on { times } else { 0 };
                return Ok(on);
            }
            "type" => {
                for letter in what.chars() {
                    h.event(egui::Event::Text(letter.to_string()));
                    h.run_steps(1);
                }
                h.run_steps(3);
                self.count.keys += if on { what.chars().count() } else { 0 };
                return Ok(on);
            }
            "pick" => {
                self.files.state().answers.push_back(PathBuf::from(what));
                if on {
                    self.count.clicks += 1;
                    self.count.keys += 1;
                }
            }
            "wheel" => {
                let given = numbers(what)?;
                let [x, y, lines] = given[..] else { return Err("x,y,lines".into()) };
                h.hover_at(Pos2::new(x, y));
                h.event(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, lines),
                    phase: egui::TouchPhase::Move,
                    modifiers: Modifiers::NONE,
                    source: egui::MouseWheelSource::Unknown,
                });
                h.run_steps(8);
            }
            "wait" => {
                let until = Instant::now() + Duration::from_millis(what.parse().map_err(|_| "wait <ms>")?);
                while Instant::now() < until {
                    h.run_steps(1);
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
            "say" => self.count.say = what.to_owned(),
            "start" => {
                self.shot(h, "00")?;
                self.count = Count { on: true, say: std::mem::take(&mut self.count.say), ..Default::default() };
            }
            "shot" => self.shot(h, what)?,
            "list" => {
                for n in nodes(h).iter().filter(|n| what.is_empty() || n.label.contains(what) || n.value.contains(what)) {
                    let (min, max) = (n.rect.min, n.rect.max);
                    let mut note = String::new();
                    for (is, word) in [(n.disabled, " disabled"), (n.focused, " focused"), (n.selected == Some(true), " selected")] {
                        note.push_str(if is { word } else { "" });
                    }
                    let value = if n.value.is_empty() { String::new() } else { format!(" = {:?}", n.value) };
                    println!("  {:?} {:?}{value} [{:.0},{:.0} {:.0},{:.0}]{note}", n.role, n.label, min.x, min.y, max.x, max.y);
                }
            }
            "focus" => {
                for n in nodes(h).iter().filter(|n| n.focused) {
                    println!("  focus: {:?} {:?} = {:?} {:?}", n.role, n.label, n.value, n.rect);
                }
            }
            "asked" => println!("  {:?}", std::mem::take(&mut self.files.state().asked)),
            "save" => {
                let app = h.state();
                let doc = app.active_ids().and_then(|(_, id)| app.session.get(id)).ok_or("no document")?;
                std::fs::write(self.folder.join(what), doc.bytes.as_slice()).map_err(|e| e.to_string())?;
            }
            "count" => {
                let c = &self.count;
                println!("  {} clicks + {} drags + {} keys, {} steps", c.clicks, c.drags, c.keys, c.steps);
            }
            _ => return Err(format!("{verb}: no such verb")),
        }
        Ok(false)
    }

    fn pointed(&mut self, h: &mut App, how: &str, at: Pos2) {
        match how {
            "hover" => {
                h.hover_at(at);
                h.run_steps(12);
            }
            "double" => self.click(h, at, 2, PointerButton::Primary),
            "triple" => self.click(h, at, 3, PointerButton::Primary),
            "right" => self.click(h, at, 1, PointerButton::Secondary),
            _ => self.click(h, at, 1, PointerButton::Primary),
        }
    }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, rest @ ..] = args.as_slice() else {
        return Err("usage: office_walk <out-folder> [zh-hans] [dark] [1440x900] [scale=2] < walk.txt".into());
    };
    let size =
        rest.iter().find_map(|a| a.split_once('x').and_then(|(w, h)| Some(vec2(w.parse().ok()?, h.parse().ok()?)))).unwrap_or(vec2(1440.0, 900.0));
    let scale = rest.iter().find_map(|a| a.strip_prefix("scale=")?.parse().ok()).unwrap_or(1.0f32);
    let language = rest.iter().find(|a| Lang::from_code(a).is_some()).cloned().unwrap_or_else(|| "zh-hans".into());
    let theme = if rest.iter().any(|a| a == "dark") { "dark" } else { "light" };
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    // As the app does when it starts.
    halopdf_engine::use_installed_fonts();
    let files = Arc::new(WalkFiles { folder: PathBuf::from(folder), ..Default::default() });
    let panels = files.clone();
    let mut h: App = Harness::builder().with_size(size).with_pixels_per_point(scale).allow_missing_glyphs().build_eframe(move |cc| {
        let spec = halopdf_ui::InstallSpec::new(halopdf_host::target::ShellInfo::default(), Arc::new(halopdf_window::system::NoWindows));
        halopdf_ui::shell::embed::install(&cc.egui_ctx, spec, &halopdf_ui_egui::fonts::ui_fonts(Lang::EN)).expect("the runtime installs");
        let services = AppServices::new(
            Wake::none(),
            Clipboard::new(MemoryClipboard::default()),
            None,
            FileIntake::new(Wake::none()).0,
            FileWatch::new(Wake::none()).inline(),
        );
        let host = Host::builder(APP_INFO).i18n(halopdf_ui_egui::i18n::host_catalogs()).files(panels).build();
        let mut app = HaloPdfApp::with_host(Arc::new(host), services);
        for (key, value) in [("language", language.as_str()), ("theme", theme), ("author", "张三")] {
            if let Err(e) = app.set_option(&cc.egui_ctx, key, value) {
                eprintln!("{key}: {e}");
            }
        }
        app.units = halopdf_ui_egui::units::Unit::Millimetres;
        // A printer that isn't there: nothing a walk does reaches a real one, and no real one is in the pictures.
        let printer = Printer { name: "HP LaserJet 示例".into(), default: true, two_sided: Some(true), description: String::new() };
        app.printer_source = Some(Arc::new(move || vec![printer.clone()]));
        app.options_source = Some(Arc::new(|_| Vec::new()));
        app.default_paper_source = Some(Arc::new(|_| None));
        app.printer_papers_source = Some(Arc::new(|_| Vec::new()));
        app.two_sided_source = Some(Arc::new(|_| Some(true)));
        app.spooler = Some(Arc::new(|pdf, job| {
            println!("  printed {} bytes: {job:?}", pdf.len());
            Ok(String::new())
        }));
        app.preview_opener = Some(Arc::new(|_| Ok(())));
        // Nor does a walk start Word, Excel or PowerPoint: the conversion goes on until the walk ends.
        app.set_office_converter(|_, follow| {
            (follow.step)(Step::Converting(Program::PowerPoint));
            std::thread::sleep(Duration::from_secs(600));
            Err(OfficeProblem::Cancelled)
        });
        app
    });
    halopdf_ui::testing::windows::set_os(&h.ctx, halopdf_host::target::Os::Mac);
    h.input_mut().max_texture_side = Some(8192);
    settle(&mut h);
    let mut walk = Walk { folder: PathBuf::from(folder), files, count: Count::default(), pointer: Pos2::ZERO };
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        let line = line.trim_end_matches(['\n', '\r']);
        if line.is_empty() || line.starts_with("# ") {
            continue;
        }
        let (verb, what) = line.split_once(' ').unwrap_or((line, ""));
        println!("> {line}");
        match walk.line(&mut h, verb, what) {
            Ok(counted) => {
                settle(&mut h);
                if counted {
                    walk.count.steps += 1;
                    let step = walk.count.steps;
                    walk.shot(&mut h, &format!("{step:02}"))?;
                    let say = std::mem::take(&mut walk.count.say);
                    let c = &walk.count;
                    let seen = serde_json::json!({
                        "step": step, "line": line, "say": say, "clicks": c.clicks, "drags": c.drags, "keys": c.keys,
                        "pointer": [walk.pointer.x, walk.pointer.y],
                    });
                    walk.count.log.push(seen);
                    let log = serde_json::to_string_pretty(&walk.count.log).map_err(|e| e.to_string())?;
                    std::fs::write(walk.folder.join("steps.json"), log).map_err(|e| e.to_string())?;
                }
                println!("ok");
            }
            Err(e) => println!("FAILED {e}"),
        }
    }
    // A conversion or a reading that is still going on is left to the end of the process.
    std::mem::forget(h);
    std::process::exit(0);
}
