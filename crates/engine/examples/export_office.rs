//! Exports PDFs to Word and PowerPoint files, for looking at the results in other programs.
//!
//! `cargo run -p halopdf-engine --example export_office -- OUT FILE…`

use std::error::Error;
use std::path::PathBuf;
use std::sync::Arc;

use halopdf_engine::Session;
use halopdf_engine::compare::OfficeFormat;

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let out = args.next().ok_or("usage: export_office OUT FILE…")?;
    std::fs::create_dir_all(&out)?;
    for file in args {
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let mut session = Session::new();
        let id = session.open(&name, None, Arc::new(std::fs::read(&file)?), None)?;
        let document = session.get(id).ok_or("the document did not open")?;
        for format in [OfficeFormat::Docx, OfficeFormat::Pptx] {
            let export = document.export_office_checked(format);
            let target = out.join(&name).with_extension(format.extension());
            std::fs::write(&target, &export.bytes)?;
            println!("{}: {} bytes, pages cut short: {:?}", target.display(), export.bytes.len(), export.truncated_pages);
        }
    }
    Ok(())
}
