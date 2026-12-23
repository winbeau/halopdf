//! Pictures of the status bar, every pane and the right-click menus in the real shell, and how long a frame takes while the
//! zoom slider is dragged and the thumbnails scroll.
//!
//! ```text
//! cargo run -p halopdf-ui-egui --example pane_shots -- <folder> <document.pdf> [zh-hans] [dark] [1100x700] [narrow] [time]
//! ```
//! `narrow` makes each pane as narrow as it goes; `time` measures instead of taking pictures.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use craft::behavior::dock::{Action, Permissions};
use egui::accesskit::Role;
use egui::{Pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use halopdf_ui_egui::HaloPdfApp;
use halopdf_ui_egui::i18n::{Lang, tr};
use halopdf_ui_egui::side_panels::PanelId;

mod support;

type App = Harness<'static, HaloPdfApp>;

/// The search comes last: its field has the keyboard, which then goes on to another control.
const PANELS: [&str; 11] =
    ["pages", "bookmarks", "comments", "layers", "attachments", "signatures", "fields", "accessibility", "tags", "compare", "search"];
const TOOLS: [&str; 9] = ["edit", "organize", "form", "fill_sign", "redact", "measure", "stamp", "comments", "export"];

struct Shots {
    folder: PathBuf,
    suffix: String,
    lang: Lang,
    narrow: bool,
}

fn settle(h: &mut App) {
    for _ in 0..400 {
        h.run_steps(2);
        if !h.state().render_pending() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    h.run_steps(4);
}

fn button(h: &mut App, at: Pos2, button: egui::PointerButton) {
    h.hover_at(at);
    h.run_steps(2);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: at, button, pressed, modifiers: Default::default() });
        h.run_steps(2);
    }
}

/// The place `x`, `y` of the first page, as shares of it.
fn at(h: &App, x: f32, y: f32) -> Result<Pos2, String> {
    let rect = h.state().views.first().and_then(|view| view.page_screen_rect(0)).ok_or("no page on screen")?;
    Ok(rect.min + rect.size() * vec2(x, y))
}

impl Shots {
    fn take(&self, h: &mut App, name: &str) -> Result<(), String> {
        settle(h);
        let path = self.folder.join(format!("{name}{}.png", self.suffix));
        h.render()?.save(&path).map_err(|e| e.to_string())?;
        eprintln!("{}", path.display());
        Ok(())
    }

    fn option(&self, h: &mut App, key: &str, value: &str) -> Result<(), String> {
        let ctx = h.ctx.clone();
        h.state_mut().set_option(&ctx, key, value).map_err(|e| format!("{key} {value}: {e}"))?;
        h.run_steps(4);
        Ok(())
    }

    fn run(&self, h: &mut App, command: &str) {
        let ctx = h.ctx.clone();
        h.state_mut().execute(&ctx, command);
        h.run_steps(4);
    }

    fn at_its_least(&self, h: &mut App, panel: PanelId) {
        if self.narrow {
            let dock = std::sync::Arc::make_mut(&mut h.state_mut().dock);
            if let Err(e) = dock.apply(Action::resize_column(panel, 1.0), false, |_: &PanelId| Permissions::ALL) {
                eprintln!("{panel:?}: {e:?}");
            }
            h.run_steps(4);
        }
    }

