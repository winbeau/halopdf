//! Read-only structure inspection over the lazy COS reader: an object is read when a query needs
//! it and kept, shared with the reader, for the rest of the inspection.

use std::collections::{BTreeMap, HashSet};
use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
};

use halopdf_cos::{CosError, Document, ObjRef, XrefEntry};
pub(crate) use halopdf_cos::{Dict, Object, Stream};

/// An object's number and generation, as the inspector keys objects.
pub(crate) type ObjectId = ObjRef;

/// The accessors the inspector reads values with. A number read as an integer must be written as
/// one; a real is a number too. Each is `None` for a value of another type.
pub(crate) trait Value {
    fn as_reference(&self) -> Option<ObjectId>;
    fn as_i64(&self) -> Option<i64>;
    fn as_float(&self) -> Option<f32>;
    fn as_bool(&self) -> Option<bool>;
    fn as_stream(&self) -> Option<&Stream>;
    /// A string's bytes.
    fn as_str(&self) -> Option<&[u8]>;
}

impl Value for Object {
    fn as_reference(&self) -> Option<ObjectId> {
        match self {
            Object::Ref(r) => Some(*r),
            _ => None,
        }
    }
    fn as_i64(&self) -> Option<i64> {
        match self {
            Object::Int(i) => Some(*i),
            _ => None,
        }
    }
    fn as_float(&self) -> Option<f32> {
        match self {
            Object::Int(i) => Some(*i as f32),
            Object::Real(r) => Some(*r as f32),
            _ => None,
        }
    }
    fn as_bool(&self) -> Option<bool> {
        match self {
            Object::Bool(b) => Some(*b),
            _ => None,
        }
    }
    fn as_stream(&self) -> Option<&Stream> {
        match self {
            Object::Stream(s) => Some(s),
            _ => None,
        }
    }
    fn as_str(&self) -> Option<&[u8]> {
        match self {
            Object::String(s) => Some(&s.bytes),
            _ => None,
        }
    }
}

/// How many references in a row [`Structure::dereference`] follows before giving up.
const MAX_REFERENCE_HOPS: usize = 128;

pub(crate) trait Structure {
    fn trailer(&self) -> &Dict;
    /// The object `id`, or `None` when the file has no such object or it can't be read.
    fn get_object(&self, id: ObjectId) -> Option<&Object>;
    fn encrypted(&self) -> bool;
    /// `stream`'s data decoded, within `max` bytes.
    fn decoded(&self, stream: &Stream, max: usize) -> Result<Vec<u8>, String>;

