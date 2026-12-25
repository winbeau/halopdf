//! Other files to combine with or copy pages from: opening them, and why one can't be used.

use std::borrow::Cow;
use std::sync::Arc;

use crate::page_damage::{Taken, check_whole, lost_among, without_part_marks};
use crate::{EditError, SourceProblem, guard, office};

/// A file to combine: its name (the bookmark title), bytes, and page range (`None`: all).
pub type CombineSource = (String, Arc<Vec<u8>>, Option<String>);

/// What a combine produced: the new PDF bytes, and the fields renamed to keep colliding names
/// separate (old fully-qualified name → new one), in order across the sources.
#[derive(Debug)]
pub struct Combined {
    pub bytes: Arc<Vec<u8>>,
    pub renamed_fields: Vec<(String, String)>,
}

/// Convert an Office document (Word, Excel, PowerPoint, OpenDocument, RTF) to PDF with the program
/// asked for, and check the result opens. It takes seconds to minutes, so callers keep it off the
/// frame thread, follow it and may stop it.
pub fn convert_office(request: &office::Request<'_>, follow: office::Follow<'_>) -> Result<office::Converted, office::OfficeProblem> {
    let program = office::office_program(request.name, request.engine)?;
    // The converters read untrusted files: a panic in one must not take the app down.
    let made = guard(|| office::convert_office(request, follow)).unwrap_or_else(|why| Err(office::OfficeProblem::Refused(program, why)))?;
    let pdf = Arc::new(made.pdf);
    open_source(request.name, &pdf).map_err(|_| office::OfficeProblem::NoPdf(made.program))?;
    Ok(office::Converted { pdf: Arc::unwrap_or_clone(pdf), ..made })
}

/// Convert the Office document `bytes` named `name` to PDF with an installed LibreOffice, and check
/// the result opens: for callers that can neither follow a conversion nor stop it. It runs a separate
/// process for seconds, so callers keep it off the frame thread. Desktop only: on the web it
/// returns an error.
pub fn office_to_pdf(name: &str, bytes: &Arc<Vec<u8>>) -> Result<Arc<Vec<u8>>, EditError> {
    let pdf = Arc::new(halopdf_create::office_to_pdf(name, bytes)?);
    open_source(name, &pdf)?;
    Ok(pdf)
}

/// Parse another PDF to copy pages from.
pub(crate) fn open_source(name: &str, bytes: &Arc<Vec<u8>>) -> Result<halopdf_cos::Document, EditError> {
    open_source_with(name, bytes, None)
}

/// [`open_source`], authenticating with `password` (user or owner) for an encrypted file.
pub(crate) fn open_source_with(name: &str, bytes: &Arc<Vec<u8>>, password: Option<&str>) -> Result<halopdf_cos::Document, EditError> {
    source_document(bytes, password).map_err(|p| EditError::Source(format!("{name}: {p}")))
}

/// [`open_source`] for pages inserted into `dest`. A source that withholds page extraction but
/// allows assembly is accepted when `dest` will be saved under the very same protection (file
/// key and `/Encrypt` values), as when pages cut or copied from a document are pasted back into
/// it: they never leave its protection (#5081).
pub(crate) fn open_source_into(name: &str, bytes: &Arc<Vec<u8>>, dest: &halopdf_cos::Document) -> Result<halopdf_cos::Document, EditError> {
    let same_protection = |src: &halopdf_cos::Document| match (src.security(), dest.output_handler()) {
        (Some(s), Some(d)) => s.file_key() == d.file_key() && s.dict() == d.dict(),
        _ => false,
    };
    let permitted = |src: &halopdf_cos::Document| src.permissions().is_none_or(|p| p.extract_pages() || (p.assemble() && same_protection(src)));
    source_document_if(bytes, None, permitted).map_err(|p| EditError::Source(format!("{name}: {p}")))
}

/// Refuses the file `name` as a source of `pages` (0-based; `None` for all) when one of them has
/// content that can't be read: the copy has nothing for that, and would pass for an empty page.
fn check_source(name: &str, doc: &halopdf_cos::Document, pages: Option<&[usize]>) -> Result<(), EditError> {
    match lost_among(doc, pages) {
        Some(lost) => Err(EditError::Source(format!("{name}: Page {} has content that can't be read. Leave that page out.", lost.page + 1))),
        None => Ok(()),
    }
}

