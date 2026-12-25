//! Edits the text of a document as a user does, in the real shell without a window, and pictures each edit.
//!
//! ```text
//! cargo run -p halopdf-ui-egui --example edit_walk -- file.pdf out-folder steps.txt [--language zh-Hans] [--theme light]
//!     [--size 1440x900] [--zoom 150]
//! ```
//! `steps.txt` has one step a line, `#` for a note; `\n` in a text is a press of Return:
//!
//! ```text
//! page 2                          the page the next steps are on
//! edit name | old words | new     opens the paragraph with a click, selects the words, types the new ones, applies
//! before name | words | new       types in front of the words; `after` behind them
//! paste name | words | new        as `edit`, with one paste; `ime` composes the new words and commits them
//! erase name | words              selects the words and presses Backspace; `*` before words is the whole paragraph they are in
//! keys name | words | Shift+Right Backspace    puts the caret before the words and presses the keys
//! room                            the next step moves what is below down, by the button of the note, instead of applying with a key
//! compose name | words | text     pictures the window while an input method composes the text
//! again                           what comes next continues in the paragraph that is open, instead of applying it first
//! replace name | a | b            Replace all, from the find bar
//! undo-all | redo-all | reopen | save out.pdf | look name | list
//! ```
//! Each picture has three parts, one above the other: the page before, the window while typing, and the page after. What changed on the page away from the paragraph is reported, as are the program's notes.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, Pos2, Rect};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use halopdf_engine::TextBlock;
use halopdf_render::{PageRenderer, RenderRequest};
use halopdf_text::ui::editor::TextSelection;
use halopdf_ui_egui::HaloPdfApp;
use image::RgbaImage;

mod support;

type App = Harness<'static, HaloPdfApp>;

/// Pixels per point of the pictures of a page.
const SCALE: f32 = 2.0;
const COMMAND: Modifiers = Modifiers { mac_cmd: true, command: true, ..Modifiers::NONE };

struct Walk {
    h: App,
    options: Vec<(String, String)>,
    size: egui::Vec2,
    out: std::path::PathBuf,
    page: usize,
    /// The next step goes on in the open paragraph.
    again: bool,
    /// The next step is applied by the button that makes room for it.
    room: bool,
    /// The applied edits.
    done: usize,
    verbose: bool,
}

fn open(bytes: Vec<u8>, options: Vec<(String, String)>, size: egui::Vec2) -> Result<App, String> {
    let zoom = options.iter().find(|(key, _)| key == "zoom").map(|(_, value)| value.clone());
    let given = options;
    let mut h: App = Harness::builder().with_size(size).with_pixels_per_point(2.0).allow_missing_glyphs().build_eframe(move |cc| {
        let spec = halopdf_ui::InstallSpec::new(halopdf_host::target::ShellInfo::default(), Arc::new(halopdf_window::system::NoWindows));
        halopdf_ui::shell::embed::install(&cc.egui_ctx, spec, &halopdf_ui_egui::fonts::ui_fonts(halopdf_ui_egui::i18n::Lang::EN))
            .expect("the runtime installs on a fresh context");
        let mut app = support::app(&cc.egui_ctx);
        for (key, value) in given.iter().filter(|(key, _)| key != "zoom") {
            if let Err(e) = app.set_option(&egui::Context::default(), key, value) {
                eprintln!("edit_walk: --{key} {value}: {e}");
            }
        }
        app
    });
    halopdf_ui::testing::windows::set_os(&h.ctx, halopdf_host::target::Os::Mac);
    h.input_mut().max_texture_side = Some(8192);
    h.run_steps(1);
    let ctx = h.ctx.clone();
    h.state_mut().open_bytes(&ctx, "walk.pdf", None, bytes).map_err(|e| e.to_string())?;
    settle(&mut h);
    if let Some(zoom) = zoom {
        h.state_mut().set_option(&ctx, "zoom", &zoom).map_err(|e| format!("--zoom {zoom}: {e}"))?;
    }
    h.state_mut().execute(&ctx, "edit.edit_text");
    settle(&mut h);
    Ok(h)
}

