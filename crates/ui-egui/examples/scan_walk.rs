//! Changes words of a scanned page as a user does, in the real shell without a window, and pictures each step.
//!
//! ```text
//! cargo run -p halopdf-ui-egui --example scan_walk -- scan.pdf out-folder --change 二等奖=一等奖 [--change a=b …]
//!     [--language zh-Hans] [--theme light] [--size 1440x900] [--zoom 200] [--keep out.pdf]
//! ```
//! Each change opens the phrase that holds the word with a click, selects the word and types the other one. The pictures
//! are of the page before (`before.png`), of each word as it is typed (`typing-N.png`) and once it is applied
//! (`applied-N.png`), or of the page that keeps it from opening (`closed-N.png`). It then checks what a user relies on: the page looks applied as it did while typing, the file saved
//! and opened again has the words, and each change can be undone. A phrase that can't be redrawn is pictured with its note.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use halopdf_engine::scan_text::SetText;
use halopdf_engine::{Session, TextBlock};
use halopdf_render::{PageRenderer, RenderRequest, RequestKind};
use halopdf_ui_egui::HaloPdfApp;

mod support;

type App = Harness<'static, HaloPdfApp>;

const MODIFIERS: egui::Modifiers = egui::Modifiers::COMMAND;

struct Args {
    file: String,
    out: String,
    changes: Vec<(String, String)>,
    options: Vec<(String, String)>,
    size: egui::Vec2,
    keep: Option<String>,
}

fn args() -> Result<Args, String> {
    let mut given = std::env::args().skip(1);
    let usage = "usage: scan_walk <scan.pdf> <out-folder> --change <word>=<word> [--option value …]";
    let (file, out) = (given.next().ok_or(usage)?, given.next().ok_or(usage)?);
    let mut args = Args { file, out, changes: Vec::new(), options: Vec::new(), size: egui::vec2(1440.0, 900.0), keep: None };
    while let Some(key) = given.next() {
        let value = given.next().unwrap_or_default();
        match key.trim_start_matches("--") {
            "change" => args.changes.push(value.split_once('=').map(|(a, b)| (a.into(), b.into())).ok_or("--change <word>=<word>")?),
            "size" => {
                let (w, h) = value.split_once('x').ok_or("--size WxH")?;
                args.size = egui::vec2(w.parse().map_err(|_| "bad width")?, h.parse().map_err(|_| "bad height")?);
            }
            "keep" => args.keep = Some(value),
            key => args.options.push((key.to_owned(), value)),
        }
    }
    Ok(args)
}

/// Steps until the page is drawn, its text recognized and the open phrase read.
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

fn picture(h: &mut App, path: &Path) -> Result<image::RgbaImage, String> {
    let shot = h.render()?;
    let image = halopdf_image_codecs::Image::from_u8(shot.width(), shot.height(), halopdf_image_codecs::ChannelLayout::Rgba, shot.clone().into_raw())
        .map_err(|e| e.to_string())?;
    let png = halopdf_image_codecs::encode(&image, halopdf_image_codecs::Format::Png, &halopdf_image_codecs::EncodeOptions::default())
        .map_err(|e| e.to_string())?;
    std::fs::write(path, png).map_err(|e| e.to_string())?;
    Ok(shot)
}

fn blocks(h: &App) -> Vec<TextBlock> {
    let app = h.state();
    app.session.get(app.views[0].id).map(|doc| doc.text_blocks(0)).unwrap_or_default().to_vec()
}

/// Where the user-space rectangle `rect` of the first page is on screen.
fn on_screen(h: &App, rect: [f64; 4]) -> Option<egui::Rect> {
    let app = h.state();
    let (page, info) = (app.views[0].page_screen_rect(0)?, app.session.get(app.views[0].id)?.info.pages.first()?.clone());
    let at = |x: f64, y: f64| {
        let [x, y] = info.user_to_view_f64(x, y);
        page.min + egui::vec2(x as f32 / info.width * page.width(), y as f32 / info.height * page.height())
    };
    Some(egui::Rect::from_two_pos(at(rect[0], rect[1]), at(rect[2], rect[3])))
}

fn click(h: &mut App, at: egui::Pos2) {
    h.hover_at(at);
    h.run_steps(2);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        h.run_steps(1);
    }
    h.run_steps(1);
}

/// Scrolls the page until `rect` of it (user space) is in the middle of the window, as far as the page goes.
fn into_view(h: &mut App, rect: [f64; 4]) {
    let middle = h.ctx.content_rect().center();
    h.hover_at(middle);
    for _ in 0..40 {
        let Some(at) = on_screen(h, rect) else { return };
        let away = middle.y - at.center().y;
        if away.abs() < 20.0 {
            break;
        }
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, away.clamp(-120.0, 120.0)),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Unknown,
        });
        h.run_steps(4);
    }
    settle(h);
}

