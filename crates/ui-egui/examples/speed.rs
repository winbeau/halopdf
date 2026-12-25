//! How long the app takes over a document: opening it, turning its pages, organizing and saving them.
//!
//! ```text
//! cargo run --release -p halopdf-ui-egui --example speed -- file.pdf …
//! ```
//! The window is 1440 × 900 at two pixels a point and headless: nothing is presented, and pages are drawn in the background as
//! in the app. The first table has single actions in milliseconds, the second frames: the mean, the median, the slowest
//! twentieth and the slowest of all. A frame over 16.7 ms is one the eye can miss on most screens. A step of `scrolling`
//! and of `next page` is two frames, since the test harness gives each event, and each command, a frame of its own; the
//! lines `one frame` have one each. The changes of a field and a comment are timed twice: to the next frame, and to the
//! page's new picture.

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

/// Turns the wheel with the pointer where it is: one event, so one frame.
fn wheel_alone(h: &mut App, frame: usize) {
    h.input_mut().events.push(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, if (frame / 60).is_multiple_of(2) { -3.0 } else { 3.0 }),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
        source: egui::MouseWheelSource::Unknown,
    });
}

/// Makes `edit`, prints how long it is to the next frame, and runs frames until the current page's picture has it.
fn change_and_draw(h: &mut App, name: &str, edit: Edit) -> Result<(), String> {
    let start = Instant::now();
    once(name, || change(h, edit))?;
    while !h.state().views.first().is_some_and(|view| view.shows_current_page_as_it_is()) {
        if start.elapsed() > PATIENCE {
            return Err("not drawn".into());
        }
        h.step();
        std::thread::sleep(Duration::from_millis(1));
    }
    println!("  {:<34} {:9.1} ms", "  … to the page's new picture", ms(start.elapsed()));
    Ok(())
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
        let spec = halopdf_ui::InstallSpec::new(halopdf_host::target::ShellInfo::default(), std::sync::Arc::new(halopdf_window::system::NoWindows));
        halopdf_ui::shell::embed::install(&cc.egui_ctx, spec, &halopdf_ui_egui::fonts::ui_fonts(halopdf_ui_egui::i18n::Lang::EN))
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
    frames(&mut h, "scrolling, one frame", 240, wheel_alone);
    frames(&mut h, "next page", 60.min(pages), |h, _| _ = command(h, "view.next_page"));
    frames(&mut h, "zooming in and out", 40, |h, frame| _ = command(h, if (frame / 5).is_multiple_of(2) { "view.zoom.in" } else { "view.zoom.out" }));
    once("to the last page", || command(&mut h, "view.last_page"))?;
    once("to the first page", || command(&mut h, "view.first_page"))?;
    h.run_steps(20);
    let (field, comment) = h.state().session.docs().first().map_or((None, None), |doc| {
        let field = doc.form.on_page(0).find(|w| w.of.kind == halopdf_engine::FormFieldKind::Text && !w.at.hidden && !w.at.read_only);
        (field.map(|w| w.of.name.clone()), doc.info.annotations.on_page(0).find(|(_, a)| a.is_comment()).map(|(_, a)| a.index))
    });
    if let Some(name) = field {
        for (n, line) in ["fill in a field", "fill it in again", "and once more"].into_iter().enumerate() {
            let value = halopdf_engine::FieldValue::Text(format!("{n}"));
            let _ = change_and_draw(&mut h, line, Edit::SetFieldValue { name: name.clone(), value });
        }
    }
    if let Some(index) = comment {
        for (n, line) in ["change a comment", "change it again"].into_iter().enumerate() {
            let _ = change_and_draw(&mut h, line, Edit::SetAnnotationContents { page: 0, index, text: format!("said {n}") });
        }
    }
    // A file that may not be changed is only looked at.
    let _ = once("organize pages", || command(&mut h, "page.organize"));
    frames(&mut h, "scrolling the page thumbnails", 240, wheel);
    let _ = once("turn a page", || change(&mut h, Edit::RotatePages { pages: vec![0], degrees: 90 }));
    let _ = once("turn it again", || change(&mut h, Edit::RotatePages { pages: vec![0], degrees: 90 }));
    let _ = once("undo a turn", || command(&mut h, "edit.undo"));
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
