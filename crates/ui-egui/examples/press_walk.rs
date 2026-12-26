//! Clicks on the letters of a page as a user does, in the real shell without a window, and says which text each click opens; or
//! changes a word of the text that is slanted there, twice, with the file saved and opened again in between.
//!
//! ```text
//! cargo run -p halopdf-ui-egui --example press_walk -- page.pdf presses.tsv [--change 单位=公司=部门 --out folder]
//! ```
//! A line of the list is where to click (points from the page's top left, tab between them) and what the row there says, as
//! `cargo xtask scan-quality watermark --out` writes it. A click is right when the text it opens says most of that. With
//! `--change` the first click that opens the word is the one that counts: the word is typed over, the page is pictured while that
//! is done and after it is applied (`typing.png`, `applied.png`), and what a reader relies on is checked: the page has the new
//! word, dark print didn't change, the saved file opens with it, it can be changed once more (`again.png`), and that undone.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use halopdf_render::{PageRenderer, RenderRequest, RequestKind};
use halopdf_ui_egui::HaloPdfApp;

mod support;

type App = Harness<'static, HaloPdfApp>;

/// Steps until the page is drawn, its text recognized and the open text read.
fn settle(h: &mut App) {
    let start = Instant::now();
    h.run_steps(4);
    while start.elapsed() < Duration::from_secs(120) {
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

/// The app with the page `bytes` whole in its window and Edit text in hand, its text recognized.
fn opened(bytes: Vec<u8>) -> Result<App, String> {
    let mut h: App = Harness::builder().with_size(egui::vec2(1440.0, 900.0)).with_pixels_per_point(2.0).build_eframe(|cc| {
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
    h.state_mut().execute(&ctx, "view.fit_one_page");
    h.state_mut().execute(&ctx, "edit.edit_text");
    settle(&mut h);
    Ok(h)
}

/// What a click on the point `x`, `y` of the page opens.
fn press(h: &mut App, (x, y): (f32, f32)) -> Result<Option<String>, String> {
    let (page, info) = {
        let app = h.state();
        let view = &app.views[0];
        (view.page_screen_rect(0).ok_or("the page isn't on screen")?, app.session.get(view.id).ok_or("no document")?.info.pages[0].clone())
    };
    let at = page.min + egui::vec2(x / info.width * page.width(), y / info.height * page.height());
    h.hover_at(at);
    h.run_steps(2);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        h.run_steps(1);
    }
    h.run_steps(2);
    settle(h);
    Ok(h.state().views[0].session.line_editor.as_ref().map(|ed| ed.text.clone()))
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

/// Where to click, in points from the page's top left, and what the row there says.
type Press<'a> = ((f32, f32), &'a str);

fn presses(list: &str) -> Result<Vec<Press<'_>>, String> {
    let line = |line| {
        let mut parts = str::splitn(line, 3, '\t');
        let mut number = || parts.next().and_then(|v| v.parse::<f32>().ok()).ok_or("a line without a place");
        Ok(((number()?, number()?), parts.next().unwrap_or_default()))
    };
    list.lines().map(line).collect()
}

fn picture(h: &mut App, path: &Path) -> Result<(), String> {
    let shot = h.render()?;
    let (w, high) = (shot.width(), shot.height());
    let image =
        halopdf_image_codecs::Image::from_u8(w, high, halopdf_image_codecs::ChannelLayout::Rgba, shot.into_raw()).map_err(|e| e.to_string())?;
    let png = halopdf_image_codecs::encode(&image, halopdf_image_codecs::Format::Png, &Default::default()).map_err(|e| e.to_string())?;
    std::fs::write(path, png).map_err(|e| e.to_string())
}

/// The first page of `bytes`: its pixels, twice as large as its points, and its text.
fn page(bytes: &Arc<Vec<u8>>) -> (Vec<u8>, String) {
    let mut renderer = PageRenderer::new(bytes.clone(), Default::default());
    let shown = renderer.render(RenderRequest { page: 0, scale: 2.0, ..Default::default() });
    let text = renderer.render(RenderRequest { page: 0, kind: RequestKind::Text, scale: 1.0, ..Default::default() }).text;
    (shown.rgba.to_vec(), text.map(|t| t.plain_text()).unwrap_or_default())
}

/// How many pixels differ, and how many of those showed dark print before.
fn differ(was: &[u8], now: &[u8]) -> (usize, usize) {
    let changed = was.as_chunks::<4>().0.iter().zip(now.as_chunks::<4>().0).filter(|(a, b)| a != b);
    changed.fold((0, 0), |(all, dark), (a, _)| (all + 1, dark + usize::from(a[..3].iter().all(|v| *v < 60))))
}

/// Type `new` over `old` in the open text and apply it. The page's bytes then.
fn typed(h: &mut App, old: &str, new: &str, (typing, applied): (&Path, &Path)) -> Result<Arc<Vec<u8>>, String> {
    let id = h.state().views[0].id;
    let ed = h.state_mut().views[0].session.line_editor.as_mut().ok_or("no text is open")?;
    let at = ed.text.find(old).map(|at| ed.text[..at].chars().count()).ok_or("the open text hasn't got the word")?;
    ed.selection = Some(halopdf_text::ui::editor::TextSelection::new(at, at + old.chars().count()));
    h.run_steps(1);
    h.event(egui::Event::Text(new.to_owned()));
    h.run_steps(4);
    settle(h);
    picture(h, typing)?;
    h.event(egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND });
    h.run_steps(2);
    settle(h);
    h.run_steps(6);
    settle(h);
    picture(h, applied)?;
    h.state_mut().session.save_bytes(id).map_err(|e| e.to_string())
}

/// Change `words`, the first for the second and that for the third, where one of `presses` opens it.
fn change(h: &mut App, presses: &[Press<'_>], words: &[&str], out: &Path) -> Result<(), String> {
    let [old, new, third] = words else { return Err("--change old=new=another".into()) };
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let mut found = None;
    for (at, row) in presses.iter().filter(|(_, row)| row.contains(old)) {
        // Other text there may have the word too: it has to be the row itself.
        let own = letters(row);
        let is_row = |text: &String| text.contains(old) && 10 * in_both(&own, &letters(text)) >= 9 * own.len();
        if let Some(text) = press(h, *at)?.filter(is_row) {
            println!("  opened {text:?}");
            found = Some(*at);
            break;
        }
        h.state_mut().views[0].session.line_editor = None;
        h.run_steps(2);
    }
    let at = found.ok_or("no click opens the word")?;
    let id = h.state().views[0].id;
    let was = page(&h.state_mut().session.save_bytes(id).map_err(|e| e.to_string())?);
    let once = typed(h, old, new, (&out.join("typing.png"), &out.join("applied.png")))?;
    let now = page(&once);
    let (all, dark) = differ(&was.0, &now.0);
    println!("  {old} -> {new}: found on the page: {}, {all} pixels changed, {dark} of them were dark print", now.1.contains(new));
    let mut again = opened(once.to_vec())?;
    let text = press(&mut again, at)?;
    println!("  opened again, the same click opens the new word: {}", text.is_some_and(|text| text.contains(new)));
    let twice = page(&typed(&mut again, new, third, (&out.join("typing-again.png"), &out.join("again.png")))?);
    let (all, dark) = differ(&now.0, &twice.0);
    println!("  {new} -> {third}: found on the page: {}, {all} pixels changed, {dark} of them were dark print", twice.1.contains(third));
    let ctx = again.ctx.clone();
    again.state_mut().undo(&ctx);
    settle(&mut again);
    let id = again.state().views[0].id;
    let back = page(&again.state_mut().session.save_bytes(id).map_err(|e| e.to_string())?);
    println!("  undone, the page is as it was: {}", back.0 == now.0 && back.1.contains(new));
    Ok(())
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [file, list, rest @ ..] = args.as_slice() else {
        return Err("usage: press_walk <page.pdf> <presses.tsv> [--change old=new=another --out folder]".into());
    };
    let option = |name: &str| rest.iter().position(|a| a == name).and_then(|i| rest.get(i + 1));
    let list = std::fs::read_to_string(list).map_err(|e| e.to_string())?;
    let presses = presses(&list)?;
    let mut h = opened(std::fs::read(file).map_err(|e| e.to_string())?)?;
    if let Some(words) = option("--change") {
        let out = option("--out").ok_or("--out folder")?;
        return change(&mut h, &presses, &words.split('=').collect::<Vec<_>>(), Path::new(out));
    }
    let mut right = 0;
    for ((x, y), wanted) in &presses {
        let text = press(&mut h, (*x, *y))?;
        let what = match &text {
            Some(text) => format!("{text:?}"),
            None if h.state().views[0].session.image_selection.is_some() => "the picture".to_owned(),
            None => "nothing".to_owned(),
        };
        let (own, got) = (letters(wanted), letters(text.as_deref().unwrap_or_default()));
        if 10 * in_both(&own, &got) >= 6 * own.len() {
            right += 1;
        } else {
            println!("  at {x:.0}, {y:.0} on {wanted:?}: {what}");
        }
        // Leave what was opened as it was.
        h.state_mut().views[0].session.line_editor = None;
        h.state_mut().views[0].session.image_selection = None;
        h.run_steps(2);
    }
    println!("{right} of {} clicks open the text under them", presses.len());
    Ok(())
}
