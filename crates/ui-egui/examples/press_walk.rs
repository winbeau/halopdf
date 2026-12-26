//! Clicks on the letters of a page as a user does, in the real shell without a window, and says which text each click opens.
//!
//! ```text
//! cargo run -p halopdf-ui-egui --example press_walk -- page.pdf presses.tsv [--picture out.png]
//! ```
//! A line of the list is where to click (points from the page's top left, tab between them) and what the row there says, as
//! `cargo xtask scan-quality watermark --out` writes it. A click is right when the text it opens says most of that.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use halopdf_ui_egui::HaloPdfApp;

mod support;

type App = Harness<'static, HaloPdfApp>;

/// Steps until the page is drawn and its text recognized.
fn settle(h: &mut App) {
    let start = Instant::now();
    h.run_steps(4);
    while start.elapsed() < Duration::from_secs(60) {
        if !h.state().render_pending() && h.state().ocr_run.is_none() {
            h.run_steps(4);
            if !h.state().render_pending() && h.state().ocr_run.is_none() {
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(10));
        h.run_steps(1);
    }
}

fn click(h: &mut App, at: egui::Pos2) {
    h.hover_at(at);
    h.run_steps(2);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        h.run_steps(1);
    }
    h.run_steps(2);
}

/// How many characters `a` and `b` have in common, in the same order.
fn in_both(a: &[char], b: &[char]) -> usize {
    let mut row = vec![0; b.len() + 1];
    for x in a {
        let mut before = 0;
        for (at, y) in b.iter().enumerate() {
            let here = row[at + 1];
            row[at + 1] = if x == y { before + 1 } else { row[at + 1].max(row[at]) };
            before = here;
        }
    }
    row.last().copied().unwrap_or(0)
}

fn letters(text: &str) -> Vec<char> {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [file, list, rest @ ..] = args.as_slice() else { return Err("usage: press_walk <page.pdf> <presses.tsv> [--picture out.png]".into()) };
    let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
    let list = std::fs::read_to_string(list).map_err(|e| e.to_string())?;
    let mut h: App = Harness::builder().with_size(egui::vec2(1440.0, 900.0)).with_pixels_per_point(1.0).build_eframe(|cc| {
        let spec = halopdf_ui::InstallSpec::new(halopdf_host::target::ShellInfo::default(), Arc::new(halopdf_window::system::NoWindows));
        halopdf_ui::shell::embed::install(&cc.egui_ctx, spec, &halopdf_ui_egui::fonts::ui_fonts(halopdf_ui_egui::i18n::Lang::EN))
            .expect("the runtime installs on a fresh context");
        support::app(&cc.egui_ctx)
    });
    h.input_mut().max_texture_side = Some(8192);
    h.run_steps(1);
    let ctx = h.ctx.clone();
    h.state_mut().open_bytes(&ctx, "page.pdf", None, bytes).map_err(|e| e.to_string())?;
    settle(&mut h);
    // All of the page in the window, so that nothing has to be scrolled to.
    h.state_mut().execute(&ctx, "view.fit_one_page");
    h.state_mut().execute(&ctx, "edit.edit_text");
    settle(&mut h);
    let info = {
        let app = h.state();
        let id = app.views[0].id;
        app.session.get(id).ok_or("no document")?.info.pages[0].clone()
    };
    let (mut right, mut all) = (0, 0);
    for line in list.lines() {
        let mut parts = line.splitn(3, '\t');
        let mut number = || parts.next().and_then(|v| v.parse::<f32>().ok()).ok_or("a line without a place");
        let (x, y) = (number()?, number()?);
        let wanted = parts.next().unwrap_or_default();
        let page = h.state().views[0].page_screen_rect(0).ok_or("the page isn't on screen")?;
        click(&mut h, page.min + egui::vec2(x / info.width * page.width(), y / info.height * page.height()));
        settle(&mut h);
        let app = h.state();
        let session = &app.views[0].session;
        let opened = session.line_editor.as_ref().map(|ed| ed.text.clone());
        let what = match &opened {
            Some(text) => format!("{text:?}"),
            None if session.image_selection.is_some() => "the picture".to_owned(),
            None => "nothing".to_owned(),
        };
        let (own, got) = (letters(wanted), letters(opened.as_deref().unwrap_or_default()));
        let good = 10 * in_both(&own, &got) >= 6 * own.len();
        (right, all) = (right + usize::from(good), all + 1);
        if !good {
            println!("  at {x:.0}, {y:.0} on {wanted:?}: {what}");
        }
        if let ([key, path], 1) = (rest, all)
            && key == "--picture"
        {
            let shot = h.render()?;
            let image = halopdf_image_codecs::Image::from_u8(shot.width(), shot.height(), halopdf_image_codecs::ChannelLayout::Rgba, shot.into_raw());
            let png = halopdf_image_codecs::encode(&image.map_err(|e| e.to_string())?, halopdf_image_codecs::Format::Png, &Default::default());
            std::fs::write(Path::new(path), png.map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        }
        // Leave what was opened as it was.
        h.state_mut().views[0].session.line_editor = None;
        h.state_mut().views[0].session.image_selection = None;
        h.run_steps(2);
    }
    println!("{right} of {all} clicks open the text under them");
    Ok(())
}
