//! Frame time while the text of a page is edited: typing, and selecting with the pointer
//! (docs/refactor/35-office-ui.md, "每个任务的完成标准" 6).
//!
//! ```text
//! cargo run -p halopdf-ui-egui --example edit_frames -- [--frames 240]
//! ```
//! A paragraph of twenty rows is open in a window of 1440 × 900. Each case runs the frames headless (no rendering, as the UI
//! tests run) after a warm-up, and prints the mean, the median and the slowest twentieth of one frame in milliseconds.
//! "open" changes nothing, "typing" puts a letter in every frame, "selecting" moves the end of the selection every frame.
//! "font list" is the frames from the press that opens the list of the ribbon's font box until it is still, and "in the
//! list" turns the wheel over it every frame, over the fonts of this machine: here the slowest frame counts, since what a
//! row shows is made when it first comes into view.
//!
//! "new font" is not a frame but the change itself: all twenty rows put in the font of a file, on the document, and
//! "drawn" that with the page drawn after it, at two pixels a point, as the preview of the font list does it.

use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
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
    let slowest = ms(times.len().saturating_sub(1));
    println!("{name:<12} mean {mean:6.2} ms   median {median:6.2} ms   95 % {slow:6.2} ms   slowest {slowest:6.2} ms   ({} frames)", times.len());
}

/// Gives the twenty rows another font, each time from the start.
fn font_change(bytes: &[u8]) -> Result<(), String> {
    use halopdf_engine::{BlockStyle, Edit, FontSource, LetterFonts, RangeStyle};
    let mut session = Session::new();
    let id = session.open("font.pdf", None, std::sync::Arc::new(bytes.to_vec()), None).map_err(|e| e.to_string())?;
    let file = std::sync::Arc::new(halopdf_fonts::INTER_REGULAR.to_vec());
    let doc = session.get(id).ok_or("the document didn't open")?;
    let text = doc.text_blocks(0).first().ok_or("the page has no text")?.editor_text.clone();
    let range = RangeStyle { range: 0..text.len(), fonts: LetterFonts::all(FontSource::File(file)), ..Default::default() };
    let edit = Edit::EditTextBlock { page: 0, block: 0, text, style: BlockStyle { ranges: vec![range], ..Default::default() } };
    let mut drawn = Vec::new();
    for _ in 0..20 {
        let start = Instant::now();
        doc.format_preview(0).ok_or("no preview")?.render(std::slice::from_ref(&edit), 2.0)?;
        drawn.push(start.elapsed());
    }
    let mut changed = Vec::new();
    for _ in 0..20 {
        let start = Instant::now();
        session.apply(id, edit.clone()).map_err(|e| e.to_string())?;
        changed.push(start.elapsed());
        session.undo(id).map_err(|e| e.to_string())?;
    }
    report("new font", changed);
    report("drawn", drawn);
    Ok(())
}

fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }
}

/// The font box of the ribbon.
fn font_box(h: &Harness<'_, HaloPdfApp>) -> Option<egui::Rect> {
    let boxes = [Role::ComboBox, Role::EditableComboBox];
    let found = h.query_all_by(|n| n.label().as_deref() == Some("Font") && boxes.contains(&n.role())).map(|n| n.rect()).next();
    found
}

/// Opens the list of the font box and scrolls to its end and back.
fn font_list(h: &mut Harness<'_, HaloPdfApp>) -> Result<(), String> {
    // The installed fonts are looked for in the background.
    let start = Instant::now();
    while h.state().installed_fonts_pending() {
        if start.elapsed() > Duration::from_secs(60) {
            return Err("the installed fonts were not found".into());
        }
        h.step();
        std::thread::sleep(Duration::from_millis(20));
    }
    h.run_steps(30);
    let field = font_box(h).ok_or("the ribbon has no font box")?;
    let arrow = field.right_center() - egui::vec2(8.0, 0.0);
    h.input_mut().events.push(egui::Event::PointerMoved(arrow));
    h.step();
    h.input_mut().events.push(button(arrow, true));
    h.step();
    report("font list", measure(h, 30, |frame| if frame == 0 { vec![button(arrow, false)] } else { Vec::new() }));
    let over = arrow + egui::vec2(-60.0, 200.0);
    let wheel = |frame: usize| {
        let lines = if frame / 120 % 2 == 0 { -3.0 } else { 3.0 };
        let turn = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, lines),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Unknown,
        };
        vec![egui::Event::PointerMoved(over), turn]
    };
    let options = |h: &Harness<'_, HaloPdfApp>| {
        h.query_all_by(|n| n.role() == Role::ListBoxOption).filter_map(|n| n.accesskit_node().label()).collect::<Vec<_>>()
    };
    let before = options(h);
    report("in the list", measure(h, 240, wheel));
    h.input_mut().events.push(wheel(0).remove(1));
    h.run_steps(4);
    if before.is_empty() || options(h) == before {
        return Err(format!("the list did not scroll: {before:?}"));
    }
    Ok(())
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
    font_change(&bytes)?;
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
    font_list(&mut h)
}
