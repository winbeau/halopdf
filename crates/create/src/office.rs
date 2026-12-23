//! Office documents (Word, Excel, PowerPoint, OpenDocument, RTF) to PDF, by a program that reads them
//! better than HaloPDF could: Microsoft's own where it is installed, or LibreOffice. HaloPDF never
//! lays these formats out itself.
//!
//! Detection ([`is_office`]) is pure and works everywhere. Conversion ([`convert_office`]) runs only
//! on desktop builds:
//!
//! - PowerPoint exports a private copy of a presentation ([`microsoft`]). The pictures it made smaller
//!   are then put back from the presentation ([`restore`]), and the result compared with what
//!   PowerPoint drew ([`check`]).
//! - LibreOffice gets its own temporary folder and a fresh profile with macros and untrusted links
//!   turned off ([`libreoffice`]).
//!
//! No program is swapped for another without saying so: when one fails, the caller hears why.

use std::path::Path;

use crate::CreateError;

#[cfg(not(target_arch = "wasm32"))]
mod check;
#[cfg(not(target_arch = "wasm32"))]
mod libreoffice;
#[cfg(not(target_arch = "wasm32"))]
mod microsoft;
#[cfg(not(target_arch = "wasm32"))]
mod package;
#[cfg(not(target_arch = "wasm32"))]
mod pictures;
#[cfg(not(target_arch = "wasm32"))]
mod process;
#[cfg(not(target_arch = "wasm32"))]
mod restore;
#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod restore_tests;

/// File extensions of the Office documents converted to PDF.
pub const OFFICE_EXTENSIONS: &[&str] = &[
    // Word and Writer
    "doc", "docx", "docm", "dot", "dotx", "dotm", "odt", "ott", "rtf", //
    // Excel and Calc
    "xls", "xlsx", "xlsm", "xlt", "xltx", "xltm", "ods", "ots", //
    // PowerPoint and Impress
    "ppt", "pptx", "pptm", "pot", "potx", "potm", "pps", "ppsx", "ppsm", "odp", "otp",
];

/// The OLE compound-file signature of Office 97–2003 files (`.doc`, `.xls`, `.ppt`).
const OLE: &[u8] = &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

/// The longest a conversion may run before LibreOffice is stopped. A fresh profile costs a
/// few seconds on its own; large spreadsheets take longer.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

/// The largest PDF read back from a converter.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
const MAX_PDF: u64 = 512 * 1024 * 1024;

/// `name`'s extension as it appears in [`OFFICE_EXTENSIONS`], if it is one.
fn office_extension(name: &str) -> Option<&'static str> {
    let (_, ext) = name.rsplit_once('.')?;
    OFFICE_EXTENSIONS.iter().copied().find(|e| ext.eq_ignore_ascii_case(e))
}

/// Whether `bytes` named `name` is an Office document: an Office extension, and the bytes start
/// like one (an OLE compound file, a ZIP package as OOXML and OpenDocument are, or RTF).
pub fn is_office(name: &str, bytes: &[u8]) -> bool {
    office_extension(name).is_some() && (bytes.starts_with(OLE) || bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"{\\rtf"))
}

/// A program that makes PDFs of Office documents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Program {
    PowerPoint,
    Word,
    Excel,
    LibreOffice,
}

impl Program {
    /// Its name, the same in every language.
    pub fn name(self) -> &'static str {
        match self {
            Self::PowerPoint => "PowerPoint",
            Self::Word => "Word",
            Self::Excel => "Excel",
            Self::LibreOffice => "LibreOffice",
        }
    }

    /// Whether it is on this computer.
    pub fn is_installed(self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        let found = match self {
            Self::LibreOffice => libreoffice::libreoffice().is_some(),
            _ => microsoft::is_installed(self),
        };
        #[cfg(target_arch = "wasm32")]
        let found = false;
        found
    }
}

/// Which program the user wants.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Engine {
    /// The program the document was made for, or LibreOffice without it.
    #[default]
    Automatic,
    /// The program the document was made for.
    Microsoft,
    LibreOffice,
}

/// How pictures go into the PDF.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PictureMode {
    /// At their own resolution, photographs as JPEG of high quality.
    #[default]
    Compact,
    /// Every pixel as it is in the document.
    Lossless,
}

/// What kind of document an extension stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    Text,
    Sheet,
    Slides,
}

fn family(ext: &str) -> Family {
    match ext {
        "ods" | "ots" => Family::Sheet,
        "odp" | "otp" => Family::Slides,
        _ if ext.starts_with("xl") => Family::Sheet,
        _ if ext.starts_with("pp") || ext.starts_with("po") => Family::Slides,
        _ => Family::Text,
    }
}

