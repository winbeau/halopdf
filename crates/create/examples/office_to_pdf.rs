//! Converts Office documents with the programs on this computer, and says how it went: for trying
//! the real PowerPoint, which no test drives.
//!
//! `cargo run -p halopdf-create --example office_to_pdf -- [--libreoffice] [--lossless] [--native made.pdf] OUT FILE…`
//!
//! `--native` puts the pictures of one presentation back into a PDF PowerPoint made before.

use std::path::{Path, PathBuf};
use std::time::Instant;

use halopdf_create::office::{Converted, Engine, Follow, OfficeProblem, PictureMode, Request, convert_office, restore_pictures};

fn main() -> std::process::ExitCode {
    let mut files = Vec::new();
    let (mut engine, mut pictures, mut native) = (Engine::Microsoft, PictureMode::Compact, None);
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--libreoffice") => engine = Engine::LibreOffice,
            Some("--lossless") => pictures = PictureMode::Lossless,
            Some("--native") => native = args.next().map(PathBuf::from),
            _ => files.push(PathBuf::from(arg)),
        }
    }
    let Some((out, files)) = files.split_first() else {
        eprintln!("usage: office_to_pdf [--libreoffice] [--lossless] [--native made.pdf] OUT FILE…");
        return std::process::ExitCode::from(2);
    };
    let mut failed = false;
    for file in files {
        let started = Instant::now();
        match convert(file, engine, pictures, native.as_deref()) {
            Ok(made) => {
                let target = out.join(file.file_stem().unwrap_or_default()).with_extension("pdf");
                let written = std::fs::create_dir_all(out).and_then(|()| std::fs::write(&target, &made.pdf));
                println!("{}: {} in {:.1} s, {} bytes", target.display(), made.program.name(), started.elapsed().as_secs_f64(), made.pdf.len());
                if let Some(pictures) = made.pictures {
                    println!("  {} pictures put back; not checked: {:?}", pictures.restored, pictures.unchecked);
                    pictures.kept.iter().for_each(|k| println!("  slide {}: {} kept ({:?})", k.slide, k.name, k.why));
                }
                failed |= written.is_err();
            }
            Err(problem) => {
                println!("{}: {problem} ({problem:?}), after {:.1} s", file.display(), started.elapsed().as_secs_f64());
                failed = true;
            }
        }
    }
    std::process::ExitCode::from(u8::from(failed))
}

fn convert(file: &Path, engine: Engine, pictures: PictureMode, native: Option<&Path>) -> Result<Converted, OfficeProblem> {
    let read = |path: &Path| std::fs::read(path).map_err(|e| OfficeProblem::Local(e.to_string()));
    let bytes = read(file)?;
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let request = Request { name: &name, bytes: &bytes, path: Some(file), engine, pictures };
    let started = Instant::now();
    let follow = Follow { step: &|step| println!("  {:5.1} s: {step:?}", started.elapsed().as_secs_f64()), cancelled: &|| false };
    match native {
        Some(native) => restore_pictures(&request, read(native)?, follow),
        None => convert_office(&request, follow),
    }
}