/// The text of the first page as searching and copying find it.
fn page_text(bytes: &Arc<Vec<u8>>) -> String {
    let mut renderer = PageRenderer::new(bytes.clone(), Default::default());
    let text = renderer.render(RenderRequest { page: 0, kind: RequestKind::Text, scale: 1.0, ..Default::default() }).text;
    text.map(|t| t.plain_text()).unwrap_or_default()
}

/// The most that a channel of a pixel differs between the patch `set` and the first page of `bytes` drawn at the scan's own
/// resolution where the patch lies, and how many pixels were compared. The patch's edge pixels share theirs with the scan.
fn apart(set: &SetText, bytes: &Arc<Vec<u8>>) -> (u8, usize) {
    let patch = &set.patch;
    let scale = f64::from(patch.width) / (set.rect[2] - set.rect[0]);
    let mut renderer = PageRenderer::new(bytes.clone(), Default::default());
    let page = renderer.render(RenderRequest { page: 0, scale: scale as f32, ..Default::default() });
    let (left, top) = ((set.rect[0] * scale).round() as usize, (set.rect[1] * scale).round() as usize);
    let (mut most, mut compared) = (0, 0);
    for y in 1..(patch.height as usize).saturating_sub(1) {
        for x in 1..(patch.width as usize).saturating_sub(1) {
            let (ours, theirs) = ((y * patch.width as usize + x) * 3, ((top + y) * page.width as usize + left + x) * 4);
            if let (Some(a), Some(b)) = (patch.rgb.get(ours..ours + 3), page.rgba.get(theirs..theirs + 3)) {
                most = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).fold(most, u8::max);
                compared += 1;
            }
        }
    }
    (most, compared)
}

/// The mean and the most that the pixels of two pictures differ within `area` (points), but for the columns of the caret.
fn seen_apart(a: &image::RgbaImage, b: &image::RgbaImage, area: egui::Rect, caret: std::ops::RangeInclusive<f32>) -> (f64, u8) {
    let (mut sum, mut count, mut most) = (0.0, 0usize, 0u8);
    for y in (area.top() * 2.0) as u32..(area.bottom() * 2.0) as u32 {
        for x in (area.left() * 2.0) as u32..(area.right() * 2.0) as u32 {
            if caret.contains(&(x as f32 / 2.0)) || x >= a.width() || y >= a.height() {
                continue;
            }
            for (p, q) in a.get_pixel(x, y).0.into_iter().zip(b.get_pixel(x, y).0) {
                (sum, count, most) = (sum + f64::from(p.abs_diff(q)), count + 1, most.max(p.abs_diff(q)));
            }
        }
    }
    (sum / count.max(1) as f64, most)
}