/// The program that makes the PDF of `name`: `installed` says which are there. `Err` names the one
/// that is missing. OpenDocument files always go to LibreOffice, whose own format they are.
fn choose(ext: &str, engine: Engine, installed: &dyn Fn(Program) -> bool) -> Result<Program, OfficeProblem> {
    let own = match family(ext) {
        Family::Slides if !matches!(ext, "odp" | "otp") => Some(Program::PowerPoint),
        // Word and Excel aren't driven yet: LibreOffice makes these.
        _ => None,
    };
    let free = || if installed(Program::LibreOffice) { Ok(Program::LibreOffice) } else { Err(OfficeProblem::Missing(Program::LibreOffice)) };
    match (engine, own) {
        (Engine::Microsoft, Some(own)) if !installed(own) => Err(OfficeProblem::Missing(own)),
        (Engine::Automatic | Engine::Microsoft, Some(own)) if installed(own) => Ok(own),
        _ => free(),
    }
}

/// The program [`convert_office`] would use for the document `name` on this computer, if there is
/// one.
pub fn office_program(name: &str, engine: Engine) -> Result<Program, OfficeProblem> {
    let ext = office_extension(name).ok_or(OfficeProblem::NotOffice)?;
    choose(ext, engine, &Program::is_installed)
}

/// Why an Office document wasn't converted.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OfficeProblem {
    #[error("this isn't a Word, Excel or PowerPoint file")]
    NotOffice,
    #[error("opening Word, Excel and PowerPoint files needs {}, which isn't installed{}", .0.name(), if *.0 == Program::LibreOffice { " (get it free from libreoffice.org)" } else { "" })]
    Missing(Program),
    #[error("it needs a password to open; save a copy without one and convert that")]
    Password,
    /// The user has the same file open with changes that aren't in it yet.
    #[error("it has unsaved changes in {}; save it there first", .0.name())]
    Unsaved(Program),
    /// The user has not let HaloPDF control the program.
    #[error("HaloPDF isn't allowed to control {}; allow it in System Settings ▸ Privacy & Security ▸ Automation", .0.name())]
    NotAllowed(Program),
    /// The program could not write into the work folder: the user has not let it.
    #[error("{} couldn't save into HaloPDF's work folder; when it asks for access, choose the folder Work and allow it", .0.name())]
    NoAccess(Program),
    #[error("{} took longer than {} seconds and was stopped", .0.name(), .1)]
    TimedOut(Program, u64),
    #[error("{} was closed before the PDF was finished", .0.name())]
    Closed(Program),
    #[error("couldn't start {}: {}", .0.name(), .1)]
    NotStarted(Program, String),
    #[error("{} couldn't convert it ({})", .0.name(), .1)]
    Refused(Program, String),
    #[error("{} didn't produce a PDF; the file may be damaged or password-protected", .0.name())]
    NoPdf(Program),
    /// The converted PDF is larger than this many megabytes.
    #[error("the converted PDF is larger than {0} MB")]
    TooLarge(u64),
    /// Something on this computer, such as a full disk.
    #[error("{0}")]
    Local(String),
    #[error("the conversion was cancelled")]
    Cancelled,
}

impl OfficeProblem {
    /// Whether another program may do better: not when the document is the trouble.
    pub fn is_the_programs(&self) -> bool {
        match self {
            Self::Missing(p)
            | Self::Unsaved(p)
            | Self::NotAllowed(p)
            | Self::NoAccess(p)
            | Self::TimedOut(p, _)
            | Self::Closed(p)
            | Self::NotStarted(p, _)
            | Self::Refused(p, _)
            | Self::NoPdf(p) => *p != Program::LibreOffice,
            Self::NotOffice | Self::Password | Self::TooLarge(_) | Self::Local(_) | Self::Cancelled => false,
        }
    }
}

/// Why a picture is in the PDF as the program drew it, not as it is in the document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WhyKept {
    Transparent,
    Cropped,
    /// Recoloured, or cropped past its edges.
    Effects,
    /// Only linked to, not in the file.
    Linked,
    /// CMYK, or more than 8 bits a colour.
    Colours,
    Unreadable,
    TooLarge,
    /// The program's version is larger than the document's.
    Smaller,
    /// No picture in the PDF is this one beyond doubt.
    NotFound,
}

/// A picture left as the program drew it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptPicture {
    /// The first slide it is on, from 1.
    pub slide: usize,
    /// Its file name in the document, or the name PowerPoint shows for it.
    pub name: String,
    pub why: WhyKept,
}

