//! The source pictures of a presentation put back into the PDF PowerPoint made of it, at their full
//! size, and its pages cut to the exact size of a slide. The result is only given out once it has
//! been read again and compared with PowerPoint's own ([`super::check`]).
//!
//! Adapted from `restore_and_verify` of PPTX Precise for Mac 1.2.0, Copyright (c) 2026 Wenbiao Zhao,
//! MIT (licenses/pptx-precise-mac/LICENSE).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use halopdf_content::{Matrix, ops};
use halopdf_cos::{DecodeBudget, Dict, Document, ImageBudget, ObjRef, Object, SaveOptions, Stream, serialize, write_full};
use halopdf_model::Page;
use sha2::{Digest, Sha256};

use super::check::{Replaced, check};
use super::package::{Deck, Package, file_name};
use super::pictures::{Stored, native_pixels, picture_in_place, same_picture};
use super::{KeptPicture, PictureMode, Pictures, WhyKept};

/// Forms nested deeper than this aren't followed.
const MAX_FORM_DEPTH: usize = 12;
/// How far PowerPoint may round a page side, in points.
const ROUNDING: f64 = 1.0;
/// Below this difference PowerPoint left the numbers of the colours alone.
const SAME_NUMBERS: f64 = 4.0;

#[derive(Debug, PartialEq)]
pub(super) struct Restored {
    pub pdf: Vec<u8>,
    pub pictures: Pictures,
    /// How each picture put back is stored, for tests and the example.
    pub stored: Vec<Stored>,
}

/// A picture of the PDF and where it is drawn.
#[derive(Default)]
struct Drawn {
    /// The slides it is on.
    slides: BTreeSet<usize>,
    /// Upright, directly on a page: left, top, width and height in points, by slide.
    places: Vec<(usize, [f64; 4])>,
}

/// Put the pictures of the presentation `pptx` back into `native`, the PDF PowerPoint made of it.
/// `Err` says why the PDF was left as it is: it is good as PowerPoint made it.
pub(super) fn restore(pptx: &[u8], native: &Arc<Vec<u8>>, mode: PictureMode, stop: &dyn Fn() -> bool) -> Result<Restored, String> {
    let mut package = Package::open(pptx)?;
    let deck = package.deck(stop)?;
    let original = Document::open(native.clone()).map_err(|e| e.to_string())?;
    if original.security().is_some() {
        return Err("the PDF is encrypted".into());
    }
    let pages = halopdf_model::pages(&original);
    let slide_of = slides_of_pages(&deck, pages.len())?;
    let boxes = pages
        .iter()
        .map(|p| exact_box(&original, p, deck.size))
        .collect::<Option<Vec<_>>>()
        .ok_or("the PDF's pages aren't the size of the slides")?;

    let mut doc = original.clone();
    let drawn = pictures_of(&original, &pages, &slide_of);
    let mut budget = ImageBudget::new(&original);
    let mut replaced = HashMap::new();
    let mut stored = Vec::new();
    let mut restored = HashSet::new();
    let mut smaller = HashSet::new();
    for (&reference, uses) in &drawn {
        if stop() {
            return Err("stopped".into());
        }
        let object = original.get(reference);
        let Object::Stream(stream) = &*object else { continue };
        let Some(pixels) = native_pixels(&original, stream, &mut budget) else { continue };
        let Some((key, difference)) = source_of(&pixels.thumbnail(None), uses, &deck) else { continue };
        let Some(picture) = deck.pictures.get(key) else { continue };
        if picture.size.0 < pixels.width || picture.size.1 < pixels.height {
            smaller.insert(key);
            continue;
        }
        let Ok(source) = package.picture(&picture.part) else { continue };
        let Some(new) = source.replacement(&original, stream, mode, difference < SAME_NUMBERS) else { continue };
        let mut stream = new.stream;
        if let Some(profile) = &new.profile {
            let mut dict = Dict::new();
            dict.set(b"N".to_vec(), Object::Int(if profile.get(16..20) == Some(b"GRAY") { 1 } else { 3 }));
            let profile = doc.add(Object::Stream(Stream::flate(dict, profile)));
            stream.dict.set(b"ColorSpace".to_vec(), Object::Array(vec![Object::name("ICCBased"), Object::Ref(profile)]));
        }
        doc.set(reference, Object::Stream(stream));
        replaced.insert(reference, Replaced { digest: new.digest, size: picture.size });
        restored.insert(key);
        stored.push(new.stored);
    }

    for (page, (old, exact)) in pages.iter().zip(&boxes) {
        let numbers = |b: &[f64; 4]| Object::Array(b.iter().map(|v| Object::Real(*v)).collect());
        let crop_follows = page.dict.get(b"CropBox").and_then(|c| rectangle(&original, c)).is_none_or(|c| c == *old);
        doc.update_dict(page.obj, |d| {
            d.set(b"MediaBox".to_vec(), numbers(exact));
            if crop_follows && page.dict.contains(b"CropBox") {
                d.set(b"CropBox".to_vec(), numbers(exact));
            }
        })
        .map_err(|e| e.to_string())?;
    }
    merge_same_streams(&mut doc);
    // Only what the pages use is written: the old pictures go.
    let pdf = Arc::new(write_full(&doc, &SaveOptions::default()).map_err(|e| e.to_string())?);
    if stop() {
        return Err("stopped".into());
    }
    let sizes: Vec<[f64; 4]> = boxes.iter().map(|(_, exact)| *exact).collect();
    check(&original, &pdf, &replaced, &sizes)?;

    let kept = kept_pictures(deck, &restored, &smaller);
    let pictures = Pictures { restored: restored.len(), kept, unchecked: None };
    Ok(Restored { pdf: Arc::unwrap_or_clone(pdf), pictures, stored })
}

