//! How long the app takes over a document: opening it, turning its pages, organizing and saving them.
//!
//! ```text
//! cargo run --release -p halopdf-ui-egui --example speed -- file.pdf …
//! ```
//! The window is 1440 × 900 at two pixels a point and headless: nothing is presented, and pages are drawn in the background as
//! in the app. The first table has single actions in milliseconds, the second frames: the mean, the median, the slowest
//! twentieth and the slowest of all. A frame over 16.7 ms is one the eye can miss on most screens.

use std::path::Path;
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use halopdf_engine::Edit;
use halopdf_ui_egui::HaloPdfApp;

mod support;

type App = Harness<'static, HaloPdfApp>;

const SIZE: egui::Vec2 = egui::vec2(1440.0, 900.0);
/// How long a page may take to be read.
const PATIENCE: Duration = Duration::from_secs(60);

fn ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

fn once(name: &str, work: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    let start = Instant::now();
    let done = work();
    println!("  {name:<34} {:9.1} ms{}", ms(start.elapsed()), done.as_ref().err().map_or(String::new(), |why| format!("   {why}")));
    done
}

/// Runs `frames` frames, each after `before`, and prints how long they took.
fn frames(h: &mut App, name: &str, frames: usize, before: impl Fn(&mut App, usize)) {
    let mut times: Vec<Duration> = (0..frames)
        .map(|frame| {
            let start = Instant::now();
            before(h, frame);
            h.step();
            start.elapsed()
        })
        .collect();
    times.sort();
    let at = |n: usize| times.get(n).copied().map_or(0.0, ms);
    let mean = ms(times.iter().sum::<Duration>()) / times.len().max(1) as f64;
    let late = times.iter().filter(|time| ms(**time) > 1000.0 / 60.0).count();
    println!(
        "  {name:<34} mean {mean:6.2}   median {:6.2}   95 % {:6.2}   slowest {:7.2} ms   {late} of {} over 16.7 ms",
        at(times.len() / 2),
        at(times.len() * 19 / 20),
        at(times.len().saturating_sub(1)),
        times.len()
    );
}

/// Turns the wheel over the middle of the window, back every sixty frames.
fn wheel(h: &mut App, frame: usize) {
    h.event(egui::Event::PointerMoved(egui::pos2(SIZE.x / 2.0, SIZE.y * 0.6)));
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, if (frame / 60).is_multiple_of(2) { -3.0 } else { 3.0 }),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
        source: egui::MouseWheelSource::Unknown,
    });
}

fn command(h: &mut App, id: &str) -> Result<(), String> {
    let ctx = h.ctx.clone();
    let ran = h.state_mut().execute(&ctx, id);
    h.step();
    if ran { Ok(()) } else { Err(format!("{id} did not run")) }
}

fn change(h: &mut App, edit: Edit) -> Result<(), String> {
    let ctx = h.ctx.clone();
    let made = h.state_mut().apply_edit(&ctx, edit);
    h.step();
    if made { Ok(()) } else { Err("refused".into()) }
}

fn measure(path: &Path) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    println!("{} ({:.1} MB)", path.file_name().unwrap_or_default().to_string_lossy(), bytes.len() as f64 / 1e6);
    let mut h: App = Harness::builder().with_size(SIZE).with_pixels_per_point(2.0).build_eframe(|cc| {
        let spec = craft::ui::InstallSpec::new(craft::host::target::ShellInfo::default(), std::sync::Arc::new(craft::window::system::NoWindows));
        craft::ui::shell::embed::install(&cc.egui_ctx, spec, &halopdf_ui_egui::fonts::ui_fonts(halopdf_ui_egui::i18n::Lang::EN))
            .expect("the runtime installs on a fresh context");
        support::app(&cc.egui_ctx)
    });
    h.run_steps(20);
    once("open, to the first frame", || {
        let ctx = h.ctx.clone();
        h.state_mut().open_bytes(&ctx, "speed.pdf", None, bytes).map_err(|e| e.to_string())?;
        h.step();
        Ok(())
    })?;
    once("then to the first page's text", || {
        let start = Instant::now();
        while !h.state().views.first().is_some_and(|view| view.has_page_text(0)) {
            if start.elapsed() > PATIENCE {
                return Err("not read".into());
            }
            h.step();
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok(())
    })?;
    let pages = h.state().session.docs().first().map_or(0, |doc| doc.info.pages.len());
    h.run_steps(20);
    frames(&mut h, "nothing happens", 120, |_, _| ());
    frames(&mut h, "scrolling", 360, wheel);
    frames(&mut h, "next page", 60.min(pages), |h, _| _ = command(h, "view.next_page"));
    frames(&mut h, "zooming in and out", 40, |h, frame| _ = command(h, if (frame / 5).is_multiple_of(2) { "view.zoom.in" } else { "view.zoom.out" }));
    once("to the last page", || command(&mut h, "view.last_page"))?;
    once("to the first page", || command(&mut h, "view.first_page"))?;
    // A file that may not be changed is only looked at.
    let _ = once("organize pages", || command(&mut h, "page.organize"));
    frames(&mut h, "scrolling the page thumbnails", 240, wheel);
    let _ = once("turn a page", || change(&mut h, Edit::RotatePages { pages: vec![0], degrees: 90 }));
    if pages > 2 {
        let _ = once("delete a page", || change(&mut h, Edit::DeletePages { pages: vec![pages / 2] }));
    }
    let _ = once("undo", || command(&mut h, "edit.undo"));
    let _ = once("redo", || command(&mut h, "edit.redo"));
    let id = h.state().session.docs().first().map(|doc| doc.id).ok_or("no document")?;
    let _ = once("write the file", || h.state().session.save_bytes(id).map(|_| ()).map_err(|e| e.to_string()));
    Ok(())
}

fn main() -> Result<(), String> {
    let files: Vec<String> = std::env::args().skip(1).collect();
    if files.is_empty() {
        return Err("which files?".into());
    }
    for file in &files {
        measure(Path::new(file)).map_err(|why| format!("{file}: {why}"))?;
        println!();
    }
    Ok(())
}