/// What became of a presentation's pictures.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pictures {
    /// How many are in the PDF at their full size.
    pub restored: usize,
    pub kept: Vec<KeptPicture>,
    /// Why no picture was put back at all: the PDF is just as PowerPoint made it.
    pub unchecked: Option<String>,
}

/// A converted document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Converted {
    pub pdf: Vec<u8>,
    pub program: Program,
    /// Only for a presentation PowerPoint converted, in one of the newer formats.
    pub pictures: Option<Pictures>,
}

/// A document to convert.
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    pub name: &'a str,
    pub bytes: &'a [u8],
    /// Where it is, to notice that the user has it open with unsaved changes.
    pub path: Option<&'a Path>,
    pub engine: Engine,
    pub pictures: PictureMode,
}

/// How far a conversion is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Another conversion is using the program.
    Waiting,
    Converting(Program),
    /// Putting the pictures back and comparing the result.
    Pictures,
}

/// How the caller follows a conversion, and stops it.
#[derive(Clone, Copy)]
pub struct Follow<'a> {
    pub step: &'a dyn Fn(Step),
    pub cancelled: &'a dyn Fn() -> bool,
}

/// Convert an Office document to PDF. It takes seconds to minutes, so callers keep it off the frame
/// thread.
#[cfg(target_arch = "wasm32")]
pub fn convert_office(_: &Request<'_>, _: Follow<'_>) -> Result<Converted, OfficeProblem> {
    Err(OfficeProblem::Missing(Program::LibreOffice))
}

/// Convert an Office document to PDF. It takes seconds to minutes, so callers keep it off the frame
/// thread.
#[cfg(not(target_arch = "wasm32"))]
pub fn convert_office(request: &Request<'_>, follow: Follow<'_>) -> Result<Converted, OfficeProblem> {
    let ext = office_extension(request.name).ok_or(OfficeProblem::NotOffice)?;
    if package::needs_password(request.bytes) {
        return Err(OfficeProblem::Password);
    }
    match office_program(request.name, request.engine)? {
        Program::LibreOffice => {
            let program = libreoffice::libreoffice().ok_or(OfficeProblem::Missing(Program::LibreOffice))?;
            (follow.step)(Step::Converting(Program::LibreOffice));
            let pdf = libreoffice::convert_with(&program, ext, request.bytes, request.pictures, TIMEOUT, follow.cancelled)?;
            Ok(Converted { pdf, program: Program::LibreOffice, pictures: None })
        }
        program => {
            let office = microsoft::Office::here()?;
            with_microsoft(program, request, follow, &|snapshot, extension| office.export(program, snapshot, extension, request.path, follow))
        }
    }
}

/// Makes the PDF of a document's bytes, of the kind an extension names.
#[cfg(not(target_arch = "wasm32"))]
type Export<'a> = &'a dyn Fn(&[u8], &str) -> Result<Vec<u8>, OfficeProblem>;

/// Convert with one of Microsoft's programs. `export` makes the PDF of a document with an extension;
/// tests put in one that was made before.
#[cfg(not(target_arch = "wasm32"))]
fn with_microsoft(
    program: Program,
    request: &Request<'_>,
    follow: Follow<'_>,
    export: Export<'_>,
) -> Result<Converted, OfficeProblem> {
    let packaged = package::is_package(request.bytes);
    let (old, new) = match program {
        Program::Word => ("doc", "docx"),
        Program::Excel => ("xls", "xlsx"),
        _ => ("ppt", "pptx"),
    };
    // Without macros, and as a plain document: a template or a show would open as something else.
    let plain = if packaged { package::plain_copy(request.bytes).map_err(|_| OfficeProblem::NoPdf(program))? } else { None };
    let bytes = plain.as_deref().unwrap_or(request.bytes);
    let native = export(bytes, if packaged { new } else { old })?;
    if program != Program::PowerPoint || !packaged {
        return Ok(Converted { pdf: native, program, pictures: None });
    }
    (follow.step)(Step::Pictures);
    let native = std::sync::Arc::new(native);
    // PowerPoint's PDF is good as it is: whatever goes wrong with the pictures must not lose it.
    let restored = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| restore::restore(bytes, &native, request.pictures, follow.cancelled)))
        .unwrap_or_else(|_| Err("the pictures could not be read".into()));
    if (follow.cancelled)() {
        return Err(OfficeProblem::Cancelled);
    }
    let (pdf, pictures) = match restored {
        Ok(restored) => (restored.pdf, restored.pictures),
        Err(why) => (std::sync::Arc::unwrap_or_clone(native), Pictures { unchecked: Some(why), ..Pictures::default() }),
    };
    Ok(Converted { pdf, program, pictures: Some(pictures) })
}

