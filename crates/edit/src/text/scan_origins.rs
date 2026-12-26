//! What lines of a scan said before they were changed. A line that is changed again is then set anew from the letters the scan
//! has, not from the picture the last change laid over them: however often it is changed, it looks as if it was once.
//!
//! It is kept with the page as private data (`/PieceInfo`, ISO 32000-2 §14.5). What it says can still be read off the scan
//! itself, under the picture; redaction, which takes that away, has to take this too ([`forget_scan_origins`]).

use halopdf_cos::PdfString;
use halopdf_geom::Tilted;

use super::scanned::{OcrWord, ocr_words};
use super::{Document, EditError, Object};
use crate::Dict;

/// Its name in the page's private data, and that of the list in it.
const OWNER: &[u8] = b"HaloPDF";
const LINES: &[u8] = b"ScanLines";
/// The most lines kept for a page.
const MOST: usize = 400;

/// A changed line, or paragraph, of a scan.
#[derive(Clone, Debug, PartialEq)]
pub struct ScanOrigin {
    /// Its words by row as they were before its first change.
    pub was: Vec<Vec<OcrWord>>,
    /// Its words by row as they are now.
    pub now: Vec<Vec<OcrWord>>,
}

/// The letters of `rows`, without spaces.
fn says(rows: &[Vec<OcrWord>]) -> String {
    rows.iter().flatten().flat_map(|w| w.text.chars()).filter(|c| !c.is_whitespace()).collect()
}

fn start(rows: &[Vec<OcrWord>]) -> Option<[f64; 2]> {
    rows.iter().flatten().next().map(|w| w.at.origin)
}

/// How far a line may be from where it was put (points) to be the same.
const SAME_PLACE: f64 = 0.6;

impl ScanOrigin {
    /// Whether it is the line that `rows` are the words of.
    pub fn is(&self, rows: &[Vec<OcrWord>]) -> bool {
        let near = start(&self.now).zip(start(rows)).is_some_and(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) < SAME_PLACE);
        near && says(&self.now) == says(rows)
    }
}

fn numbers(at: &Tilted) -> impl Iterator<Item = f64> {
    [at.origin, at.along, at.down, at.size].into_iter().flatten()
}

fn written(rows: &[Vec<OcrWord>]) -> Object {
    let word = |w: &OcrWord| {
        let mut out = vec![Object::String(PdfString::text(&w.text)), Object::Int(i64::from(w.joined))];
        out.extend(numbers(&w.at).map(Object::Real));
        Object::Array(out)
    };
    Object::Array(rows.iter().map(|row| Object::Array(row.iter().map(word).collect())).collect())
}

fn read(doc: &Document, rows: &Object) -> Option<Vec<Vec<OcrWord>>> {
    let word = |w: &Object| {
        let w = doc.resolve(w);
        let [text, joined, rest @ ..] = w.as_array()?.as_slice() else { return None };
        let rest: Vec<f64> = rest.iter().map(Object::as_f64).collect::<Option<_>>()?;
        let [ox, oy, ax, ay, dx, dy, w, h]: [f64; 8] = rest.try_into().ok()?;
        let at = Tilted { origin: [ox, oy], along: [ax, ay], down: [dx, dy], size: [w, h] };
        let sound = [ox, oy, ax, ay, dx, dy, w, h].iter().all(|v| v.is_finite()) && (ax.hypot(ay) - 1.0).abs() < 1e-3;
        let Object::String(text) = &*doc.resolve(text) else { return None };
        let text = text.to_text();
        sound.then(|| OcrWord { text, rect: at.bounds(), at, direction: at.along, joined: joined.as_int() == Some(1) })
    };
    let row = |row: &Object| doc.resolve(row).as_array()?.iter().map(word).collect::<Option<Vec<_>>>();
    doc.resolve(rows).as_array()?.iter().map(row).collect()
}

/// The page's own dictionary, with its private data.
fn private(doc: &Document, page: usize) -> Option<(halopdf_cos::ObjRef, Dict)> {
    let obj = halopdf_model::pages(doc).get(page)?.obj;
    let whole = doc.get(obj);
    let info = whole.as_dict()?.get(b"PieceInfo").and_then(|info| doc.dict(info)).unwrap_or_default();
    Some((obj, info))
}