fn main() -> Result<(), String> {
    let args = args()?;
    let out = Path::new(&args.out);
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let (bytes, options) = (std::fs::read(&args.file).map_err(|e| e.to_string())?, args.options);
    let mut h: App = Harness::builder().with_size(args.size).with_pixels_per_point(2.0).build_eframe(move |cc| {
        let spec = halopdf_ui::InstallSpec::new(halopdf_host::target::ShellInfo::default(), Arc::new(halopdf_window::system::NoWindows));
        halopdf_ui::shell::embed::install(&cc.egui_ctx, spec, &halopdf_ui_egui::fonts::ui_fonts(halopdf_ui_egui::i18n::Lang::EN))
            .expect("the runtime installs on a fresh context");
        let mut app = support::app(&cc.egui_ctx);
        for (key, value) in &options {
            if let Err(e) = app.set_option(&egui::Context::default(), key, value) {
                eprintln!("scan_walk: --{key} {value}: {e}");
            }
        }
        app
    });
    // As a window on a Mac, before any page is drawn: without it the largest texture is that of the oldest graphics cards.
    h.input_mut().max_texture_side = Some(8192);
    h.run_steps(1);
    let ctx = h.ctx.clone();
    h.state_mut().open_bytes(&ctx, "scan.pdf", None, bytes).map_err(|e| e.to_string())?;
    settle(&mut h);
    let id = h.state().views[0].id;
    h.state_mut().execute(&ctx, "edit.edit_text");
    settle(&mut h);
    picture(&mut h, &out.join("before.png"))?;
    let mut done = 0;
    for (n, (from, to)) in args.changes.iter().enumerate() {
        let n = n + 1;
        let found = blocks(&h).into_iter().enumerate().find(|(_, block)| block.editor_text.contains(from.as_str()));
        let (block, phrase) = found
            .ok_or_else(|| format!("no phrase holds {from:?}: {:?}", blocks(&h).iter().map(|block| block.editor_text.clone()).collect::<Vec<_>>()))?;
        into_view(&mut h, phrase.rect);
        let area = on_screen(&h, phrase.rect).ok_or("the page isn't on screen")?;
        let asked = Instant::now();
        click(&mut h, area.center());
        let opened = h.state().views[0].session.line_editor.as_ref().map(|ed| ed.text.clone());
        settle(&mut h);
        let Some(opened) = opened else {
            // A page that lies on its side is asked about first.
            picture(&mut h, &out.join(format!("closed-{n}.png")))?;
            return Err(format!("{from:?} doesn't open; closed-{n}.png shows why"));
        };
        let read = asked.elapsed();
        let at = opened.find(from.as_str()).map(|at| opened[..at].chars().count()).ok_or("the editor has another text")?;
        let text = opened.replacen(from.as_str(), to, 1);
        if let Some(ed) = h.state_mut().views[0].session.line_editor.as_mut() {
            ed.selection = Some(halopdf_text::ui::editor::TextSelection::new(at, at + from.chars().count()));
        }
        h.run_steps(1);
        let set = {
            let app = h.state();
            let job = app.session.get(id).and_then(|doc| doc.scan_text_job(0, block)).ok_or("no reading")?;
            job(&mut |_| ()).and_then(|reading| reading.compose(&text))
        };
        h.event(egui::Event::Text(to.clone()));
        h.run_steps(2);
        // Off the phrase, whose frame shows under the pointer.
        h.hover_at(egui::pos2(area.center().x, area.top() - 1.7 * area.height()));
        h.run_steps(4);
        settle(&mut h);
        let typing = picture(&mut h, &out.join(format!("typing-{n}.png")))?;
        let caret = {
            let set = set.as_ref();
            let info = h.state().session.get(id).map(|doc| doc.info.pages[0].clone()).ok_or("no document")?;
            let page = h.state().views[0].page_screen_rect(0).ok_or("the page isn't on screen")?;
            let offset = at + to.chars().count();
            let x = set.and_then(|set| set.chars.get(offset.saturating_sub(1))).map_or(0.0, |c| c.rect[2] as f32);
            page.left() + x / info.width * page.width()
        };
        h.event(egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: MODIFIERS });
        h.run_steps(2);
        settle(&mut h);
        h.run_steps(6);
        settle(&mut h);
        let applied = picture(&mut h, &out.join(format!("applied-{n}.png")))?;
        let bytes = h.state_mut().session.save_bytes(id).map_err(|e| e.to_string())?;
        println!("{from} -> {to}: phrase {opened:?}, read in {:.2} s", read.as_secs_f64());
        match &set {
            Some(set) => {
                let (most, compared) = apart(set, &bytes);
                println!("  preview and saved page at the scan's resolution: {compared} pixels, at most {most} apart");
                let page = h.state().views[0].page_screen_rect(0).ok_or("the page isn't on screen")?;
                let info = h.state().session.get(id).map(|doc| doc.info.pages[0].clone()).ok_or("no document")?;
                let at = |x: f64, y: f64| page.min + egui::vec2(x as f32 / info.width * page.width(), y as f32 / info.height * page.height());
                // Within the letters: the frame of the open phrase and of the closed one are drawn round them.
                let mut area = egui::Rect::NOTHING;
                for c in &set.chars {
                    area = area.union(egui::Rect::from_min_max(at(c.rect[0], c.rect[1]), at(c.rect[2], c.rect[3])));
                }
                let area = area.shrink(4.0);
                let (mean, most) = seen_apart(&typing, &applied, area, caret - 3.0..=caret + 3.0);
                println!("  on screen while typing and applied: mean {mean:.3}, at most {most} of 255 apart");
                let scale = page.width() / info.width * 2.0;
                let begun = Instant::now();
                let drawn = h.state().session.get(id).and_then(|doc| doc.draw_scan_draft(0, set, scale, None)).is_some();
                println!("  the picture of a draft (drawn: {drawn}) takes {:.1} ms", begun.elapsed().as_secs_f64() * 1000.0);
            }
            None => println!("  can't be redrawn: typed over the scan"),
        }
        let has = page_text(&bytes);
        println!("  found by search: {} {}", has.contains(to.as_str()), if has.contains(from.as_str()) { "(the old word too)" } else { "" });
        done += 1;
    }
    let saved = h.state_mut().session.save_bytes(id).map_err(|e| e.to_string())?;
    if let Some(keep) = &args.keep {
        std::fs::write(keep, saved.as_slice()).map_err(|e| e.to_string())?;
    }
    let mut again = Session::new();
    let copy = again.open("again.pdf", None, saved.clone(), None).map_err(|e| e.to_string())?;
    let texts: Vec<String> = again.get(copy).map(|doc| doc.text_blocks(0).iter().map(|b| b.text.clone()).collect()).unwrap_or_default();
    println!("opened again: {texts:?}");
    println!("copied: {:?}", page_text(&saved));
    for _ in 0..done {
        h.state_mut().undo(&ctx);
        settle(&mut h);
    }
    let undone: Vec<String> = blocks(&h).iter().map(|block| block.editor_text.clone()).collect();
    println!("undone: {}", args.changes.iter().all(|(from, _)| undone.iter().any(|text| text.contains(from.as_str()))));
    Ok(())
}
