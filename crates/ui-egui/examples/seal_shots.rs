//! Pictures of what is done with seals, pictures and signatures, in the real shell.
//!
//! ```text
//! cargo run -p halopdf-ui-egui --example seal_shots -- <folder> <seal photo> <document.pdf> <digital id.p12> [zh-hans] [dark]
//! ```
//! Writes a picture of every step and the documents they make into the folder.

use std::path::{Path, PathBuf};
use std::time::Duration;

use egui::accesskit::Role;
use egui::{Pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use halopdf_ui_egui::i18n::{Lang, tr, tr_ctx};
use halopdf_ui_egui::{HaloPdfApp, SignStep};

mod support;

type App = Harness<'static, HaloPdfApp>;

struct Shots {
    folder: PathBuf,
    suffix: String,
    lang: Lang,
}

fn settle(h: &mut App) {
    for _ in 0..600 {
        h.run_steps(2);
        if !h.state().render_pending() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // A dialog's preview is made on a job of its own.
    for _ in 0..40 {
        h.run_steps(1);
        std::thread::sleep(Duration::from_millis(15));
    }
}

impl Shots {
    fn take(&self, h: &mut App, name: &str) -> Result<(), String> {
        settle(h);
        let image = h.render()?;
        let path = self.folder.join(format!("{name}{}.png", self.suffix));
        image.save(&path).map_err(|e| e.to_string())?;
        eprintln!("{}", path.display());
        Ok(())
    }

    fn press(&self, h: &mut App, role: Role, english: &str) -> Result<(), String> {
        let name = if role == Role::Tab { tr_ctx(self.lang, "ribbon tab", english) } else { tr(self.lang, english) };
        h.query_all_by_role_and_label(role, name).next().ok_or_else(|| format!("no {name}"))?.click();
        h.run_steps(4);
        Ok(())
    }

    fn save(&self, h: &App, name: &str) -> Result<(), String> {
        let app = h.state();
        let doc = app.active_ids().and_then(|(_, id)| app.session.get(id)).ok_or("no document")?;
        std::fs::write(self.folder.join(name), doc.bytes.as_slice()).map_err(|e| e.to_string())
    }
}

/// The place `x`, `y` of the first page, as shares of it.
fn at(h: &App, x: f32, y: f32) -> Result<Pos2, String> {
    let rect = h.state().views.first().and_then(|v| v.page_screen_rect(0)).ok_or("no page on screen")?;
    Ok(rect.min + rect.size() * vec2(x, y))
}

fn click(h: &mut App, p: Pos2) {
    h.hover_at(p);
    h.run_steps(2);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.run_steps(2);
    }
}

fn run(h: &mut App, command: &str) -> Result<(), String> {
    let ctx = h.ctx.clone();
    if h.state_mut().execute(&ctx, command) { Ok(()) } else { Err(format!("{command} did not run")) }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, photo, document, id, rest @ ..] = args.as_slice() else {
        return Err("usage: seal_shots <folder> <seal photo> <document.pdf> <digital id.p12> [language] [dark]".into());
    };
    let dark = rest.iter().any(|a| a == "dark");
    let code = rest.iter().find(|a| *a != "dark").map_or("en", String::as_str);
    let lang = Lang::from_code(code).ok_or("no such language")?;
    let shots = Shots { folder: PathBuf::from(folder), suffix: if dark { "-dark".into() } else { String::new() }, lang };
    let bytes = std::fs::read(document).map_err(|e| e.to_string())?;
    let seal = std::fs::read(photo).map_err(|e| e.to_string())?;
    let (language, theme) = (code.to_owned(), if dark { "dark" } else { "light" });
    let mut h: App = Harness::builder().with_size(vec2(1440.0, 900.0)).with_pixels_per_point(2.0).build_eframe(move |cc| {
        let spec = halopdf_ui::InstallSpec::new(halopdf_host::target::ShellInfo::default(), std::sync::Arc::new(halopdf_window::system::NoWindows));
        halopdf_ui::shell::embed::install(&cc.egui_ctx, spec, &halopdf_ui_egui::fonts::ui_fonts(Lang::EN)).expect("the runtime installs");
        let mut app = support::app(&cc.egui_ctx);
        app.open_bytes(&cc.egui_ctx, "contract.pdf", None, bytes).expect("the document opens");
        for (key, value) in [("language", language.as_str()), ("theme", theme), ("left", "closed"), ("author", "Ada")] {
            if let Err(e) = app.set_option(&cc.egui_ctx, key, value) {
                eprintln!("{key}: {e}");
            }
        }
        app.units = halopdf_ui_egui::units::Unit::Millimetres;
        app
    });
    h.run_steps(5);
    // The whole page, so that every place of it is on screen.
    run(&mut h, "view.zoom.page_level")?;
    settle(&mut h);
    let ctx = h.ctx.clone();
    let name = Path::new(photo).file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());

    // The photo with its paper, without it, and kept.
    h.state_mut().start_seal(&ctx, &name, &seal);
    shots.take(&mut h, "1-add-seal")?;
    shots.press(&mut h, Role::CheckBox, "Remove the paper")?;
    shots.take(&mut h, "1-add-seal-with-paper")?;
    shots.press(&mut h, Role::CheckBox, "Remove the paper")?;
    settle(&mut h);
    shots.press(&mut h, Role::Button, "Add")?;
    let spot = at(&h, 0.68, 0.62)?;
    h.hover_at(spot);
    shots.take(&mut h, "2-seal-under-pointer")?;
    click(&mut h, spot);
    h.hover_at(at(&h, 0.3, 0.3)?);
    shots.take(&mut h, "2-seal-stamped")?;
    shots.save(&h, "stamped.pdf")?;
    // Put down, and picked up as an object: its tab has its size and angle.
    h.state_mut().quick_tool = halopdf_ui_egui::QuickTool::Select;
    h.run_steps(3);
    click(&mut h, spot);
    h.query_all_by_role_and_label(Role::Tab, tr(lang, "Comment Format")).next().ok_or("no tab for the seal")?.click();
    shots.take(&mut h, "2-seal-selected")?;
    // Turned by its handle, held on the way.
    let handle = h.query_all_by_role_and_label(Role::Button, tr(lang, "Turn the stamp")).next().ok_or("no handle on the seal")?.rect().center();
    let up = handle - spot;
    h.hover_at(handle);
    h.run_steps(2);
    h.drag_at(handle);
    for step in 1..=8 {
        h.hover_at(spot + egui::emath::Rot2::from_angle((step as f32 * 3.0).to_radians()) * up);
        h.run_steps(1);
    }
    shots.take(&mut h, "2-seal-turning")?;
    h.drop_at(spot + egui::emath::Rot2::from_angle(24_f32.to_radians()) * up);
    settle(&mut h);
    shots.take(&mut h, "2-seal-turned")?;
    shots.save(&h, "turned.pdf")?;
    h.state_mut().apply_edit(&ctx, halopdf_engine::Edit::Flatten { comments: true, fields: false });
    settle(&mut h);
    shots.save(&h, "flattened.pdf")?;
    run(&mut h, "edit.undo")?;
    run(&mut h, "edit.undo")?;
    run(&mut h, "edit.undo")?;
    h.run_steps(3);

    run(&mut h, "sign.seal.pages")?;
    shots.take(&mut h, "3-several-pages")?;
    shots.press(&mut h, Role::Button, "Stamp the pages")?;
    settle(&mut h);
    shots.save(&h, "every-page.pdf")?;
    run(&mut h, "edit.undo")?;
    run(&mut h, "sign.seal.edges")?;
    shots.take(&mut h, "4-page-edges")?;
    shots.press(&mut h, Role::Button, "Stamp the pages")?;
    shots.take(&mut h, "4-page-edges-stamped")?;
    shots.save(&h, "page-edges.pdf")?;
    run(&mut h, "edit.undo")?;

    for text in ["张三", "Ada Lovelace"] {
        h.state_mut().keep_signature(halopdf_review::SavedSignature::Typed(text.into()), false);
    }
    h.state_mut().start_seal(&ctx, "finance.jpg", &seal);
    settle(&mut h);
    shots.press(&mut h, Role::Button, "Add")?;
    h.state_mut().quick_tool = halopdf_ui_egui::QuickTool::Select;
    run(&mut h, "sign.kept")?;
    shots.take(&mut h, "5-library")?;
    shots.press(&mut h, Role::Button, "Done")?;

    // The seals under the ribbon's button.
    for (tab, name) in [("Insert", "9-insert-tab"), ("Forms & Sign", "9-forms-tab")] {
        shots.press(&mut h, Role::Tab, tab)?;
        shots.take(&mut h, name)?;
    }
    let is_seal = |b: &egui_kittest::Node<'_>| b.accesskit_node().label().is_some_and(|l| l.contains(tr(lang, "Stamp with a seal")));
    let arrow = h.query_all_by_role(Role::Button).rfind(is_seal).ok_or("no seal button")?.rect();
    click(&mut h, arrow.center_bottom() - vec2(0.0, 6.0));
    shots.take(&mut h, "9-seal-menu")?;
    h.key_press(egui::Key::Escape);
    h.run_steps(3);

    // A picture on the page, with its tab.
    h.state_mut().add_image(&ctx, name, seal);
    settle(&mut h);
    shots.take(&mut h, "6-picture-format")?;
    shots.save(&h, "picture.pdf")?;
    // Held at the middle of the page after a drag that came near it.
    let (from, to) = (at(&h, 0.5, 0.5)?, at(&h, 0.505, 0.36)?);
    h.hover_at(from);
    h.run_steps(2);
    h.event(egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
    for step in 1..=8 {
        h.event(egui::Event::PointerMoved(from.lerp(to, step as f32 / 8.0)));
        h.run_steps(1);
    }
    let image = h.render()?;
    let path = shots.folder.join(format!("6-picture-lines-up{}.png", shots.suffix));
    image.save(&path).map_err(|e| e.to_string())?;
    h.event(egui::Event::PointerButton { pos: to, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
    h.run_steps(6);
    run(&mut h, "edit.undo")?;
    h.run_steps(3);
    run(&mut h, "edit.undo")?;
    h.state_mut().quick_tool = halopdf_ui_egui::QuickTool::Select;
    h.run_steps(3);

    run(&mut h, "sign.fill.signature.change")?;
    shots.take(&mut h, "7-signature-pad")?;
    shots.press(&mut h, Role::Button, "Cancel")?;

    let cert = std::fs::read(id).map_err(|e| e.to_string())?;
    let cert = halopdf_engine::sign::pkcs12::open(&cert, "test").map_err(|e| e.to_string())?.certificate;
    h.state_mut().start_signing(0, Some([300.0, 120.0, 520.0, 190.0]), None, None);
    let entry = h.state_mut().add_digital_id(id, &cert);
    if let Some(entry) = h.state_mut().digital_ids.get_mut(entry) {
        entry.name = "张三".into();
    }
    if let Some(d) = h.state_mut().sign_draft.as_mut() {
        (d.selected, d.step) = (Some(entry), SignStep::SignAs);
        (d.reason, d.location) = ("同意合同全部条款".into(), "北京".into());
        (d.appearance.reason, d.appearance.location) = (true, true);
    }
    settle(&mut h);
    shots.take(&mut h, "8-certificate-name")?;
    shots.press(&mut h, Role::Button, "Use my seal")?;
    shots.take(&mut h, "8-certificate-seal")
}