/// The changed lines of `page` that are still as they were left.
pub fn scan_origins(doc: &Document, page: usize) -> Vec<ScanOrigin> {
    let lines = private(doc, page).and_then(|(_, info)| {
        let own = doc.dict(info.get(OWNER)?)?;
        let data = doc.dict(own.get(b"Private")?)?;
        doc.resolve(data.get(LINES)?).as_array().cloned()
    });
    let line = |line: &Object| {
        let line = doc.dict(line)?;
        Some(ScanOrigin { was: read(doc, line.get(b"Was")?)?, now: read(doc, line.get(b"Now")?)? })
    };
    lines.unwrap_or_default().iter().take(MOST).filter_map(line).collect()
}

/// Whether every picture that a change laid over the scan of `page` is of a line in [`scan_origins`]: without them the page is then
/// as it was scanned. Files changed before these were kept have others.
pub fn scan_origins_are_whole(doc: &Document, page: usize) -> bool {
    let own = private(doc, page).is_some_and(|(_, info)| info.contains(OWNER));
    own || !super::scan_patches::has_scan_patches(doc, page)
}

fn write(doc: &mut Document, page: usize, lines: Option<&[ScanOrigin]>, date: Option<&str>) -> Result<(), EditError> {
    let Some((obj, mut info)) = private(doc, page) else { return Err(EditError::NoSuchPage(page)) };
    let line = |line: &ScanOrigin| {
        let mut out = Dict::new();
        out.set(b"Was".to_vec(), written(&line.was));
        out.set(b"Now".to_vec(), written(&line.now));
        Object::Dict(out)
    };
    if let Some(lines) = lines {
        let mut data = Dict::new();
        data.set(LINES.to_vec(), Object::Array(lines.iter().map(line).collect()));
        let mut own = Dict::new();
        own.set(b"Private".to_vec(), Object::Dict(data));
        if let Some(date) = date {
            own.set(b"LastModified".to_vec(), Object::String(PdfString::text(date)));
        }
        info.set(OWNER.to_vec(), Object::Dict(own));
    } else {
        info.remove(OWNER);
    }
    doc.update_dict(obj, |d| {
        if info.is_empty() {
            d.remove(b"PieceInfo");
        } else {
            d.set(b"PieceInfo".to_vec(), Object::Dict(info));
            if let Some(date) = date {
                d.set(b"LastModified".to_vec(), Object::String(PdfString::text(date)));
            }
        }
    })?;
    Ok(())
}

/// Note that the line of `page` whose words were `before` was changed, and now is the paragraph that says `text`. Only for a page
/// whose notes were whole before that change ([`scan_origins_are_whole`]).
pub fn keep_scan_origin(
    doc: &mut Document,
    page: usize,
    before: Vec<Vec<OcrWord>>,
    text: &str,
    date: Option<&str>,
) -> Result<(), EditError> {
    let mut lines = scan_origins(doc, page);
    let was = match lines.iter().position(|line| line.is(&before)) {
        Some(at) => lines.remove(at).was,
        None => before.clone(),
    };
    let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let near = start(&before).unwrap_or_default();
    let mut found: Option<(f64, Vec<Vec<OcrWord>>)> = None;
    let blocks = super::text_blocks(doc, page)?;
    for block in blocks.iter().enumerate().filter(|(_, b)| b.invisible && !text.is_empty()).map(|(i, _)| i) {
        let same = blocks[block].editor_text.chars().filter(|c| !c.is_whitespace()).eq(text.chars());
        let Some(rows) = (if same { ocr_words(doc, page, block)? } else { None }) else { continue };
        let Some(at) = start(&rows) else { continue };
        let off = (at[0] - near[0]).hypot(at[1] - near[1]);
        if found.as_ref().is_none_or(|(least, _)| off < *least) {
            found = Some((off, rows));
        }
    }
    // What was taken away altogether can't be opened again. One that says what it did at first keeps its note: its words were
    // where they are in that, not where they were put back.
    if let Some((_, now)) = found {
        lines.push(ScanOrigin { was, now });
        if lines.len() > MOST {
            lines.remove(0);
        }
    }
    write(doc, page, Some(&lines), date)
}

/// Forget what the changed lines of `page` said before.
pub fn forget_scan_origins(doc: &mut Document, page: usize) -> Result<(), EditError> {
    if private(doc, page).is_none_or(|(_, info)| !info.contains(OWNER)) {
        return Ok(());
    }
    write(doc, page, None, None)
}