    /// The object a chain of references ends at, with the number of the last one followed
    /// (`None` for a direct object). `None` for a broken reference or a chain that doesn't end.
    fn dereference<'a>(&'a self, mut object: &'a Object) -> Option<(Option<ObjectId>, &'a Object)> {
        let mut id = None;
        for _ in 0..MAX_REFERENCE_HOPS {
            match object {
                Object::Ref(r) => {
                    id = Some(*r);
                    object = self.get_object(*r)?;
                }
                _ => return Some((id, object)),
            }
        }
        None
    }

    /// The dictionary `id` is (a stream's dictionary isn't one here).
    fn get_dictionary(&self, id: ObjectId) -> Option<&Dict> {
        match self.dereference(self.get_object(id)?)?.1 {
            Object::Dict(d) => Some(d),
            _ => None,
        }
    }

    fn catalog(&self) -> Option<&Dict> {
        self.trailer().get(b"Root").and_then(Value::as_reference).and_then(|id| self.get_dictionary(id))
    }

    /// The page tree's pages in order. Bounded: `/Count` is not trusted (a hostile one once asked
    /// for a 48 GiB allocation), each node is visited once, and the tree is read 256 levels deep.
    fn page_ids(&self) -> Vec<ObjectId> {
        let mut pages = Vec::new();
        let Some(root) = self.catalog().and_then(|c| c.get(b"Pages")).and_then(Value::as_reference) else { return pages };
        let mut pending = vec![(root, 0usize)];
        let mut seen = HashSet::new();
        while let Some((id, depth)) = pending.pop() {
            if depth > 256 || !seen.insert(id) {
                continue;
            }
            let Some(dict) = self.get_dictionary(id) else { continue };
            match dict.name(b"Type") {
                Some(b"Page") => {
                    // Keep the effective u32 page-count bound without trusting /Count.
                    if u32::try_from(pages.len()).ok().and_then(|n| n.checked_add(1)).is_none() {
                        return pages;
                    }
                    pages.push(id);
                }
                Some(b"Pages") => {
                    if let Some(Object::Array(kids)) = dict.get(b"Kids").and_then(|o| self.dereference(o)).map(|(_, o)| o) {
                        pending.extend(kids.iter().rev().filter_map(Value::as_reference).map(|id| (id, depth + 1)));
                    }
                }
                _ => {}
            }
        }
        pages
    }

    /// A page's fonts by resource name: its direct resources first, then its indirect resources
    /// and those of its ancestors. `None` for a `/Parent` cycle, an inheritance chain over 100
    /// deep, or a page or ancestor that isn't a dictionary.
    fn get_page_fonts(&self, page: ObjectId) -> Option<BTreeMap<Vec<u8>, &Dict>> {
        let mut resources = Vec::new();
        let mut current = Some(page);
        let mut seen = HashSet::new();
        while let Some(id) = current {
            if !seen.insert(id) || seen.len() > 100 {
                return None;
            }
            let dict = self.get_dictionary(id)?;
            match dict.get(b"Resources") {
                Some(Object::Dict(dict)) if id == page => resources.push(dict),
                Some(Object::Ref(r)) => resources.extend(self.get_dictionary(*r)),
                _ => {}
            }
            current = dict.get(b"Parent").and_then(Value::as_reference);
        }
        let mut fonts = BTreeMap::new();
        for resources in resources {
            if let Some((_, Object::Dict(dict))) = resources.get(b"Font").and_then(|o| self.dereference(o)) {
                for (name, font) in dict.iter() {
                    if let Some((_, Object::Dict(font))) = self.dereference(font) {
                        fonts.entry(name.clone()).or_insert(font);
                    }
                }
            }
        }
        Some(fonts)
    }
}

/// Decompression bound for object and cross-reference streams while inspecting: a few hundred
/// bytes of nested FlateDecode can inflate to gigabytes, and real ones are far below this.
const STREAM_LIMIT: usize = 256 << 20;

/// What the objects one inspection keeps may hold, measured by [`held_bytes`]. Real documents
/// stay far below it (a 5,000-page document with ten annotations a page keeps about 30 MB);
/// a file built to make the inspection hold its objects many times over stops here, and the
/// objects past it read as missing.
pub(crate) const MAX_HELD_BYTES: usize = 512 << 20;

/// What one inspection may spend on objects that turn out unreadable. The reader looks for such an
/// object through the whole file, so a file of many would take time in the square of its size.
const MAX_FAILED_WORK: u64 = 16 << 30;

type Slot = (u32, OnceLock<Option<Arc<Object>>>);

pub(crate) struct LazyStructure {
    source: Document,
    trailer: Dict,
    // Sorted slots keep returned references stable, without allocating by the largest
    // input object number (which can be sparse or hostile). Only queried objects fill slots.
    objects: Vec<Slot>,
    /// Bytes the filled slots hold (see [`MAX_HELD_BYTES`]).
    held: AtomicUsize,
    /// Set once an object was refused because the held objects reached [`MAX_HELD_BYTES`].
    over: AtomicBool,
    /// Objects a query needed that the file has but that could not be read.
    unreadable: AtomicUsize,
    /// Object streams that could not be read: their other members are not tried, since each try
    /// would read the stream again.
    broken_streams: Mutex<HashSet<u32>>,
    /// The size of the file, and what unreadable objects may still cost ([`MAX_FAILED_WORK`]).
    file_len: u64,
    work: AtomicU64,
    /// What the filled slots may hold: [`MAX_HELD_BYTES`], less in tests.
    budget: usize,
}

impl LazyStructure {
    /// Open `bytes` for inspection. Damaged cross-reference data is rebuilt as the document model
    /// rebuilds it (`halopdf_cos::Document::repair_log`).
    pub(crate) fn new(bytes: Arc<Vec<u8>>, password: Option<&str>) -> Result<Self, String> {
        Self::within(bytes, password, MAX_HELD_BYTES)
    }