/// Put the pictures of a presentation back into a PDF PowerPoint made of it before.
#[cfg(not(target_arch = "wasm32"))]
pub fn restore_pictures(request: &Request<'_>, native: Vec<u8>, follow: Follow<'_>) -> Result<Converted, OfficeProblem> {
    with_microsoft(Program::PowerPoint, request, follow, &|_, _| Ok(native.clone()))
}

/// Convert the Office document `bytes` named `name` to PDF bytes with LibreOffice, for callers that
/// can neither follow a conversion nor stop it.
pub fn office_to_pdf(name: &str, bytes: &[u8]) -> Result<Vec<u8>, CreateError> {
    let request = Request { name, bytes, path: None, engine: Engine::LibreOffice, pictures: PictureMode::Compact };
    let follow = Follow { step: &|_| {}, cancelled: &|| false };
    convert_office(&request, follow).map(|c| c.pdf).map_err(|problem| CreateError::Office(format!("{name}: {problem}")))
}

/// Where LibreOffice is installed, if it is: `HALOPDF_SOFFICE`, then the `PATH`, then the
/// usual install folders.
#[cfg(not(target_arch = "wasm32"))]
pub fn libreoffice() -> Option<std::path::PathBuf> {
    libreoffice::libreoffice()
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) const DOCX_HEAD: &[u8] = b"PK\x03\x04\x14\x00\x06\x00";

    #[test]
    fn office_files_are_recognised_by_extension_and_signature() {
        assert!(is_office("Report.docx", DOCX_HEAD));
        assert!(is_office("SHEET.XLSX", DOCX_HEAD));
        assert!(is_office("deck.odp", DOCX_HEAD));
        assert!(is_office("old.doc", OLE));
        assert!(is_office("old.ppt", &[OLE, b"rest"].concat()));
        assert!(is_office("letter.rtf", b"{\\rtf1\\ansi"));
        // Word saves RTF under .doc too.
        assert!(is_office("letter.doc", b"{\\rtf1\\ansi"));
    }

    #[test]
    fn other_files_are_not_office_documents() {
        // The right signature with another extension, or an Office name with other bytes.
        assert!(!is_office("archive.zip", DOCX_HEAD));
        assert!(!is_office("Report.docx", b"%PDF-1.7"));
        assert!(!is_office("Report.docx", b"plain text"));
        assert!(!is_office("Report.docx", b""));
        assert!(!is_office("docx", DOCX_HEAD));
        assert!(!is_office("", DOCX_HEAD));
        // A multi-byte name never splits a character.
        assert!(!is_office("résumé.dócx", DOCX_HEAD));
        assert!(is_office("résumé.docx", DOCX_HEAD));
    }

    /// Which program makes the PDF, for each choice and what is installed.
    #[test]
    fn the_program_a_document_was_made_for_comes_first() {
        use Program::{LibreOffice, PowerPoint};
        let pick = |ext: &str, engine, there: &[Program]| choose(ext, engine, &|p| there.contains(&p));
        let both = [PowerPoint, LibreOffice];
        for ext in ["ppt", "pptx", "pptm", "ppsx", "pot"] {
            assert_eq!(pick(ext, Engine::Automatic, &both), Ok(PowerPoint), "{ext}");
            assert_eq!(pick(ext, Engine::LibreOffice, &both), Ok(LibreOffice), "{ext}");
            assert_eq!(pick(ext, Engine::Automatic, &[LibreOffice]), Ok(LibreOffice), "{ext}");
            // Asked for by name, it isn't replaced by another.
            assert_eq!(pick(ext, Engine::Microsoft, &[LibreOffice]), Err(OfficeProblem::Missing(PowerPoint)), "{ext}");
        }
        for ext in ["odp", "ods", "odt"] {
            assert_eq!(pick(ext, Engine::Microsoft, &both), Ok(LibreOffice), "{ext}: its own format");
        }
        assert_eq!(pick("pptx", Engine::Automatic, &[]), Err(OfficeProblem::Missing(LibreOffice)));
        assert_eq!(pick("pptx", Engine::LibreOffice, &[PowerPoint]), Err(OfficeProblem::Missing(LibreOffice)));
    }

    /// Another program is offered only when the first one is at fault.
    #[test]
    fn another_program_is_offered_when_it_may_do_better() {
        assert!(OfficeProblem::TimedOut(Program::PowerPoint, 300).is_the_programs());
        assert!(OfficeProblem::NotAllowed(Program::PowerPoint).is_the_programs());
        assert!(!OfficeProblem::Password.is_the_programs());
        assert!(!OfficeProblem::NoPdf(Program::LibreOffice).is_the_programs());
    }
}
