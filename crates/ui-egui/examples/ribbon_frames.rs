//! Frame time of the shell with a document open, the ribbon shown and minimised: the number a ribbon change must not
//! make worse (docs/refactor/35-office-ui.md, "每个任务的完成标准" 6).
//!
//! ```text
//! cargo run -p halopdf-ui-egui --example ribbon_frames -- [--frames 120] [--size 1440x900]
//! ```
//! Each case runs the frames headless (no rendering, as the UI tests run) after a warm-up, and prints the mean and the
//! median of one frame in milliseconds. "resize" alternates the window width every frame, so the ribbon measures its
//! groups at every level again, as it does while a window is being resized. "scrolling" turns the wheel over a document of
//! many pages every frame, back and forth.

use std::time::{Duration, Instant};

use egui_kittest::Harness;
use halopdf_engine::Session;
use halopdf_ui_egui::HaloPdfApp;

mod support;

/// `lines` lines of text on as many pages as they take.
fn document(lines: usize) -> Result<Vec<u8>, String> {
    let session = Session::new();
    session
        .create_from_text("t", &"A line of the pages to measure the ribbon over.\n".repeat(lines))
        .map(|bytes| bytes.to_vec())
        .map_err(|e| e.to_string())
}

/// Runs `frames` frames and returns the time of each.
fn measure(harness: &mut Harness<'_, HaloPdfApp>, frames: usize, resize: Option<(egui::Vec2, egui::Vec2)>) -> Vec<Duration> {
    let mut times = Vec::with_capacity(frames);
    for frame in 0..frames {
        if let Some((a, b)) = resize {
            harness.set_size(if frame % 2 == 0 { a } else { b });
        }
        let start = Instant::now();
        harness.step();
        times.push(start.elapsed());
    }
    times
}

/// Scrolls the pages with the wheel for `frames` frames, turning round every 60, and returns the time of each.
fn measure_scrolling(harness: &mut Harness<'_, HaloPdfApp>, frames: usize, at: egui::Pos2) -> Vec<Duration> {
    let mut times = Vec::with_capacity(frames);
    for frame in 0..frames {
        let lines = if frame / 60 % 2 == 0 { -3.0 } else { 3.0 };
        harness.event(egui::Event::PointerMoved(at));
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, lines),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Unknown,
        });
        let start = Instant::now();
        harness.step();
        times.push(start.elapsed());
    }
    times
}

fn report(name: &str, mut times: Vec<Duration>) {
    times.sort();
    let mean = times.iter().sum::<Duration>().as_secs_f64() * 1000.0 / times.len().max(1) as f64;
    let median = times.get(times.len() / 2).map_or(0.0, |d| d.as_secs_f64() * 1000.0);
    println!("{name:<28} mean {mean:7.2} ms   median {median:7.2} ms   ({} frames)", times.len());
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let (mut frames, mut size) = (120usize, egui::vec2(1440.0, 900.0));
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--frames" => frames = args.next().and_then(|v| v.parse().ok()).ok_or("bad --frames")?,
            "--size" => {
                let v = args.next().unwrap_or_default();
                let (w, h) = v.split_once('x').ok_or("--size WxH")?;
                size = egui::vec2(w.parse().map_err(|_| "bad width")?, h.parse().map_err(|_| "bad height")?);
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let (bytes, long) = (document(2)?, document(1000)?);
    let mut harness = Harness::builder().with_size(size).with_pixels_per_point(2.0).build_eframe(move |cc| {
        let spec = halopdf_ui::InstallSpec::new(halopdf_host::target::ShellInfo::default(), std::sync::Arc::new(halopdf_window::system::NoWindows));
        halopdf_ui::shell::embed::install(&cc.egui_ctx, spec, &halopdf_ui_egui::fonts::ui_fonts(halopdf_ui_egui::i18n::Lang::EN))
            .expect("the runtime installs on a fresh context");
        let mut app = support::app(&cc.egui_ctx);
        if let Err(e) = app.open_bytes(&cc.egui_ctx, "measure.pdf", None, bytes.clone()) {
            eprintln!("ribbon_frames: {e}");
        }
        app
    });
    harness.run_steps(30);
    for name in ["home", "insert", "draw", "layout", "forms", "review", "convert"] {
        harness.state_mut().set_option(&egui::Context::default(), "ribbon-tab", name)?;
        harness.run_steps(10);
        report(&format!("ribbon {name}"), measure(&mut harness, frames, None));
    }
    harness.state_mut().set_option(&egui::Context::default(), "ribbon-tab", "home")?;
    harness.run_steps(10);
    let narrow = egui::vec2(size.x * 0.7, size.y);
    report("ribbon home, resizing", measure(&mut harness, frames, Some((size, narrow))));
    harness.set_size(size);
    harness.state_mut().ribbon_minimised = true;
    harness.run_steps(10);
    report("ribbon minimised", measure(&mut harness, frames, None));
    harness.state_mut().ribbon_minimised = false;
    let ctx = harness.ctx.clone();
    harness.state_mut().open_bytes(&ctx, "scroll.pdf", None, long).map_err(|e| e.to_string())?;
    harness.run_steps(30);
    let front = harness.state().active.unwrap_or(0);
    let before = harness.state().views.get(front).map(|view| view.current());
    let times = measure_scrolling(&mut harness, frames.min(60), egui::pos2(size.x / 2.0, size.y * 0.7));
    if harness.state().views.get(front).map(|view| view.current()) == before {
        return Err("the pages did not scroll".into());
    }
    report("scrolling", times);
    report("scrolling back and forth", measure_scrolling(&mut harness, frames * 2, egui::pos2(size.x / 2.0, size.y * 0.7)));
    // What the ribbon takes of it: the other tabs, and none of it.
    for name in ["insert", "view"] {
        harness.state_mut().set_option(&egui::Context::default(), "ribbon-tab", name)?;
        harness.run_steps(10);
        report(&format!("scrolling, ribbon {name}"), measure_scrolling(&mut harness, frames, egui::pos2(size.x / 2.0, size.y * 0.7)));
    }
    harness.state_mut().ribbon_minimised = true;
    harness.run_steps(10);
    report("scrolling, ribbon minimised", measure_scrolling(&mut harness, frames, egui::pos2(size.x / 2.0, size.y * 0.7)));
    Ok(())
}