    /// [`LazyStructure::new`], keeping at most `budget` bytes of objects.
    pub(crate) fn within(bytes: Arc<Vec<u8>>, password: Option<&str>, budget: usize) -> Result<Self, String> {
        let file_len = bytes.len() as u64;
        let source = Document::open_with_stream_limit(bytes, password, STREAM_LIMIT).map_err(|e| e.to_string())?;
        let trailer = without_private_data(source.trailer());
        let objects = source.object_numbers().into_iter().map(|n| (n, OnceLock::new())).collect();
        let (held, over, unreadable) = (AtomicUsize::new(0), AtomicBool::new(false), AtomicUsize::new(0));
        let (broken_streams, work) = (Mutex::default(), AtomicU64::new(MAX_FAILED_WORK));
        Ok(Self { source, trailer, objects, held, over, unreadable, broken_streams, file_len, work, budget })
    }

    /// Whether objects were left unread because the inspection's objects reached
    /// [`MAX_HELD_BYTES`].
    pub(crate) fn over_budget(&self) -> bool {
        self.over.load(Ordering::Relaxed)
    }

    /// Whether the document holds its embedded files encrypted for want of the password they need
    /// (`/AuthEvent /EFOpen`, ISO 32000-2 §7.6.6).
    pub(crate) fn embedded_files_locked(&self) -> bool {
        self.source.embedded_files_locked()
    }

    /// Whether objects were left unread because looking for unreadable ones had cost
    /// [`MAX_FAILED_WORK`].
    pub(crate) fn out_of_work(&self) -> bool {
        self.work.load(Ordering::Relaxed) == 0
    }

    /// Let unreadable objects cost at most `work` from here on.
    #[cfg(test)]
    pub(crate) fn limit_work(&self, work: u64) {
        self.work.store(work, Ordering::Relaxed);
    }

    /// Count `num` as unreadable, and what finding that out cost.
    fn failed(&self, num: u32, error: &CosError) {
        self.unreadable.fetch_add(1, Ordering::Relaxed);
        let cost = match self.source.xref_entry(num) {
            Some(XrefEntry::InStream { stream, .. }) => {
                // The member itself is bad: its stream was read, and stays cached.
                if matches!(error, CosError::Syntax { .. }) || matches!(error, CosError::MissingObject(n) if *n == num) {
                    return;
                }
                if let Ok(mut broken) = self.broken_streams.lock() {
                    broken.insert(stream);
                }
                self.file_len.saturating_add(STREAM_LIMIT as u64)
            }
            _ => self.file_len,
        };
        let spend = |left: u64| Some(left.saturating_sub(cost));
        // The closure always returns a value, so the update cannot fail.
        let _ = self.work.try_update(Ordering::Relaxed, Ordering::Relaxed, spend);
    }

    /// Whether `num` is in an object stream already found unreadable.
    fn in_broken_stream(&self, num: u32) -> bool {
        self.broken_streams.lock().is_ok_and(|broken| {
            !broken.is_empty() && matches!(self.source.xref_entry(num), Some(XrefEntry::InStream { stream, .. }) if broken.contains(&stream))
        })
    }

    /// What the objects read so far keep, as [`MAX_HELD_BYTES`] counts it.
    #[cfg(test)]
    pub(crate) fn held(&self) -> usize {
        self.held.load(Ordering::Relaxed)
    }

    /// How many objects a query needed that could not be read.
    pub(crate) fn unreadable(&self) -> usize {
        self.unreadable.load(Ordering::Relaxed)
    }

