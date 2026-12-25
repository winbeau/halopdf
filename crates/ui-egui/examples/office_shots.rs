//! Pictures of the window that converts Office files, in each of its states, without converting any.
//!
//! `cargo run -p halopdf-ui-egui --example office_shots -- OUT_FOLDER [light|dark] [zh-hans|en]`

use std::path::Path;
use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use halopdf_engine::Session;
use halopdf_engine::office::{Converted, Follow, KeptPicture, OfficeProblem, Pictures, Program, Request, Step, WhyKept};
use halopdf_ui_egui::HaloPdfApp;

mod support;

/// The states: a name for the picture and the files opened for it.
const STATES: [(&str, &[&str]); 5] = [
    ("options", &[]),
    ("one", &["季度汇报.pptx"]),
    ("several", &["完成.pptx", "季度汇报.pptx", "合同.docx", "预算.xlsx"]),
    ("failed", &["完成.pptx", "不允许.pptx", "超时.pptx", "加密.pptx"]),
    ("done", &["完成.pptx"]),
];

/// What the file's name says happens to it.
fn convert(request: &Request<'_>, follow: Follow<'_>) -> Result<Converted, OfficeProblem> {
    (follow.step)(Step::Converting(Program::PowerPoint));
    match request.name {
        "完成.pptx" => {
            let pdf = Session::new().create_from_text("完成", "Converted").map_err(|e| OfficeProblem::Local(e.to_string()))?.to_vec();
            let kept = vec![KeptPicture { slide: 3, name: "image4.png".into(), why: WhyKept::Cropped }];
            Ok(Converted { pdf, program: Program::PowerPoint, pictures: Some(Pictures { restored: 5, kept, unchecked: None }) })
        }
        "不允许.pptx" => Err(OfficeProblem::NotAllowed(Program::PowerPoint)),
        "超时.pptx" => Err(OfficeProblem::TimedOut(Program::PowerPoint, 300)),
        "加密.pptx" => Err(OfficeProblem::Password),
        _ => {
            // Longer than the picture takes.
            std::thread::sleep(Duration::from_secs(120));
            Err(OfficeProblem::Cancelled)
        }
    }
}

fn picture(out: &Path, state: &str, files: &[&str], theme: &str, language: &str) -> Result<(), String> {
    let (theme, language) = (theme.to_owned(), language.to_owned());
    let mut harness = Harness::builder().with_size(egui::vec2(1440.0, 900.0)).with_pixels_per_point(1.0).build_eframe(move |cc| {
        let spec = halopdf_ui::InstallSpec::new(halopdf_host::target::ShellInfo::default(), std::sync::Arc::new(halopdf_window::system::NoWindows));
        halopdf_ui::shell::embed::install(&cc.egui_ctx, spec, &halopdf_ui_egui::fonts::ui_fonts(halopdf_ui_egui::i18n::Lang::EN))
            .expect("the runtime installs on a fresh context");
        let mut app: HaloPdfApp = support::app(&cc.egui_ctx);
        for (key, value) in [("language", &language), ("theme", &theme)] {
            if let Err(e) = app.set_option(&cc.egui_ctx, key, value) {
                eprintln!("{key}: {e}");
            }
        }
        app.set_office_converter(convert);
        app
    });
    harness.run_steps(4);
    let ctx = harness.ctx.clone();
    let page = Session::new().create_blank(595.0, 842.0, 1).map_err(|e| e.to_string())?.to_vec();
    harness.state_mut().open_bytes(&ctx, "论文.pdf", None, page)?;
    harness.run_steps(6);
    if let Some(tab) = harness
        .query_all_by_role(Role::Tab)
        .find(|t| ["转换", "Convert"].iter().any(|n| t.value().as_deref() == Some(*n) || format!("{t:?}").contains(&format!("\"{n}\""))))
    {
        tab.click();
    }
    harness.run_steps(6);
    if files.is_empty() {
        harness.state_mut().show_office_window();
    }
    for name in files {
        harness.state_mut().open_bytes(&ctx, name, None, b"PK\x03\x04slides".to_vec())?;
    }
    let start = Instant::now();
    // Past the time after which the window says where the program may be waiting.
    let wait = if state == "one" { Duration::from_secs(14) } else { Duration::from_secs(3) };
    while start.elapsed() < wait || (harness.state().render_pending() && start.elapsed() < Duration::from_secs(30)) {
        harness.run_steps(2);
        std::thread::sleep(Duration::from_millis(50));
    }
    let image = harness.render()?;
    let (w, h) = (image.width(), image.height());
    let image = halopdf_image_codecs::Image::from_u8(w, h, halopdf_image_codecs::ChannelLayout::Rgba, image.into_raw()).map_err(|e| e.to_string())?;
    let png = halopdf_image_codecs::encode(&image, halopdf_image_codecs::Format::Png, &halopdf_image_codecs::EncodeOptions::default())
        .map_err(|e| e.to_string())?;
    let path = out.join(format!("{state}.png"));
    std::fs::write(&path, png).map_err(|e| e.to_string())?;
    println!("{}", path.display());
    // A conversion that is still asleep is left to the end of the process.
    std::mem::forget(harness);
    Ok(())
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let out = args.next().ok_or("usage: office_shots OUT_FOLDER [light|dark] [zh-hans|en]")?;
    let (theme, language) = (args.next().unwrap_or_else(|| "light".into()), args.next().unwrap_or_else(|| "zh-hans".into()));
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    for (state, files) in STATES {
        picture(Path::new(&out), state, files, &theme, &language)?;
    }
    std::process::exit(0);
}