/// Steps until the page is drawn and its text recognized.
fn settle(h: &mut App) {
    let start = Instant::now();
    h.run_steps(4);
    let busy = |h: &App| h.state().render_pending() || h.state().ocr_run.is_some();
    while start.elapsed() < Duration::from_secs(120) {
        if !busy(h) {
            h.run_steps(6);
            if !busy(h) {
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(10));
        h.run_steps(1);
    }
}

fn save_picture(image: &RgbaImage, path: &Path) -> Result<(), String> {
    let image =
        halopdf_image_codecs::Image::from_u8(image.width(), image.height(), halopdf_image_codecs::ChannelLayout::Rgba, image.clone().into_raw())
            .map_err(|e| e.to_string())?;
    let png = halopdf_image_codecs::encode(&image, halopdf_image_codecs::Format::Png, &halopdf_image_codecs::EncodeOptions::default())
        .map_err(|e| e.to_string())?;
    std::fs::write(path, png).map_err(|e| e.to_string())
}

fn key(h: &mut App, name: &str) -> Result<(), String> {
    let mut modifiers = Modifiers::NONE;
    let mut parts: Vec<&str> = name.split('+').collect();
    let last = parts.pop().unwrap_or_default();
    for part in parts {
        modifiers |= match part {
            "Shift" => Modifiers::SHIFT,
            "Alt" => Modifiers::ALT,
            "Cmd" => COMMAND,
            other => return Err(format!("no modifier {other}")),
        };
    }
    let key = Key::from_name(last).ok_or_else(|| format!("no key {last}"))?;
    h.key_press_modifiers(modifiers, key);
    h.run_steps(2);
    Ok(())
}

/// Types `text` a character at a time, as keys do.
fn type_text(h: &mut App, text: &str) -> Result<(), String> {
    for c in text.chars() {
        if c == '\n' {
            key(h, "Enter")?;
        } else {
            h.event(Event::Text(c.to_string()));
            h.run_steps(1);
        }
    }
    Ok(())
}

impl Walk {
    fn doc(&self) -> Result<&halopdf_engine::Document, String> {
        let app = self.h.state();
        app.session.get(app.views[0].id).ok_or_else(|| "no document".to_owned())
    }

    fn blocks(&self) -> Vec<TextBlock> {
        self.doc().map(|doc| doc.text_blocks(self.page)).unwrap_or_default()
    }

    fn bytes(&mut self) -> Result<Arc<Vec<u8>>, String> {
        let id = self.h.state().views[0].id;
        self.h.state_mut().session.save_bytes(id).map_err(|e| e.to_string())
    }

    /// The page as the file has it.
    fn paper(&mut self) -> Result<RgbaImage, String> {
        let bytes = self.bytes()?;
        let mut renderer = PageRenderer::new(bytes, Default::default());
        let page = renderer.render(RenderRequest { page: self.page, scale: SCALE, ..Default::default() });
        RgbaImage::from_raw(page.width, page.height, page.rgba.to_vec()).ok_or_else(|| "no picture of the page".to_owned())
    }

    fn on_screen(&self, rect: [f64; 4]) -> Option<Rect> {
        let app = self.h.state();
        let (page, info) = (app.views[0].page_screen_rect(self.page)?, self.doc().ok()?.info.pages.get(self.page)?.clone());
        let at = |x: f64, y: f64| {
            let [x, y] = info.user_to_view_f64(x, y);
            page.min + egui::vec2(x as f32 / info.width * page.width(), y as f32 / info.height * page.height())
        };
        Some(Rect::from_two_pos(at(rect[0], rect[1]), at(rect[2], rect[3])))
    }

    /// Where `rect` is on the picture of the page, in points from its top left.
    fn on_paper(&self, rect: [f64; 4]) -> Option<Rect> {
        let info = self.doc().ok()?.info.pages.get(self.page)?.clone();
        let at = |x: f64, y: f64| {
            let [x, y] = info.user_to_view_f64(x, y);
            egui::pos2(x as f32, y as f32)
        };
        Some(Rect::from_two_pos(at(rect[0], rect[1]), at(rect[2], rect[3])))
    }

    /// Scrolls until the middle of `rect` is in the middle of the window, as far as the page goes.
    fn bring_into_view(&mut self, rect: [f64; 4]) {
        let middle = self.h.ctx.content_rect().center() + egui::vec2(0.0, 60.0);
        self.h.hover_at(middle);
        for _ in 0..80 {
            let Some(at) = self.on_screen(rect) else { return };
            let away = middle.y - at.center().y;
            if away.abs() < 20.0 {
                break;
            }
            self.h.event(Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, away.clamp(-300.0, 300.0)),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
                source: egui::MouseWheelSource::Unknown,
            });
            self.h.run_steps(4);
        }
        settle(&mut self.h);
    }

    fn click(&mut self, at: Pos2) {
        self.h.run_steps(20);
        self.h.hover_at(at);
        self.h.run_steps(2);
        for pressed in [true, false] {
            self.h.event(Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
            self.h.run_steps(1);
        }
        self.h.run_steps(2);
    }

    fn window(&mut self) -> Result<RgbaImage, String> {
        self.h.render()
    }

    /// Opens the paragraph with `words` by a click on it, and selects them.
    fn select(&mut self, words: &str) -> Result<[f64; 4], String> {
        let (whole, words) = words.strip_prefix('*').map_or((false, words), |words| (true, words));
        if !self.again {
            let blocks = self.blocks();
            let flat = |s: &str| s.replace('\n', "");
            let words = flat(&words.replace("\\n", "\n"));
            let block = blocks.iter().find(|b| flat(&b.editor_text).contains(&words));
            let block = block.ok_or_else(|| format!("no paragraph has {words:?}"))?.clone();
            self.bring_into_view(block.rect);
            let lines = self.doc()?.text_lines(self.page);
            let first = block.lines.first().and_then(|i| lines.get(*i)).map_or(block.rect, |l| l.rect);
            let at = self.on_screen(first).ok_or("the page isn't on screen")?;
            self.click(at.center());
            settle(&mut self.h);
        }
        let ed = self.h.state_mut().views[0].session.line_editor.as_mut().ok_or("the paragraph doesn't open")?;
        let chars: Vec<char> = ed.text.chars().collect();
        let range = if whole {
            0..chars.len()
        } else {
            // The words may be on two rows of the page.
            let flat: Vec<(usize, char)> = chars.iter().copied().enumerate().filter(|(_, c)| *c != '\n').collect();
            let wanted: Vec<char> = words.replace("\\n", "").chars().collect();
            let at = flat.windows(wanted.len()).position(|w| w.iter().map(|(_, c)| c).eq(&wanted));
            let at = at.ok_or_else(|| format!("the open paragraph has {:?}", ed.text))?;
            flat[at].0..flat[at + wanted.len() - 1].0 + 1
        };
        ed.selection = Some(TextSelection::new(range.start, range.end));
        ed.focus = true;
        self.h.run_steps(2);
        let ed = self.h.state().views[0].session.line_editor.as_ref().ok_or("the paragraph closed")?;
        Ok(self.blocks().get(ed.block).map_or([0.0; 4], |b| b.rect))
    }

    fn note(&self) -> String {
        let cards = halopdf_ui::runtime::toast::cards(&self.h.ctx, &halopdf_ui::runtime::env::WindowKey::main());
        cards.iter().map(|card| format!("{:?} {:?} {:?}", card.toast.title, card.toast.message, card.toast.lines)).collect::<Vec<_>>().join(" / ")
    }

    /// One edit: `change` acts on the open paragraph, whose `words` are selected.
    fn edit(&mut self, name: &str, words: &str, apply: bool, change: impl FnOnce(&mut App) -> Result<(), String>) -> Result<(), String> {
        let before = self.paper()?;
        let was = self.blocks();
        let rect = self.select(words)?;
        change(&mut self.h)?;
        // Off the paragraph, whose frame shows under the pointer.
        self.h.hover_at(egui::pos2(4.0, 4.0));
        settle(&mut self.h);
        let area = |walk: &Self| walk.on_screen([rect[0] - 24.0, rect[1] - 54.0, rect[2] + 60.0, rect[3] + 26.0]);
        let (typing, typing_at) = (self.window()?, area(self));
        let draft = self.h.state().views[0].session.line_editor.as_ref().map(|ed| ed.text.clone());
        if !apply {
            if let Some(at) = typing_at {
                save_picture(&cut(&typing, at, 2.0), &self.out.join(format!("{name}.png")))?;
            }
            return Ok(());
        }
        if std::mem::take(&mut self.room) {
            let offer = halopdf_ui_egui::i18n::t("Move what is below down");
            let button = self.h.query_by_label(offer).map(|n| n.rect()).ok_or("nothing offers to make room")?;
            self.click(button.center());
        } else {
            key(&mut self.h, "Cmd+Enter")?;
        }
        settle(&mut self.h);
        self.h.run_steps(6);
        settle(&mut self.h);
        let after = self.paper()?;
        self.done += 1;
        let paper = self.on_paper([rect[0] - 24.0, rect[1] - 54.0, rect[2] + 60.0, rect[3] + 26.0]).ok_or("no page")?;
        let mut parts = vec![cut(&before, paper, SCALE)];
        parts.extend(typing_at.map(|at| cut(&typing, at, 2.0)));
        parts.push(cut(&after, paper, SCALE));
        save_picture(&stacked(&parts), &self.out.join(format!("{name}.png")))?;
        println!("== {name}");
        if let Some(ed) = self.h.state().views[0].session.line_editor.as_ref() {
            println!("   STILL OPEN: {:?}", ed.text);
        }
        if self.verbose {
            println!("   draft {draft:?}");
        }
        let now = self.blocks();
        for (sign, these, others) in [('-', &was, &now), ('+', &now, &was)] {
            for b in these.iter().filter(|b| !others.iter().any(|o| o.editor_text == b.editor_text)) {
                // Its rows that no paragraph had, or has.
                let own: Vec<&str> =
                    b.editor_text.split('\n').filter(|row| !others.iter().any(|o| o.editor_text.split('\n').any(|r| r == *row))).collect();
                println!("   {sign} {} rows {:.1?} {own:?}", b.rows.len(), b.rect);
            }
        }
        if let Some(d) = differs(&before, &after) {
            println!(
                "   changed on the page {:.0?} (paragraph {:.0?})",
                d.map(|v| v / SCALE),
                self.on_paper(rect).map(|r| [r.min.x, r.min.y, r.max.x, r.max.y])
            );
        } else {
            println!("   NOTHING CHANGED on the page");
        }
        println!("   notes {}", self.note());
        Ok(())
    }

    fn step(&mut self, line: &str) -> Result<(), String> {
        let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
        let rest = rest.trim();
        let parts: Vec<String> = rest.split('|').map(|p| p.trim().replace("\\n", "\n").replace("\\s", " ")).collect();
        let part = |n: usize| parts.get(n).cloned().unwrap_or_default();
        let (name, words, new) = (part(0), part(1), part(2));
        let (own, ctx) = (part(3) != "open", self.h.ctx.clone());
        let again = std::mem::take(&mut self.again);
        match verb {
            "again" => self.again = true,
            "room" => (self.room, self.again) = (true, again),
            "page" => {
                self.page = rest.parse::<usize>().map_err(|e| e.to_string())?.saturating_sub(1);
                let page = self.page;
                self.h.state_mut().views[0].go_to_page(page);
                settle(&mut self.h);
            }
            "edit" | "before" | "after" | "paste" | "ime" | "compose" | "erase" | "keys" => {
                self.again = again;
                let verb = verb.to_owned();
                self.edit(&name, &words, own && verb != "compose", move |h| {
                    match verb.as_str() {
                        "before" => key(h, "ArrowLeft")?,
                        "after" => key(h, "ArrowRight")?,
                        "keys" => key(h, "ArrowLeft")?,
                        "erase" => key(h, "Backspace")?,
                        _ => {}
                    }
                    match verb.as_str() {
                        "erase" => Ok(()),
                        "keys" => new.split(' ').try_for_each(|k| key(h, k)),
                        "paste" => {
                            h.event(Event::Paste(new));
                            h.run_steps(2);
                            Ok(())
                        }
                        "compose" => {
                            h.event(Event::Ime(egui::ImeEvent::Preedit { text: new, active_range_chars: None }));
                            h.run_steps(4);
                            Ok(())
                        }
                        "ime" => {
                            h.event(Event::Ime(egui::ImeEvent::Preedit { text: "zhong wen".into(), active_range_chars: None }));
                            h.run_steps(2);
                            h.event(Event::Ime(egui::ImeEvent::Commit(new)));
                            h.run_steps(2);
                            Ok(())
                        }
                        _ => type_text(h, &new),
                    }
                })?;
                self.again = false;
            }
            "replace" => self.replace(&name, &words, &new)?,
            "undo-all" | "redo-all" => {
                let mut n = 0;
                loop {
                    let doc = self.doc()?;
                    if if verb == "undo-all" { doc.can_undo() } else { doc.can_redo() }.is_none() {
                        break;
                    }
                    if verb == "undo-all" {
                        self.h.state_mut().undo(&ctx)
                    } else {
                        self.h.state_mut().redo(&ctx)
                    }
                    settle(&mut self.h);
                    n += 1;
                }
                println!("== {verb}: {n} steps");
            }
            "reopen" => {
                let bytes = self.bytes()?;
                self.h = open(bytes.to_vec(), self.options.clone(), self.size)?;
                let page = self.page;
                self.h.state_mut().views[0].go_to_page(page);
                settle(&mut self.h);
            }
            "save" => std::fs::write(self.out.join(rest), self.bytes()?.as_slice()).map_err(|e| e.to_string())?,
            "look" => {
                let paper = self.paper()?;
                save_picture(&paper, &self.out.join(format!("{rest}.png")))?;
            }
            "window" => {
                let window = self.window()?;
                save_picture(&window, &self.out.join(format!("{rest}.png")))?;
            }
            "list" => self
                .blocks()
                .iter()
                .enumerate()
                .for_each(|(i, b)| println!("   {i} {:.1?} {} {:.1} {:?}", b.rect, b.base_font, b.size, b.editor_text)),
            _ => return Err(format!("no step {verb}")),
        }
        Ok(())
    }

    fn replace(&mut self, name: &str, from: &str, to: &str) -> Result<(), String> {
        use egui::accesskit::Role;
        let before = self.paper()?;
        key(&mut self.h, "Cmd+F")?;
        self.h.run_steps(3);
        self.h.event(Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: COMMAND });
        self.h.run_steps(2);
        self.h.event(Event::Text(from.to_owned()));
        settle(&mut self.h);
        let ctx = self.h.ctx.clone();
        self.h.state_mut().execute(&ctx, "edit.replace");
        settle(&mut self.h);
        let fields: Vec<Rect> = self.h.query_all_by_role(Role::TextInput).map(|n| n.rect()).collect();
        let field = *fields.last().ok_or("no Replace field")?;
        self.click(field.center());
        self.h.event(Event::Text(to.to_owned()));
        settle(&mut self.h);
        std::thread::sleep(Duration::from_millis(300));
        settle(&mut self.h);
        let labels = ["全部替换", "Replace all", "Replace All"];
        let button = labels.iter().find_map(|l| self.h.query_all_by_label(l).last().map(|n| n.rect())).ok_or("no Replace all button")?;
        self.click(button.center());
        settle(&mut self.h);
        let after = self.paper()?;
        self.done += 1;
        let window = self.window()?;
        save_picture(&window, &self.out.join(format!("{name}-window.png")))?;
        save_picture(&after, &self.out.join(format!("{name}.png")))?;
        println!("== {name}: replace {from:?} by {to:?}; changed {:.0?}", differs(&before, &after).map(|d| d.map(|v| v / SCALE)));
        println!("   notes {}", self.note());
        let ctx = self.h.ctx.clone();
        self.h.state_mut().execute(&ctx, "edit.edit_text");
        settle(&mut self.h);
        Ok(())
    }
}