    /// The object `num`, read and kept within the budget; `None` when it can't be read or
    /// doesn't fit what is left.
    fn load(&self, num: u32) -> Option<Arc<Object>> {
        // Past the budget nothing more is read: each read parses, and parsing is work too.
        if self.over_budget() || self.out_of_work() {
            return None;
        }
        if self.in_broken_stream(num) {
            self.unreadable.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        let object = match self.source.try_get(num) {
            Ok(object) => object,
            Err(error) => {
                self.failed(num, &error);
                return None;
            }
        };
        let object = if has_private_data(&object, 0) { Arc::new(strip_private_data(&object, 0)) } else { object };
        let size = held_bytes(&object, self.source.security().is_some(), 0);
        let fits =
            self.held.try_update(Ordering::Relaxed, Ordering::Relaxed, |held| held.checked_add(size).filter(|total| *total <= self.budget)).is_ok();
        if !fits {
            self.over.store(true, Ordering::Relaxed);
            return None;
        }
        Some(object)
    }
}

impl Structure for LazyStructure {
    fn trailer(&self) -> &Dict {
        &self.trailer
    }
    fn encrypted(&self) -> bool {
        self.source.security().is_some() || self.trailer.contains(b"Encrypt")
    }
    /// The object `id`, read from the lazy source once, then kept.
    fn get_object(&self, id: ObjectId) -> Option<&Object> {
        let slot = self.objects.binary_search_by_key(&id.num, |(n, _)| *n).ok().and_then(|i| self.objects.get(i))?;
        if self.source.generation(id.num) != id.generation {
            return None;
        }
        slot.1.get_or_init(|| self.load(id.num)).as_deref()
    }
    fn decoded(&self, stream: &Stream, max: usize) -> Result<Vec<u8>, String> {
        decoded(&self.source.with_direct_parms(stream), max)
    }
}

/// `stream`'s data, at most `max` bytes. Damaged data gives what decoded before the damage, as in
/// other viewers. When that is nothing, the damage is the answer: an attachment that can't be
/// decoded must not be saved as an empty file.
pub(crate) fn decoded(stream: &Stream, max: usize) -> Result<Vec<u8>, String> {
    let data = stream.decoded_within(max).map_err(|e| e.to_string())?;
    if data.is_empty() && !stream.raw.is_empty() {
        return stream.decoded_strict_within(max).map_err(|e| e.to_string());
    }
    Ok(data)
}

/// Nesting the walks below follow: past the parser's own limit, so every parsed object is
/// walked in full.
const MAX_DEPTH: usize = 256;

/// `/PieceInfo`: an application's private data about a page, form or document (ISO 32000-1
/// §14.5), left out of what inspection keeps. Nothing here reads it, and every object read is
/// kept for the inspection's lifetime: InDesign writes kilobytes of it into every page, and a
/// 1,412-page book held over a gigabyte of it (#5873). The file and the editing document are
/// untouched; this is the read-only view inspection walks.
const PRIVATE_DATA: &[u8] = b"PieceInfo";

/// Whether `object` has a [`PRIVATE_DATA`] entry at any depth.
fn has_private_data(object: &Object, depth: usize) -> bool {
    if depth > MAX_DEPTH {
        return false;
    }
    let dict = |d: &Dict| d.iter().any(|(k, v)| k.as_slice() == PRIVATE_DATA || has_private_data(v, depth + 1));
    match object {
        Object::Array(items) => items.iter().any(|o| has_private_data(o, depth + 1)),
        Object::Dict(d) => dict(d),
        Object::Stream(s) => dict(&s.dict),
        _ => false,
    }
}

/// `object` without its [`PRIVATE_DATA`] entries.
fn strip_private_data(object: &Object, depth: usize) -> Object {
    if depth > MAX_DEPTH {
        return Object::Null;
    }
    match object {
        Object::Array(items) => Object::Array(items.iter().map(|o| strip_private_data(o, depth + 1)).collect()),
        Object::Dict(d) => Object::Dict(strip_dict(d, depth)),
        Object::Stream(s) => Object::Stream(Stream { dict: strip_dict(&s.dict, depth), raw: s.raw.clone() }),
        other => other.clone(),
    }
}

fn strip_dict(dict: &Dict, depth: usize) -> Dict {
    dict.iter().filter(|(k, _)| k.as_slice() != PRIVATE_DATA).map(|(k, v)| (k.clone(), strip_private_data(v, depth + 1))).collect()
}

fn without_private_data(dict: &Dict) -> Dict {
    if dict.iter().any(|(k, v)| k.as_slice() == PRIVATE_DATA || has_private_data(v, 1)) { strip_dict(dict, 0) } else { dict.clone() }
}

/// What keeping `object` costs: an [`Object`] per value, a key and its slot per dictionary entry,
/// and string and name bytes. Stream data is a view into the file the document keeps anyway,
/// except in an encrypted file, where it was decrypted into a copy (`owned_streams`). The tree
/// counts, not only the bytes: InDesign's `/PieceInfo`, thousands of small numeric arrays, weighs
/// nothing by its bytes (#5873).
fn held_bytes(object: &Object, owned_streams: bool, depth: usize) -> usize {
    if depth > MAX_DEPTH {
        return usize::MAX;
    }
    let node = std::mem::size_of::<Object>();
    let entry = |key: &[u8]| key.len().saturating_add(std::mem::size_of::<(Vec<u8>, Object)>()).saturating_add(16);
    let dict =
        |d: &Dict, start: usize| d.iter().fold(start, |n, (k, v)| n.saturating_add(entry(k)).saturating_add(held_bytes(v, owned_streams, depth + 1)));
    match object {
        Object::String(s) => node.saturating_add(s.bytes.len()),
        Object::Name(n) => node.saturating_add(n.len()),
        Object::Array(items) => items.iter().fold(node, |n, o| n.saturating_add(held_bytes(o, owned_streams, depth + 1))),
        Object::Dict(d) => dict(d, node),
        Object::Stream(s) => dict(&s.dict, node.saturating_add(if owned_streams { s.raw.len() } else { 0 })),
        _ => node,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_pdf::{Builder, dict, id, ints, stream};

    /// A hostile page-tree /Count must not abort the process (fuzz finding: /Count 4294967295
    /// made a reader that pre-allocates by it ask for 48 GiB); the bounded walk counts the real
    /// pages instead. The file has no cross-reference table, so it is read as rebuilt.
    #[test]
    fn a_hostile_page_count_does_not_abort_inspection() {
        let pdf = b"%PDF-1.7
1 0 obj
<< /Type /Catalog /Pages 2 0 R >>
endobj
2 0 obj
<< /Type /Pages /Kids [3 0 R] /Count 4294967295 >>
endobj
3 0 obj
<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>
endobj
trailer
<< /Size 4 /Root 1 0 R >>
%%EOF";
        let doc = LazyStructure::new(Arc::new(pdf.to_vec()), None).unwrap();
        assert_eq!(doc.page_ids(), [id(3)], "the walk counts the one real page, not /Count");
    }

    fn nested_sparse_page_tree(repeated_and_cyclic: bool) -> Vec<u8> {
        let mut doc = Builder::new("1.7");
        doc.set(id(17), dict! { "Type" => "Catalog", "Pages" => id(5) });
        let kids = vec![Object::Ref(id(31)), Object::Ref(id(88))];
        doc.set(id(5), dict! { "Type" => "Pages", "Kids" => kids, "Count" => if repeated_and_cyclic { 5 } else { 3 } });
        let kids = if repeated_and_cyclic { [12, 5, 31, 42].as_slice() } else { [12, 42].as_slice() };
        let kids: Vec<Object> = kids.iter().map(|n| Object::Ref(id(*n))).collect();
        let count = if repeated_and_cyclic { 4 } else { 2 };
        doc.set(id(88), dict! { "Type" => "Pages", "Parent" => id(5), "Kids" => kids, "Count" => count });
        for (num, parent) in [(31, 5), (12, 88), (42, 88)] {
            doc.set(id(num), dict! { "Type" => "Page", "Parent" => id(parent) });
        }
        doc.trailer.set("Root", id(17));
        doc.build()
    }

    #[test]
    fn page_walk_keeps_nested_sparse_order_and_first_visit_semantics() {
        let doc = LazyStructure::new(Arc::new(nested_sparse_page_tree(true)), None).unwrap();
        assert_eq!(doc.page_ids(), [id(31), id(12), id(42)]);
    }

    #[test]
    fn lazy_walk_keeps_nested_sparse_order() {
        let doc = LazyStructure::new(Arc::new(nested_sparse_page_tree(false)), None).unwrap();
        assert_eq!(doc.page_ids(), [id(31), id(12), id(42)]);
    }

    /// A document with 300 objects the panels never read, compressed into object streams.
    fn compressed_with_unused_objects() -> Vec<u8> {
        let mut source = Builder::new("1.7");
        let catalog = source.add(dict! { "Type" => "Catalog", "Pages" => id(2) });
        source.add(dict! { "Type" => "Pages", "Kids" => vec![Object::Ref(id(3))], "Count" => 1 });
        source.add(dict! { "Type" => "Page", "Parent" => id(2), "MediaBox" => ints(&[0, 0, 100, 100]) });
        source.trailer.set("Root", catalog);
        let unused: Vec<Object> = (0..300).map(|i| Object::Ref(source.add(dict! { "Unused" => i }))).collect();
        // Keep these objects reachable when the full writer removes orphan objects, through a
        // catalog extension that the panel inspector has no reason to read.
        if let Some(Object::Dict(c)) = source.get_mut(catalog) {
            c.set("Uninspected", unused);
        }
        let cos = Document::open(Arc::new(source.build())).unwrap();
        halopdf_cos::write_full(&cos, &halopdf_cos::SaveOptions { object_streams: true, ..Default::default() }).unwrap()
    }

    #[test]
    fn inspection_loads_only_requested_objects_in_a_compressed_document() {
        let compressed = compressed_with_unused_objects();
        let view = LazyStructure::new(Arc::new(compressed), None).unwrap();
        assert_eq!(view.page_ids().len(), 1);
        assert_eq!(view.unreadable(), 0);
        assert!(
            view.objects.iter().filter(|(_, slot)| slot.get().is_some()).count() <= 3,
            "unused objects must not be materialized to inspect a page tree"
        );
        let unused = view.catalog().unwrap().get(b"Uninspected").unwrap().as_array().unwrap();
        let last = unused.last().unwrap().as_reference().unwrap();
        assert!(matches!(view.get_dictionary(last).unwrap().get(b"Unused"), Some(Object::Int(299))));
    }

    /// The objects one inspection keeps are bounded: past the budget an object reads as missing
    /// and the structure says so, instead of holding more.
    #[test]
    fn kept_objects_stop_at_the_budget() {
        let compressed = compressed_with_unused_objects();
        let all = LazyStructure::new(Arc::new(compressed.clone()), None).unwrap();
        let unused = all.catalog().unwrap().get(b"Uninspected").unwrap().as_array().unwrap();
        let refs: Vec<ObjectId> = unused.iter().filter_map(Value::as_reference).collect();
        assert!(refs.iter().all(|r| all.get_object(*r).is_some()));
        assert!(!all.over_budget());
        let held = all.held.load(Ordering::Relaxed);

        let view = LazyStructure::within(Arc::new(compressed), None, held / 2).unwrap();
        let read = refs.iter().filter(|r| view.get_object(**r).is_some()).count();
        assert!(read > 0 && read < refs.len(), "{read} of {} objects read", refs.len());
        assert!(view.over_budget());
        assert!(view.held.load(Ordering::Relaxed) <= held / 2);
        // A refused object stays refused: the inspection's view does not change under it.
        assert!(view.get_object(*refs.last().unwrap()).is_none());
    }

    /// Each unreadable object is looked for through the whole file, so only so many are: past the
    /// limit nothing more is read, and the inspection says so.
    #[test]
    fn unreadable_objects_stop_the_reading_once_they_cost_too_much() {
        let pdf = |bad: u32| {
            let mut pdf =
                b"%PDF-1.7\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Kids [] /Count 0 >> endobj\n".to_vec();
            for n in 3..3 + bad {
                pdf.extend_from_slice(format!("{n} 0 obj not an object endobj\n").as_bytes());
            }
            pdf.extend_from_slice(b"trailer << /Root 1 0 R >>\n%%EOF");
            pdf
        };
        let bytes = pdf(20);
        let len = bytes.len() as u64;
        let doc = LazyStructure::new(Arc::new(bytes), None).unwrap();
        doc.limit_work(5 * len);
        let missing = (3..23).filter(|n| doc.get_object(id(*n)).is_none()).count();
        assert_eq!((missing, doc.unreadable(), doc.out_of_work()), (20, 5, true));
        assert!(doc.get_object(id(1)).is_none(), "nothing more is read");
    }

    /// The members of an object stream that can't be read are all unreadable, for the cost of
    /// reading the stream once.
    #[test]
    fn a_broken_object_stream_is_tried_once() {
        let compressed = compressed_with_unused_objects();
        // The second object stream: the first has the catalog, without which nothing opens.
        let at = compressed.windows(12).enumerate().filter(|(_, w)| *w == b"/FlateDecode").nth(1).unwrap().0;
        let mut broken = compressed;
        broken[at..at + 12].copy_from_slice(b"/NoSuchCoder");
        let doc = LazyStructure::new(Arc::new(broken), None).unwrap();
        let members: Vec<u32> =
            doc.source.object_numbers().into_iter().filter(|n| matches!(doc.source.xref_entry(*n), Some(XrefEntry::InStream { .. }))).collect();
        let before = doc.work.load(Ordering::Relaxed);
        let lost = members.iter().filter(|n| doc.get_object(id(**n)).is_none()).count();
        assert!(lost > 1 && lost < members.len(), "{lost} of {} members", members.len());
        assert_eq!(doc.unreadable(), lost);
        assert_eq!(before - doc.work.load(Ordering::Relaxed), doc.file_len + STREAM_LIMIT as u64);
    }

    /// A reference with another generation than the object's is a missing object (ISO 32000-2
    /// §7.3.10), as the panels read it.
    #[test]
    fn a_reference_to_another_generation_is_missing() {
        let mut doc = Builder::new("1.7");
        doc.set(id(1), dict! { "Type" => "Catalog", "Pages" => id(2) });
        doc.set(id(2), dict! { "Type" => "Pages", "Kids" => vec![Object::Ref(id(3))], "Count" => 1 });
        doc.set(id(3), dict! { "Type" => "Page", "Parent" => id(2) });
        doc.trailer.set("Root", id(1));
        let doc = LazyStructure::new(Arc::new(doc.build()), None).unwrap();
        assert!(doc.get_object(id(3)).is_some());
        assert!(doc.get_object(ObjRef::new(3, 1)).is_none());
        assert!(doc.get_object(id(99)).is_none());
    }

    /// `/PieceInfo` is left out of what inspection keeps, at any depth and in a stream's
    /// dictionary, while the rest of the object is read as it is (#5873).
    #[test]
    fn private_application_data_is_not_kept() {
        let mut doc = Builder::new("1.7");
        let piece = dict! { "InDesign" => dict! { "Private" => ints(&[1, 2, 3]) } };
        doc.set(id(1), dict! { "Type" => "Catalog", "Pages" => id(2), "PieceInfo" => piece.clone() });
        doc.set(id(2), dict! { "Type" => "Pages", "Kids" => vec![Object::Ref(id(3))], "Count" => 1 });
        let nested = dict! { "Form" => dict! { "PieceInfo" => piece.clone(), "Kept" => 1 } };
        doc.set(id(3), dict! { "Type" => "Page", "Parent" => id(2), "PieceInfo" => piece.clone(), "Nested" => nested });
        doc.set(id(4), stream(dict! { "PieceInfo" => piece }, b"data".to_vec()));
        doc.trailer.set("Root", id(1));
        let doc = LazyStructure::new(Arc::new(doc.build()), None).unwrap();
        assert!(!doc.catalog().unwrap().contains(b"PieceInfo"));
        let page = doc.get_dictionary(id(3)).unwrap();
        assert!(!page.contains(b"PieceInfo"));
        let form = page.get(b"Nested").and_then(Object::as_dict).and_then(|d| d.get(b"Form")).and_then(Object::as_dict).unwrap();
        assert!(!form.contains(b"PieceInfo"));
        assert_eq!(form.get(b"Kept"), Some(&Object::Int(1)));
        let Some(Object::Stream(s)) = doc.get_object(id(4)) else { panic!("the stream reads") };
        assert!(!s.dict.contains(b"PieceInfo"));
        assert_eq!(&s.raw[..], b"data");
    }
}
