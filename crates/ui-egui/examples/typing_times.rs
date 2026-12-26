//! How long a line of a page takes to open, and each letter typed in it to be seen, in the real shell without a window.
//!
//! ```text
//! cargo run --release -p halopdf-ui-egui --example typing_times -- page.pdf <x>,<y> <text> [<x>,<y> <text> …]
//! ```
//! A place is in points from the first page's top left. For each it prints how long it took from the press until letters can be
//! typed where the page will have them, from a key to its picture (the median and the slowest), and the longest pass of all:
//! that long the interface did nothing else. Passes come 16 milliseconds apart, as on a screen.

use std::path::Path;
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use halopdf_ui_egui::HaloPdfApp;

mod support;

type App = Harness<'static, HaloPdfApp>;

const PASS: Duration = Duration::from_millis(16);
/// How long anything is waited for.
const PATIENCE: Duration = Duration::from_secs(60);

fn ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

/// One pass. How long it took, and then the rest of its 16 milliseconds.
fn pass(h: &mut App) -> Duration {
    let start = Instant::now();
    h.step();
    let took = start.elapsed();
    std::thread::sleep(PASS.saturating_sub(took));
    took
}

/// Passes until nothing is being worked out any more. How long that took to the end of the pass that showed it, and the longest pass.
fn until_done(h: &mut App) -> (Duration, Duration) {
    let start = Instant::now();
    let (mut longest, mut done) = (Duration::ZERO, Duration::ZERO);
    let mut quiet = 0;
    while quiet < 3 && start.elapsed() < PATIENCE {
        longest = longest.max(pass(h));
        if h.state().render_pending() || h.state().ocr_run.is_some() {
            quiet = 0;
        } else {
            quiet += 1;
            if quiet == 1 {
                done = start.elapsed();
            }
        }
    }
    (done, longest)
}

fn median(times: &mut [Duration]) -> f64 {
    times.sort();
    times.get(times.len() / 2).copied().map_or(0.0, ms)
}

/// Opens the text at `at` and types `text` in it.
fn measure(h: &mut App, at: &str, text: &str) -> Result<(), String> {
    let (x, y) = at.split_once(',').and_then(|(x, y)| Some((x.parse::<f32>().ok()?, y.parse::<f32>().ok()?))).ok_or("a place is x,y")?;
    let width = h.state().session.docs().first().and_then(|doc| doc.info.pages.first()).ok_or("the file has no page")?.width;
    let page = h.state().views.first().and_then(|view| view.page_screen_rect(0)).ok_or("the page isn't on screen")?;
    let pos = page.min + egui::vec2(x, y) * (page.width() / width);
    h.hover_at(pos);
    until_done(h);
    let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    h.event(button(true));
    let first = pass(h);
    h.event(button(false));
    let second = pass(h);
    let (opened, longest) = until_done(h);
    let Some(editor) = h.state().views.first().and_then(|view| view.session.line_editor.as_ref()) else {
        println!("  {at}: nothing opens");
        return Ok(());
    };
    let title: String = editor.text.chars().take(14).collect();
    println!("  {title}: opens in {:.0} ms, longest pass {:.1} ms", ms(first + second + opened), ms(first.max(second).max(longest)));
    let (mut seen, mut passes) = (Vec::new(), Vec::new());
    for letter in text.chars() {
        h.event(egui::Event::Text(letter.into()));
        let (done, longest) = until_done(h);
        seen.push(done);
        passes.push(longest);
    }
    let kept = h.state().views.first().and_then(|view| view.session.line_editor.as_ref()).is_some_and(|ed| ed.has_typing());
    let slowest = seen.iter().max().copied().map_or(0.0, ms);
    println!(
        "      a letter is seen after {:.0} ms (slowest {slowest:.0}), longest pass {:.1} ms{}",
        median(&mut seen),
        passes.iter().max().copied().map_or(0.0, ms),
        if kept { "" } else { ", none of them stays" }
    );
    h.event(egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND });
    let applied = pass(h);
    let (done, longest) = until_done(h);
    println!(
        "      applied in {:.0} ms, page drawn after {:.0} ms, longest pass {:.1} ms",
        ms(applied),
        ms(applied + done),
        ms(applied.max(longest))
    );
    Ok(())
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let file = args.next().ok_or("usage: typing_times <page.pdf> <x>,<y> <text> …")?;
    let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
    let name = Path::new(&file).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let mut h = Harness::builder().with_size(egui::vec2(1440.0, 900.0)).with_pixels_per_point(2.0).allow_missing_glyphs().build_eframe(move |cc| {
        let spec = halopdf_ui::InstallSpec::new(halopdf_host::target::ShellInfo::default(), std::sync::Arc::new(halopdf_window::system::NoWindows));
        halopdf_ui::shell::embed::install(&cc.egui_ctx, spec, &halopdf_ui_egui::fonts::ui_fonts(halopdf_ui_egui::i18n::Lang::EN))
            .expect("the runtime installs on a fresh context");
        let mut app = support::app(&cc.egui_ctx);
        if let Err(why) = app.open_bytes(&cc.egui_ctx, &name, Some(file.clone()), bytes) {
            eprintln!("{file}: {why}");
        }
        app
    });
    h.run_steps(4);
    let ctx = h.ctx.clone();
    h.state_mut().execute(&ctx, "edit.edit_text");
    until_done(&mut h);
    let rest: Vec<String> = args.collect();
    for pair in rest.chunks(2) {
        let [at, text] = pair else { return Err("each place needs a text".into()) };
        measure(&mut h, at, text)?;
    }
    Ok(())
}