/// The part `at` (points) of `image`, which has `scale` pixels a point.
fn cut(image: &RgbaImage, at: Rect, scale: f32) -> RgbaImage {
    let (left, top) = ((at.left().max(0.0) * scale) as u32, (at.top().max(0.0) * scale) as u32);
    let (left, top) = (left.min(image.width().saturating_sub(1)), top.min(image.height().saturating_sub(1)));
    let (w, h) = (((at.right() * scale) as u32).saturating_sub(left).max(1), ((at.bottom() * scale) as u32).saturating_sub(top).max(1));
    image::imageops::crop_imm(image, left, top, w.min(image.width() - left), h.min(image.height() - top)).to_image()
}

/// `parts` one above the other, scaled to the width of the first.
fn stacked(parts: &[RgbaImage]) -> RgbaImage {
    let width = parts.first().map_or(1, |p| p.width());
    let parts: Vec<RgbaImage> = parts
        .iter()
        .map(|p| {
            let height = (p.height() as f32 * width as f32 / p.width() as f32).round().max(1.0) as u32;
            if p.width() == width { p.clone() } else { image::imageops::resize(p, width, height, image::imageops::FilterType::Triangle) }
        })
        .collect();
    let height = parts.iter().map(|p| p.height() + 6).sum();
    let mut out = RgbaImage::from_pixel(width, height, image::Rgba([200, 60, 60, 255]));
    let mut y = 0;
    for part in &parts {
        image::imageops::replace(&mut out, part, 0, y);
        y += i64::from(part.height()) + 6;
    }
    out
}