/// The slide each page shows: PowerPoint may leave hidden slides out.
fn slides_of_pages(deck: &Deck, pages: usize) -> Result<Vec<usize>, String> {
    let shown: Vec<usize> = deck.slides.iter().enumerate().filter(|(_, s)| !s.hidden).map(|(i, _)| i).collect();
    if pages == deck.slides.len() {
        Ok((0..pages).collect())
    } else if pages == shown.len() {
        Ok(shown)
    } else {
        Err(format!("the PDF has {pages} pages and the presentation {} slides", deck.slides.len()))
    }
}

fn rectangle(doc: &Document, value: &Object) -> Option<[f64; 4]> {
    let value = doc.resolve(value);
    let sides: Vec<f64> = value.as_array()?.iter().map(|v| doc.resolve(v).as_f64()).collect::<Option<_>>()?;
    let sides: [f64; 4] = sides.try_into().ok()?;
    (sides.iter().all(|v| v.is_finite()) && sides[0] < sides[2] && sides[1] < sides[3]).then_some(sides)
}

/// A page's box as PowerPoint wrote it, in whole points, and the exact one of a slide: PowerPoint
/// draws from the top left corner, so that one stays. `None` when they differ by more than rounding.
fn exact_box(doc: &Document, page: &Page, (width, height): (f64, f64)) -> Option<([f64; 4], [f64; 4])> {
    let old = rectangle(doc, page.dict.get(b"MediaBox")?)?;
    let turned = page.dict.get(b"Rotate").and_then(|r| doc.resolve(r).as_int()).is_some_and(|r| r != 0);
    let near = |a: f64, b: f64| (a - b).abs() <= ROUNDING;
    (!turned && near(old[2] - old[0], width) && near(old[3] - old[1], height)).then(|| (old, [old[0], old[3] - height, old[0] + width, old[3]]))
}

/// Every picture the pages draw, in forms too. What a page's resources merely list doesn't count:
/// some writers give all pages one list.
fn pictures_of(doc: &Document, pages: &[Page], slide_of: &[usize]) -> BTreeMap<ObjRef, Drawn> {
    let mut found = BTreeMap::new();
    for (page, &slide) in pages.iter().zip(slide_of) {
        let resources = page.dict.get(b"Resources").and_then(|r| doc.dict(r)).unwrap_or_default();
        let corner = page.dict.get(b"MediaBox").and_then(|b| rectangle(doc, b)).map(|[left, _, _, top]| (left, top));
        let mut budget = DecodeBudget::page();
        let pieces = page.dict.get(b"Contents").map(|c| budget.decode_contents(doc, c)).unwrap_or_default();
        // A page that can't be read whole says nothing certain about its pictures.
        let Ok(pieces) = pieces.into_iter().collect::<Result<Vec<_>, _>>() else { continue };
        let mut walk = PageWalk { doc, slide, corner, resources: &resources, budget, found: &mut found };
        walk.read(&pieces.join(&b'\n'), &resources, 0);
    }
    found
}