    fn all(&self, h: &mut App) -> Result<(), String> {
        std::thread::sleep(Duration::from_millis(1200));
        h.run_steps(90);
        self.take(h, "状态栏")?;
        let (from, to) = (at(h, 0.2, 0.21)?, at(h, 0.8, 0.27)?);
        h.hover_at(from);
        h.run_steps(2);
        h.event(egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
        for step in 1..=6 {
            h.event(egui::Event::PointerMoved(from.lerp(to, step as f32 / 6.0)));
            h.run_steps(1);
        }
        h.event(egui::Event::PointerButton { pos: to, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
        h.run_steps(4);
        self.take(h, "状态栏-选中文字")?;
        button(h, from.lerp(to, 0.5), egui::PointerButton::Secondary);
        self.take(h, "右键-文字")?;
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        let percent = |node: &egui_kittest::Node<'_>| {
            use egui_kittest::kittest::NodeT as _;
            node.accesskit_node().label().is_some_and(|label| label.ends_with('%'))
        };
        let percent = h.query_all_by_role(Role::Button).filter(percent).last().map(|node| node.rect().center());
        button(h, percent.ok_or("no percentage")?, egui::PointerButton::Primary);
        self.take(h, "缩放对话框")?;
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        for panel in PANELS {
            self.option(h, "panel", panel)?;
            if panel == "search" {
                self.run(h, "edit.advanced_search");
                h.event(egui::Event::Text("图书馆".into()));
                h.run_steps(20);
            }
            if let Some(id) = PanelId::parse(panel) {
                self.at_its_least(h, id);
            }
            self.take(h, &format!("窗格-{panel}"))?;
        }
        self.option(h, "panel", "none")?;
        h.hover_at(Pos2::new(700.0, 20.0));
        for tool in TOOLS {
            if self.option(h, "tool", tool).is_err() {
                continue;
            }
            self.at_its_least(h, PanelId::Tools);
            self.take(h, &format!("右侧-{tool}"))?;
        }
        self.run(h, "form.calculation_order");
        self.at_its_least(h, PanelId::Tools);
        self.take(h, "右侧-计算顺序")?;
        self.option(h, "left", "closed")?;
        h.state_mut().quick_tool = halopdf_ui_egui::QuickTool::Select;
        self.option(h, "panel", "bookmarks")?;
        self.run(h, "edit.edit_text");
        self.take(h, "左右两个窗格")?;
        self.option(h, "left", "closed")?;
        h.state_mut().quick_tool = halopdf_ui_egui::QuickTool::Select;
        if self.narrow {
            return Ok(());
        }
        // The right-click menus of what is on the page and in the pane.
        for (name, x, y) in [("页面", 0.75, 0.45), ("批注", 0.3, 0.165)] {
            let place = at(h, x, y)?;
            button(h, place, egui::PointerButton::Primary);
            button(h, place, egui::PointerButton::Secondary);
            self.take(h, &format!("右键-{name}"))?;
            h.key_press(egui::Key::Escape);
            h.run_steps(3);
        }
        for (panel, title, y) in [("pages", "Page thumbnails", 260.0), ("bookmarks", "Bookmarks", 150.0)] {
            self.option(h, "panel", panel)?;
            settle(h);
            let pane = h.query_all_by_role_and_label(Role::TabPanel, tr(self.lang, title)).next().ok_or(format!("no pane {panel}"))?.rect();
            button(h, pane.left_top() + vec2(pane.width() * 0.4, y), egui::PointerButton::Secondary);
            self.take(h, &format!("右键-{panel}"))?;
            h.key_press(egui::Key::Escape);
            h.run_steps(3);
        }
        // The other panels of the navigation pane.
        let more = h.query_all_by_role_and_label(Role::Button, tr(self.lang, "More panes")).next().map(|node| node.rect().center());
        button(h, more.ok_or("no other panes")?, egui::PointerButton::Primary);
        self.take(h, "导航窗格-更多")
    }
}

fn report(name: &str, mut times: Vec<Duration>) {
    times.sort();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let mean = times.iter().sum::<Duration>().as_secs_f64() * 1000.0 / times.len().max(1) as f64;
    let part = |share: f64| times.get(((times.len() as f64 * share) as usize).min(times.len().saturating_sub(1))).copied().unwrap_or_default();
    println!("{name:<24} mean {mean:6.2} ms   median {:6.2} ms   95% {:6.2} ms   ({} frames)", ms(part(0.5)), ms(part(0.95)), times.len());
}

fn measure(h: &mut App, lang: Lang) -> Result<(), String> {
    let slider = h.query_all_by_role_and_label(Role::Slider, tr(lang, "Zoom")).next().ok_or("no slider")?.rect();
    let mut times = Vec::new();
    h.hover_at(slider.center());
    h.run_steps(2);
    h.event(egui::Event::PointerButton { pos: slider.center(), button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
    for frame in 0..180 {
        let x = slider.center().x + (frame as f32 / 20.0).sin() * slider.width() * 0.4;
        h.event(egui::Event::PointerMoved(Pos2::new(x, slider.center().y)));
        let start = Instant::now();
        h.step();
        times.push(start.elapsed());
    }
    h.event(egui::Event::PointerButton { pos: slider.center(), button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
    settle(h);
    report("zoom slider", times);
    let ctx = h.ctx.clone();
    h.state_mut().set_option(&ctx, "panel", "pages").map_err(|e| e.to_string())?;
    settle(h);
    let pane = h.query_all_by_role_and_label(Role::TabPanel, tr(lang, "Page thumbnails")).next().ok_or("no thumbnails")?.rect();
    let mut times = Vec::new();
    for frame in 0..240 {
        h.event(egui::Event::PointerMoved(pane.center()));
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: vec2(0.0, if frame / 60 % 2 == 0 { -3.0 } else { 3.0 }),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Unknown,
        });
        let start = Instant::now();
        h.step();
        times.push(start.elapsed());
    }
    report("thumbnails scrolling", times);
    let mut times = Vec::new();
    settle(h);
    for _ in 0..120 {
        let start = Instant::now();
        h.step();
        times.push(start.elapsed());
    }
    report("standing still", times);
    Ok(())
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, document, rest @ ..] = args.as_slice() else {
        return Err("usage: pane_shots <folder> <document.pdf> [language] [dark] [WxH] [narrow] [time]".into());
    };
    let has = |word: &str| rest.iter().any(|a| a == word);
    let size = rest.iter().find_map(|a| a.split_once('x').and_then(|(w, h)| Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))));
    let (width, height) = size.unwrap_or((1440.0, 900.0));
    let code = rest.iter().find(|a| Lang::from_code(a).is_some()).map_or("en", String::as_str).to_owned();
    let lang = Lang::from_code(&code).ok_or("no such language")?;
    let mut suffix = String::new();
    for (on, part) in [(size.is_some(), format!("-{width}x{height}")), (has("narrow"), "-最窄".into()), (has("dark"), "-深色".into())] {
        if on {
            suffix.push_str(&part);
        }
    }
    let bytes = std::fs::read(document).map_err(|e| e.to_string())?;
    let (language, theme) = (code, if has("dark") { "dark" } else { "light" });
    let mut h: App = Harness::builder().with_size(vec2(width, height)).with_pixels_per_point(2.0).build_eframe(move |cc| {
        let spec = craft::ui::InstallSpec::new(craft::host::target::ShellInfo::default(), std::sync::Arc::new(craft::window::system::NoWindows));
        craft::ui::shell::embed::install(&cc.egui_ctx, spec, &halopdf_ui_egui::fonts::ui_fonts(Lang::EN)).expect("the runtime installs");
        let mut app = support::app(&cc.egui_ctx);
        for (key, value) in [("language", language.as_str()), ("theme", theme), ("author", "张三")] {
            if let Err(e) = app.set_option(&cc.egui_ctx, key, value) {
                eprintln!("{key}: {e}");
            }
        }
        app.open_bytes(&cc.egui_ctx, "城市公共图书馆服务报告.pdf", None, bytes).expect("the document opens");
        app.units = halopdf_ui_egui::units::Unit::Millimetres;
        app
    });
    h.run_steps(5);
    settle(&mut h);
    if has("time") {
        return measure(&mut h, lang);
    }
    Shots { folder: PathBuf::from(folder), suffix, lang, narrow: has("narrow") }.all(&mut h)
}
