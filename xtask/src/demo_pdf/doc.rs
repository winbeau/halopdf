//! The document the post-processor edits: every object of Chrome's file, read through the
//! document model (`halopdf-cos`) and held in memory to be changed in place, then written back
//! through the model's writer.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, anyhow, bail};
pub use halopdf_cos::{Dict as Dictionary, ObjRef as ObjectId, Object, PdfString, Stream};

/// Reference hops followed before a chain is taken as a cycle.
const MAX_HOPS: usize = 32;

pub struct Document {
    pub version: String,
    pub objects: BTreeMap<ObjectId, Object>,
    pub trailer: Dictionary,
    max_id: u32,
}

impl Document {
    /// Read every object of the file at `path`. The object and cross-reference streams that held
    /// them are left out: the writer makes its own.
    pub fn load(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)?;
        let source = halopdf_cos::Document::open(Arc::new(bytes)).map_err(|e| anyhow!("{e}"))?;
        let mut objects = BTreeMap::new();
        for num in source.object_numbers() {
            let object = source.try_get(num).map_err(|e| anyhow!("object {num}: {e}"))?;
            if let Object::Stream(s) = &*object
                && matches!(s.dict.name(b"Type"), Some(b"ObjStm" | b"XRef"))
            {
                continue;
            }
            objects.insert(ObjectId::new(num, source.generation(num)), (*object).clone());
        }
        let max_id = objects.keys().next_back().map_or(0, |id| id.num);
        let mut trailer = source.trailer().clone();
        for key in [&b"Size"[..], b"Prev", b"XRefStm", b"Type", b"W", b"Index", b"Length", b"Filter", b"DecodeParms"] {
            trailer.remove(key);
        }
        Ok(Self { version: source.version().to_owned(), objects, trailer, max_id })
    }

    /// A number for an object added later with `objects.insert`.
    pub fn new_object_id(&mut self) -> ObjectId {
        self.max_id += 1;
        ObjectId::new(self.max_id, 0)
    }

    pub fn add_object(&mut self, object: impl Into<Object>) -> ObjectId {
        let id = self.new_object_id();
        self.objects.insert(id, object.into());
        id
    }

    /// The object `id`, through any references it holds.
    pub fn get_object(&self, id: ObjectId) -> Result<&Object> {
        let object = self.objects.get(&id).with_context(|| format!("object {} {} is missing", id.num, id.generation))?;
        Ok(self.dereference(object)?.1)
    }

    pub fn get_dictionary(&self, id: ObjectId) -> Result<&Dictionary> {
        self.get_object(id)?.as_dict().with_context(|| format!("object {} {} is not a dictionary", id.num, id.generation))
    }

    pub fn get_dictionary_mut(&mut self, id: ObjectId) -> Result<&mut Dictionary> {
        match self.objects.get_mut(&id) {
            Some(Object::Dict(d)) => Ok(d),
            Some(Object::Stream(s)) => Ok(&mut s.dict),
            _ => bail!("object {} {} is not a dictionary", id.num, id.generation),
        }
    }

    fn root(&self) -> Result<ObjectId> {
        self.trailer.reference(b"Root").context("the trailer has no /Root")
    }

    pub fn catalog(&self) -> Result<&Dictionary> {
        self.get_dictionary(self.root()?)
    }

    pub fn catalog_mut(&mut self) -> Result<&mut Dictionary> {
        let root = self.root()?;
        self.get_dictionary_mut(root)
    }

    /// `object`, and the reference it was reached through, after following references.
    pub fn dereference<'a>(&'a self, mut object: &'a Object) -> Result<(Option<ObjectId>, &'a Object)> {
        let mut id = None;
        for _ in 0..MAX_HOPS {
            let Object::Ref(r) = object else { return Ok((id, object)) };
            id = Some(*r);
            object = self.objects.get(r).with_context(|| format!("object {} {} is missing", r.num, r.generation))?;
        }
        bail!("a reference chain is too long or cyclic")
    }

    /// `dict[key]`, after following references.
    pub fn get_deref<'a>(&'a self, dict: &'a Dictionary, key: &[u8]) -> Result<&'a Object> {
        let object = dict.get(key).with_context(|| format!("no /{}", String::from_utf8_lossy(key)))?;
        Ok(self.dereference(object)?.1)
    }

    /// The pages, numbered from 1, in page-tree order.
    pub fn get_pages(&self) -> BTreeMap<u32, ObjectId> {
        let mut pages = BTreeMap::new();
        let Some(root) = self.catalog().ok().and_then(|c| c.reference(b"Pages")) else { return pages };
        let mut todo = vec![root];
        let mut seen = std::collections::HashSet::new();
        while let Some(id) = todo.pop() {
            if !seen.insert(id) {
                continue;
            }
            let Ok(node) = self.get_dictionary(id) else { continue };
            match node.get(b"Kids").map(|k| self.dereference(k).map(|(_, k)| k)) {
                Some(Ok(Object::Array(kids))) => todo.extend(kids.iter().rev().filter_map(Object::as_ref)),
                _ if node.name(b"Type") != Some(&b"Pages"[..]) => {
                    pages.insert(u32::try_from(pages.len() + 1).unwrap_or(u32::MAX), id);
                }
                _ => {}
            }
        }
        pages
    }

    /// Compress every stream without a filter with Flate, but the XMP metadata, which readers
    /// may look for uncompressed (ISO 32000-2 §14.3.2).
    pub fn compress(&mut self) {
        for object in self.objects.values_mut() {
            if let Object::Stream(s) = object
                && !s.dict.contains(b"Filter")
                && s.dict.name(b"Type") != Some(&b"Metadata"[..])
            {
                *s = Stream::flate(s.dict.clone(), &s.raw);
            }
        }
    }

    /// Write the document to `path` with a classic cross-reference table.
    pub fn save(&self, path: &Path) -> Result<()> {
        let mut doc = halopdf_cos::Document::new_empty();
        doc.set_version(self.version.clone());
        for (id, object) in &self.objects {
            doc.set(*id, object.clone());
        }
        *doc.trailer_mut() = self.trailer.clone();
        let bytes =
            halopdf_cos::write_full(&doc, &halopdf_cos::SaveOptions { object_streams: false, ..Default::default() }).map_err(|e| anyhow!("{e}"))?;
        std::fs::write(path, bytes)?;
        Ok(())
    }
}