/// A page's drawing commands being followed.
struct PageWalk<'a> {
    doc: &'a Document,
    slide: usize,
    /// The page's left edge and its top.
    corner: Option<(f64, f64)>,
    /// The page's.
    resources: &'a Dict,
    budget: DecodeBudget,
    found: &'a mut BTreeMap<ObjRef, Drawn>,
}

impl PageWalk<'_> {
    /// Follows `commands`, those of the page (`depth` 0) or of a form in it.
    fn read(&mut self, commands: &[u8], resources: &Dict, depth: usize) {
        let Some(objects) = resources.get(b"XObject").and_then(|x| self.doc.dict(x)) else { return };
        let (mut matrix, mut stack) = (Matrix::IDENTITY, Vec::new());
        for op in ops(commands) {
            if op.is("q") {
                stack.push(matrix);
            } else if op.is("Q") {
                matrix = stack.pop().unwrap_or(matrix);
            } else if op.is("cm") {
                if let Some(m) = Matrix::from_operands(&op.operands) {
                    matrix = m.then(&matrix);
                }
            } else if op.is("Do")
                && let Some(reference) = op.name(0).and_then(|n| objects.reference(n))
            {
                // A place inside a form isn't guessed at.
                self.object(reference, (depth == 0).then_some(matrix), resources, depth);
            }
        }
    }

    fn object(&mut self, reference: ObjRef, matrix: Option<Matrix>, resources: &Dict, depth: usize) {
        let object = self.doc.get(reference);
        let Object::Stream(s) = &*object else { return };
        match s.dict.name(b"Subtype") {
            Some(b"Image") => {
                let drawn = self.found.entry(reference).or_default();
                drawn.slides.insert(self.slide);
                if let (Some(Matrix([a, b, c, d, e, f])), Some((left, top))) = (matrix, self.corner)
                    && b.abs() < 1e-8
                    && c.abs() < 1e-8
                    && a > 0.0
                    && d > 0.0
                {
                    drawn.places.push((self.slide, [e - left, top - f - d, a, d]));
                }
            }
            Some(b"Form") if depth < MAX_FORM_DEPTH && self.budget.first_visit(reference) && self.budget.enter_form() => {
                let Ok(commands) = self.budget.decode(s) else { return };
                let own = s.dict.get(b"Resources").and_then(|r| self.doc.dict(r));
                let own = own.or_else(|| halopdf_model::resources::lent(self.doc, resources, self.resources));
                self.read(&commands, own.as_ref().unwrap_or(resources), depth + 1);
            }
            _ => {}
        }
    }
}

/// Which picture of the presentation is drawn as `picture`: by its looks, or else by its place and
/// its looks. It must be on every slide the PDF shows it on.
fn source_of(picture: &super::pictures::Thumbnail, drawn: &Drawn, deck: &Deck) -> Option<(usize, f64)> {
    let here = |u: &&super::package::Use| drawn.slides.contains(&u.slide);
    let mut candidates = Vec::new();
    let mut places = Vec::new();
    for (key, source) in deck.pictures.iter().enumerate() {
        let uses: Vec<_> = source.uses.iter().filter(here).collect();
        if uses.is_empty() {
            continue;
        }
        // A recoloured copy looks almost like the plain one: by looks alone they can't be told apart.
        let plain = !uses.iter().any(|u| u.altered);
        candidates.push((plain.then_some(key), &source.thumbnail));
        candidates.extend(uses.iter().filter_map(|u| u.cropped.as_ref()).map(|t| (None, t)));
        places.extend(uses.iter().filter_map(|u| u.place.map(|place| (key, u.slide, place, &source.thumbnail))));
    }
    let on_every_slide = |key: usize| {
        let uses = deck.pictures.get(key).map(|p| &p.uses);
        drawn.slides.iter().all(|s| uses.is_some_and(|u| u.iter().any(|u| u.slide == *s)))
    };
    let by_looks = same_picture(picture, candidates.into_iter());
    let by_place = || {
        let mut key = None;
        for &slide in &drawn.slides {
            let boxes: Vec<[f64; 4]> = drawn.places.iter().filter(|(s, _)| *s == slide).map(|(_, b)| *b).collect();
            let sources: Vec<_> = places.iter().filter(|(_, s, ..)| *s == slide).map(|(k, _, place, t)| (*k, *place, *t)).collect();
            let found = picture_in_place(picture, &boxes, &sources)?;
            if key.is_some_and(|(k, _)| k != found.0) {
                return None;
            }
            key = Some(found);
        }
        key
    };
    by_looks.or_else(by_place).filter(|(key, _)| on_every_slide(*key))
}

