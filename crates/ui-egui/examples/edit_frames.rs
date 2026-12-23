//! Frame time while the text of a page is edited: typing, and selecting with the pointer
//! (docs/refactor/35-office-ui.md, "每个任务的完成标准" 6).
//!
//! ```text
//! cargo run -p halopdf-ui-egui --example edit_frames -- [--frames 240]
//! ```
//! A paragraph of twenty rows is open in a window of 1440 × 900. Each case runs the frames headless (no rendering, as the UI
//! tests run) after a warm-up, and prints the mean, the median and the slowest twentieth of one frame in milliseconds.
//! "open" changes nothing, "typing" puts a letter in every frame, "selecting" moves the end of the selection every frame.

use std::time::{Duration, Instant};

use egui_kittest::Harness;
use halopdf_engine::Session;
use halopdf_ui_egui::HaloPdfApp;

mod support;

const SIZE: egui::Vec2 = egui::vec2(1440.0, 900.0);

fn document() -> Result<Vec<u8>, String> {
    let row = "A row of the paragraph that is open to measure how long a frame takes\n";
    Session::new().create_from_text("t", &row.repeat(20)).map(|bytes| bytes.to_vec()).map_err(|e| e.to_string())
}

/// Runs `frames` frames, each after the events `events` gives for it, and returns the time of each.
fn measure(h: &mut Harness<'_, HaloPdfApp>, frames: usize, events: impl Fn(usize) -> Vec<egui::Event>) -> Vec<Duration> {
    let mut times = Vec::with_capacity(frames);
    for frame in 0..frames {
        for event in events(frame) {
            h.input_mut().events.push(event);
        }
        let start = Instant::now();
        h.step();
        times.push(start.elapsed());
    }
    times
}

fn report(name: &str, mut times: Vec<Duration>) {
    times.sort();
    let ms = |at: usize| times.get(at).map_or(0.0, |d| d.as_secs_f64() * 1000.0);
    let mean = times.iter().sum::<Duration>().as_secs_f64() * 1000.0 / times.len().max(1) as f64;
    let (median, slow) = (ms(times.len() / 2), ms(times.len() * 19 / 20));
    println!("{name:<12} mean {mean:6.2} ms   median {median:6.2} ms   95 % {slow:6.2} ms   ({} frames)", times.len());
}

fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let mut frames = 240usize;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--frames" => frames = args.next().and_then(|v| v.parse().ok()).ok_or("bad --frames")?,
            other => return Err(format!("unknown option {other}")),
        }
    }
    let bytes = document()?;
    let mut h = Harness::builder().with_size(SIZE).build_eframe(move |cc| {
        let spec = craft::ui::InstallSpec::new(craft::host::target::ShellInfo::default(), std::sync::Arc::new(craft::window::system::NoWindows));
        craft::ui::shell::embed::install(&cc.egui_ctx, spec, &halopdf_ui_egui::fonts::ui_fonts(halopdf_ui_egui::i18n::Lang::EN))
            .expect("the runtime installs on a fresh context");
        let mut app = support::app(&cc.egui_ctx);
        if let Err(e) = app.open_bytes(&cc.egui_ctx, "text.pdf", None, bytes) {
            eprintln!("edit_frames: {e}");
        }
        app
    });
    h.run_steps(20);
    let ctx = h.ctx.clone();
    if !h.state_mut().execute(&ctx, "edit.edit_text") {
        return Err("Edit text did not start".into());
    }
    h.run_steps(10);
    let page = h.state().views.first().and_then(|view| view.page_screen_rect(0)).ok_or("the page isn't on screen")?;
    let block = h.state().session.docs().first().and_then(|doc| doc.text_blocks(0).into_iter().next()).ok_or("the page has no text")?;
    let (width, height) = h.state().session.docs().first().and_then(|doc| doc.info.pages.first()).map(|p| (p.width, p.height)).ok_or("no page")?;
    let scale = page.width() / width;
    let place = |x: f64, y: f64| page.min + egui::vec2(x as f32, height - y as f32) * scale;
    let [x0, y0, x1, y1] = block.rect;
    let at = place(x0 + 60.0, y1 - 8.0);
    for event in [egui::Event::PointerMoved(at), button(at, true), button(at, false)] {
        h.input_mut().events.push(event);
        h.step();
    }
    h.run_steps(60);
    let rows = h.state().views.first().and_then(|view| view.session.line_editor.as_ref()).ok_or("the paragraph didn't open")?.text.lines().count();
    println!("a paragraph of {rows} rows");
    report("open", measure(&mut h, frames, |_| Vec::new()));
    let far = |frame: usize| {
        place(x0 + 5.0 + (frame * 7 % 60) as f64 / 60.0 * (x1 - x0 - 10.0), (y1 - 8.0 - (frame % 100) as f64 / 100.0 * (y1 - y0)).max(y0))
    };
    h.input_mut().events.push(egui::Event::PointerMoved(at));
    h.input_mut().events.push(button(at, true));
    h.step();
    report("selecting", measure(&mut h, frames, |frame| vec![egui::Event::PointerMoved(far(frame))]));
    let selected =
        h.state().views.first().and_then(|view| view.session.line_editor.as_ref()).and_then(|ed| ed.selection).map_or(0, |s| s.range().len());
    if selected < 200 {
        return Err(format!("only {selected} letters were selected"));
    }
    h.input_mut().events.push(button(at, false));
    h.run_steps(40);
    // The caret alone, so that each letter is put in.
    for pressed in [true, false] {
        h.input_mut().events.push(button(at, pressed));
        h.step();
    }
    h.run_steps(20);
    report("typing", measure(&mut h, frames, |frame| vec![egui::Event::Text(if frame % 6 == 5 { " " } else { "a" }.into())]));
    let typed = h.state().views.first().and_then(|view| view.session.line_editor.as_ref()).map_or(0, |ed| ed.text.matches("aaaaa").count());
    if typed == 0 {
        return Err("nothing was typed".into());
    }
    Ok(())
}
