//! Proof that a PDF with pictures put back draws what PowerPoint's own PDF draws.
//!
//! The two are walked side by side from their catalogs. Everything reachable must be the same:
//! every page's drawing commands and those of the forms in them, the fonts with their embedded
//! files and character maps (so the text), colour spaces, links, tags and outlines. Only what was
//! meant to change may: the pictures put back, each decoded here and compared with its source, and
//! the boxes of the pages. Follows the checks of `restore_and_verify` in PPTX Precise for Mac 1.2.0,
//! Copyright (c) 2026 Wenbiao Zhao, MIT (licenses/pptx-precise-mac/LICENSE), which compared the
//! drawing commands, text and fonts.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use halopdf_cos::{Dict, Document, ImageBudget, ObjRef, Object, Stream};

use super::pictures::native_pixels;

/// What stands in a picture's place.
pub(super) struct Replaced {
    /// The digest of the samples it must decode to.
    pub digest: [u8; 32],
    pub size: (u32, u32),
}

/// Compares `pdf` with `native`; `Err` says what differs. `boxes` are the pages' new boxes.
pub(super) fn check(native: &Document, pdf: &Arc<Vec<u8>>, replaced: &HashMap<ObjRef, Replaced>, boxes: &[[f64; 4]]) -> Result<(), String> {
    let new = Document::open(pdf.clone()).map_err(|e| e.to_string())?;
    let (old_pages, new_pages) = (halopdf_model::pages(native), halopdf_model::pages(&new));
    if old_pages.len() != new_pages.len() || new_pages.len() != boxes.len() {
        return Err("the number of pages changed".into());
    }
    let mut walk = Walk { native, new: &new, replaced, pages: old_pages.iter().map(|p| p.obj).collect(), seen: HashSet::new(), open: Vec::new() };
    for ((old, page), exact) in old_pages.iter().zip(&new_pages).zip(boxes) {
        let sides: Option<Vec<f64>> =
            page.dict.get(b"MediaBox").and_then(|b| new.resolve(b).as_array().map(|a| a.iter().map(|v| v.as_f64()).collect())).flatten();
        if !sides.is_some_and(|s| s.len() == 4 && s.iter().zip(exact).all(|(a, b)| (a - b).abs() < 1e-4)) {
            return Err("a page has the wrong size".into());
        }
        walk.open.push((Object::Ref(old.obj), Object::Ref(page.obj)));
    }
    if let (Some(old), Some(new)) = (native.root(), new.root()) {
        walk.open.push((Object::Ref(old), Object::Ref(new)));
    }
    walk.run()
}

struct Walk<'a> {
    native: &'a Document,
    new: &'a Document,
    replaced: &'a HashMap<ObjRef, Replaced>,
    pages: HashSet<ObjRef>,
    seen: HashSet<(ObjRef, ObjRef)>,
    open: Vec<(Object, Object)>,
}

impl Walk<'_> {
    fn run(&mut self) -> Result<(), String> {
        let mut budget = ImageBudget::new(self.new);
        while let Some((old, new)) = self.open.pop() {
            match (&old, &new) {
                (Object::Ref(a), Object::Ref(b)) => {
                    if !self.seen.insert((*a, *b)) {
                        continue;
                    }
                    let (from, to) = (self.native.get(*a), self.new.get(*b));
                    match self.replaced.get(a) {
                        Some(replaced) => self.picture(&from, &to, replaced, &mut budget)?,
                        None => self.same(&from, &to, self.pages.contains(a)).map_err(|what| format!("object {}: {what}", a.num))?,
                    }
                }
                _ => self.same(&old, &new, false)?,
            }
        }
        Ok(())
    }

    /// Whether two values say the same; what they refer to is compared in its turn.
    fn same(&mut self, old: &Object, new: &Object, page: bool) -> Result<(), String> {
        match (old, new) {
            (Object::Dict(a), Object::Dict(b)) => {
                let boxes: &[&[u8]] = if page { &[b"MediaBox", b"CropBox"] } else { &[] };
                self.entries(a, b, boxes)
            }
            (Object::Stream(a), Object::Stream(b)) => {
                self.entries(&a.dict, &b.dict, &[b"Length"])?;
                if same_data(a, b) { Ok(()) } else { Err("the data of a stream changed".into()) }
            }
            (Object::Array(a), Object::Array(b)) if a.len() == b.len() => {
                self.open.extend(a.iter().cloned().zip(b.iter().cloned()));
                Ok(())
            }
            (Object::Ref(_), Object::Ref(_)) => {
                self.open.push((old.clone(), new.clone()));
                Ok(())
            }
            (Object::Ref(a), Object::Null) if matches!(&*self.native.get(*a), Object::Null) => Ok(()),
            (Object::Int(_) | Object::Real(_), Object::Int(_) | Object::Real(_)) => {
                let (a, b) = (old.as_f64().unwrap_or(f64::NAN), new.as_f64().unwrap_or(f64::NAN));
                if (a - b).abs() <= 1e-6 * a.abs().max(1.0) { Ok(()) } else { Err(format!("a number changed from {a} to {b}")) }
            }
            // The same text may be written in either of two ways.
            (Object::String(a), Object::String(b)) if a.bytes == b.bytes => Ok(()),
            _ if old == new => Ok(()),
            _ => Err(format!("{} became {}", kind(old), kind(new))),
        }
    }

    fn entries(&mut self, old: &Dict, new: &Dict, except: &[&[u8]]) -> Result<(), String> {
        let count = |d: &Dict| d.iter().filter(|(k, v)| !except.contains(&k.as_slice()) && !matches!(v, Object::Null)).count();
        if count(old) != count(new) {
            return Err("a dictionary lost or gained entries".into());
        }
        for (key, value) in old.iter().filter(|(k, v)| !except.contains(&k.as_slice()) && !matches!(v, Object::Null)) {
            let other = new.get(key).ok_or_else(|| format!("/{} is gone", String::from_utf8_lossy(key)))?;
            self.open.push((value.clone(), other.clone()));
        }
        Ok(())
    }

    /// A picture put back: it must decode to its source's samples, and the rest of its entries be
    /// those of the picture it replaces.
    fn picture(&mut self, old: &Object, new: &Object, replaced: &Replaced, budget: &mut ImageBudget) -> Result<(), String> {
        const OWN: &[&[u8]] = &[b"Length", b"DL", b"Filter", b"DecodeParms", b"Width", b"Height", b"BitsPerComponent", b"ColorSpace"];
        let (Object::Stream(old), Object::Stream(new)) = (old, new) else { return Err("a picture is gone".into()) };
        self.entries(&old.dict, &new.dict, OWN)?;
        let pixels = native_pixels(self.new, new, budget).ok_or("a picture can't be read back")?;
        if (pixels.width, pixels.height) != replaced.size || pixels.digest() != replaced.digest {
            return Err("a picture isn't its source".into());
        }
        Ok(())
    }
}

fn kind(value: &Object) -> &'static str {
    match value {
        Object::Null => "nothing",
        Object::Bool(_) => "a yes or no",
        Object::Int(_) | Object::Real(_) => "a number",
        Object::String(_) => "a text",
        Object::Name(_) => "a name",
        Object::Array(_) => "a list",
        Object::Dict(_) => "a dictionary",
        Object::Stream(_) => "a stream",
        Object::Ref(_) => "a reference",
    }
}

/// The same data as stored, or once decoded: a writer may compress it again.
fn same_data(a: &Stream, b: &Stream) -> bool {
    a.raw[..] == b.raw[..] || matches!((a.decoded_strict(), b.decoded_strict()), (Ok(x), Ok(y)) if x == y)
}