/// The pictures that keep PowerPoint's version, and why.
fn kept_pictures(deck: Deck, restored: &HashSet<usize>, smaller: &HashSet<usize>) -> Vec<KeptPicture> {
    let mut kept = deck.kept;
    for (key, picture) in deck.pictures.iter().enumerate().filter(|(key, _)| !restored.contains(key)) {
        let why = if smaller.contains(&key) {
            WhyKept::Smaller
        } else if picture.uses.iter().all(|u| u.cropped.is_some()) {
            WhyKept::Cropped
        } else if picture.uses.iter().all(|u| u.altered || u.cropped.is_some()) {
            WhyKept::Effects
        } else {
            WhyKept::NotFound
        };
        let slide = picture.uses.first().map_or(1, |u| u.slide + 1);
        kept.push(KeptPicture { slide, name: file_name(&picture.part).to_owned(), why });
    }
    kept.sort_by_key(|k| k.slide);
    kept
}

/// Has every use of a stream that is stored several times (a picture on several slides, a font)
/// share one copy. Streams that differ only in which copy of another they name are found in the next
/// round.
fn merge_same_streams(doc: &mut Document) {
    for _ in 0..4 {
        let mut first: HashMap<[u8; 32], ObjRef> = HashMap::new();
        let mut same: HashMap<ObjRef, ObjRef> = HashMap::new();
        for (reference, object) in doc.scan_objects() {
            let Object::Stream(s) = &*object else { continue };
            let mut dict = s.dict.clone();
            dict.remove(b"Length");
            let mut written = Vec::new();
            serialize(&Object::Dict(dict), &mut written);
            let mut hash = Sha256::new();
            hash.update(u64::try_from(written.len()).unwrap_or(u64::MAX).to_le_bytes());
            hash.update(&written);
            hash.update(&s.raw[..]);
            let kept = *first.entry(hash.finalize().into()).or_insert(reference);
            if kept != reference {
                same.insert(reference, kept);
            }
        }
        if same.is_empty() {
            return;
        }
        let changed: Vec<(ObjRef, Object)> = doc
            .scan_objects()
            .filter(|(reference, _)| !same.contains_key(reference))
            .filter_map(|(reference, object)| {
                let mut object = (*object).clone();
                point_at(&mut object, &same).then_some((reference, object))
            })
            .collect();
        for (reference, object) in changed {
            doc.set(reference, object);
        }
        for reference in same.into_keys() {
            doc.free(reference);
        }
    }
}

/// Rewrites the references in `object` that `same` has another object for; whether it had any.
fn point_at(object: &mut Object, same: &HashMap<ObjRef, ObjRef>) -> bool {
    let in_dict = |dict: &mut Dict| {
        let keys: Vec<_> = dict.iter().map(|(k, _)| k.clone()).collect();
        keys.iter().fold(false, |changed, key| dict.get_mut(key).is_some_and(|v| point_at(v, same)) | changed)
    };
    match object {
        Object::Ref(r) => same.get(r).map(|kept| *r = *kept).is_some(),
        Object::Array(list) => list.iter_mut().fold(false, |changed, v| point_at(v, same) | changed),
        Object::Dict(dict) => in_dict(dict),
        Object::Stream(s) => in_dict(&mut s.dict),
        _ => false,
    }
}