/// The box of the pixels that differ, `[left, top, right, bottom]`.
fn differs(a: &RgbaImage, b: &RgbaImage) -> Option<[f32; 4]> {
    let mut r: Option<[f32; 4]> = None;
    for (x, y, p) in a.enumerate_pixels() {
        if b.get_pixel_checked(x, y).is_none_or(|q| p.0.iter().zip(q.0).any(|(p, q)| p.abs_diff(q) > 2)) {
            let (x, y) = (x as f32, y as f32);
            let was = r.unwrap_or([x, y, x, y]);
            r = Some([was[0].min(x), was[1].min(y), was[2].max(x + 1.0), was[3].max(y + 1.0)]);
        }
    }
    r
}

fn main() -> Result<(), String> {
    let mut given = std::env::args().skip(1);
    let usage = "usage: edit_walk <file.pdf> <out-folder> <steps.txt> [--option value …]";
    let (file, out, steps) = (given.next().ok_or(usage)?, given.next().ok_or(usage)?, given.next().ok_or(usage)?);
    let (mut options, mut size, mut verbose) = (Vec::new(), egui::vec2(1440.0, 900.0), false);
    while let Some(key) = given.next() {
        let value = given.next().unwrap_or_default();
        match key.trim_start_matches("--") {
            "size" => {
                let (w, h) = value.split_once('x').ok_or("--size WxH")?;
                size = egui::vec2(w.parse().map_err(|_| "bad width")?, h.parse().map_err(|_| "bad height")?);
            }
            "verbose" => verbose = value == "true",
            key => options.push((key.to_owned(), value)),
        }
    }
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let steps = std::fs::read_to_string(&steps).map_err(|e| format!("{steps}: {e}"))?;
    let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
    // As the desktop program does.
    halopdf_engine::use_installed_fonts();
    let h = open(bytes, options.clone(), size)?;
    let mut walk = Walk { h, options, size, out: out.into(), page: 0, again: false, room: false, done: 0, verbose };
    for line in steps.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if let Err(e) = walk.step(line) {
            println!("!! {line}: {e}");
            let name: String = line.split('|').next().unwrap_or_default().split_whitespace().last().unwrap_or("step").into();
            let window = walk.window()?;
            save_picture(&window, &walk.out.join(format!("{name}-failed.png")))?;
            walk.h.state_mut().views[0].session.line_editor = None;
        }
    }
    println!("{} edits", walk.done);
    Ok(())
}