/// A dictionary value as `dictionary!` takes it: a `&str` is a name, a number an integer or real.
pub trait IntoObject {
    fn into_object(self) -> Object;
}

macro_rules! into_object {
    ($($t:ty),*) => {
        $(impl IntoObject for $t {
            fn into_object(self) -> Object {
                Object::from(self)
            }
        })*
    };
}

into_object!(i64, i32, f64, bool, ObjectId, Dictionary, Vec<Object>, PdfString, Stream, Object);

impl IntoObject for f32 {
    fn into_object(self) -> Object {
        real(self)
    }
}

impl IntoObject for &str {
    fn into_object(self) -> Object {
        Object::name(self)
    }
}

/// A dictionary: `dictionary! { "Type" => "Page", "Count" => 1 }`.
macro_rules! dictionary {
    ($($key:expr => $value:expr),* $(,)?) => {{
        let d = $crate::demo_pdf::doc::Dictionary::new();
        $(let d = {
            let mut d = d;
            d.set($key, $crate::demo_pdf::doc::IntoObject::into_object($value));
            d
        };)*
        d
    }};
}
pub(crate) use dictionary;

/// A literal string.
pub fn lit(text: impl Into<Vec<u8>>) -> Object {
    Object::String(PdfString::literal(text))
}

/// A real number.
pub fn real(v: f32) -> Object {
    Object::Real(f64::from(v))
}

/// The bytes of a string object.
pub fn bytes_of(object: &Object) -> Option<&[u8]> {
    object.as_string().map(|s| s.bytes.as_slice())
}