/// `doc`, the file `name` read from `bytes`, as `pages` of it (0-based; `None` for all) are copied from
/// it. Refused when a picture or the like of those pages can't be read, or when they are all it has and
/// more of it are missing, unless `accepted` has it ([`crate::Session::accept_missing_pages_in`]).
pub(crate) fn whole_source<'a>(
    name: &str,
    doc: &'a halopdf_cos::Document,
    pages: Option<&[usize]>,
    bytes: &Arc<Vec<u8>>,
    accepted: &[std::sync::Weak<Vec<u8>>],
) -> Result<Cow<'a, halopdf_cos::Document>, EditError> {
    check_source(name, doc, pages)?;
    if !accepted.iter().any(|known| known.ptr_eq(&Arc::downgrade(bytes))) {
        check_whole(Some(name), doc, Taken::Pages(pages))?;
    }
    without_part_marks(doc)
}

/// Import the comments of `src` onto the pages of `doc` with the same numbers.
pub(crate) fn import_pdf_comments(doc: &mut halopdf_cos::Document, src: &halopdf_cos::Document) -> Result<(), EditError> {
    if halopdf_organize::import_comments(doc, src)? == 0 {
        return Err(halopdf_xfdf::DataError::NothingImported.into());
    }
    Ok(())
}

/// Parse another PDF to import comments from, whatever its permissions allow.
pub(crate) fn comment_source(bytes: &Arc<Vec<u8>>) -> Result<halopdf_cos::Document, SourceProblem> {
    match std::panic::catch_unwind(|| read(bytes, None)) {
        Ok(Ok(d)) => Ok(d),
        Ok(Err(halopdf_cos::CosError::NeedsPassword)) => Err(SourceProblem::Password),
        Ok(Err(e)) => Err(SourceProblem::Unreadable(e.to_string())),
        Err(_) => Err(SourceProblem::Unreadable("the file could not be read".into())),
    }
}

/// The document in `bytes`, without what its updates deleted: rebuilding a broken table finds that too.
fn read(bytes: &Arc<Vec<u8>>, password: Option<&str>) -> Result<halopdf_cos::Document, halopdf_cos::CosError> {
    let mut doc = halopdf_cos::Document::open_with_password(bytes.clone(), password)?;
    halopdf_cos::settle(&mut doc);
    Ok(doc)
}

fn source_document(bytes: &Arc<Vec<u8>>, password: Option<&str>) -> Result<halopdf_cos::Document, SourceProblem> {
    source_document_if(bytes, password, |d| d.permissions().is_none_or(|p| p.extract_pages()))
}

/// Open `bytes` as a page source, refused as [`SourceProblem::NotPermitted`] unless `permitted`.
fn source_document_if(
    bytes: &Arc<Vec<u8>>,
    password: Option<&str>,
    permitted: impl Fn(&halopdf_cos::Document) -> bool,
) -> Result<halopdf_cos::Document, SourceProblem> {
    match std::panic::catch_unwind(|| read(bytes, password)) {
        Ok(Ok(d)) if !permitted(&d) => Err(SourceProblem::NotPermitted),
        Ok(Ok(d)) => Ok(d),
        Ok(Err(halopdf_cos::CosError::NeedsPassword)) => Err(SourceProblem::Password),
        Ok(Err(halopdf_cos::CosError::WrongPassword)) => Err(SourceProblem::WrongPassword),
        Ok(Err(e)) => Err(SourceProblem::Unreadable(e.to_string())),
        Err(_) => Err(SourceProblem::Unreadable("the file could not be read".into())),
    }
}

/// Whether `bytes` can be combined, opened with `password` (user or owner) if given, and if not
/// why: what Combine would refuse it for, so the Combine files list can say so before Combine
/// is pressed. The owner (permissions) password lifts the restriction on copying pages.
pub fn combine_source_check(bytes: &Arc<Vec<u8>>, password: Option<&str>) -> Result<(), SourceProblem> {
    source_document(bytes, password).map(|_| ())
}

/// The number of pages of `bytes`, opened with `password` (user or owner) if given, whatever
/// its permissions allow; `None` when it can't be read.
pub fn source_page_count(bytes: &Arc<Vec<u8>>, password: Option<&str>) -> Option<usize> {
    let doc = std::panic::catch_unwind(|| halopdf_cos::Document::open_with_password(bytes.clone(), password)).ok()?.ok()?;
    halopdf_organize::page_count(&doc).ok()
}
