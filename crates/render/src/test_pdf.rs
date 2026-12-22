//! Test scaffolding: PDF files built from COS objects, numbered as a test asks and written with a
//! classic cross-reference table by the document model's own serializer.

use std::collections::BTreeMap;

use halopdf_cos::{Dict, ObjRef, Object, PdfString, Stream};

/// A PDF file being built. Objects are numbered from 1 in the order they are added or reserved.
pub(crate) struct Builder {
    version: String,
    objects: BTreeMap<u32, Object>,
    last: u32,
    pub(crate) trailer: Dict,
}

impl Builder {
    pub(crate) fn new(version: &str) -> Self {
        Self { version: version.to_owned(), objects: BTreeMap::new(), last: 0, trailer: Dict::new() }
    }

    /// A number for an object set later with [`Builder::set`].
    pub(crate) fn new_id(&mut self) -> ObjRef {
        self.last += 1;
        ObjRef::new(self.last, 0)
    }

    pub(crate) fn add(&mut self, object: impl Into<Object>) -> ObjRef {
        let id = self.new_id();
        self.objects.insert(id.num, object.into());
        id
    }

    /// Put `object` at `id`, a number reserved or added before, or any other.
    pub(crate) fn set(&mut self, id: ObjRef, object: impl Into<Object>) {
        self.last = self.last.max(id.num);
        self.objects.insert(id.num, object.into());
    }

    pub(crate) fn get_mut(&mut self, id: ObjRef) -> Option<&mut Object> {
        self.objects.get_mut(&id.num)
    }

    /// The file: every object, a classic table with the numbers not set as free, and the trailer
    /// with `/Size`.
    pub(crate) fn build(&self) -> Vec<u8> {
        let mut out = format!("%PDF-{}\n", self.version).into_bytes();
        let mut offsets = BTreeMap::new();
        for (num, object) in &self.objects {
            offsets.insert(*num, out.len());
            out.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
            halopdf_cos::serialize(object, &mut out);
            out.extend_from_slice(b"\nendobj\n");
        }
        let size = self.objects.keys().next_back().map_or(1, |n| n + 1);
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
        for num in 1..size {
            match offsets.get(&num) {
                Some(offset) => out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes()),
                None => out.extend_from_slice(b"0000000000 00000 f \n"),
            }
        }
        let mut trailer = self.trailer.clone();
        trailer.set("Size", i64::from(size));
        out.extend_from_slice(b"trailer\n");
        halopdf_cos::serialize(&Object::Dict(trailer), &mut out);
        out.extend_from_slice(format!("\nstartxref\n{xref}\n%%EOF\n").as_bytes());
        out
    }
}

/// A value of a [`dict!`] entry or a [`Builder`] object, where a `&str` is a name.
pub(crate) trait IntoObject {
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

into_object!(i64, i32, f64, bool, ObjRef, Dict, Vec<Object>, PdfString, Stream, Object);

impl IntoObject for &str {
    fn into_object(self) -> Object {
        Object::name(self)
    }
}

/// A dictionary: `dict! { "Type" => "Page", "Count" => 1 }`.
macro_rules! dict {
    ($($key:expr => $value:expr),* $(,)?) => {{
        let d = halopdf_cos::Dict::new();
        $(let d = {
            let mut d = d;
            d.set($key, $crate::test_pdf::IntoObject::into_object($value));
            d
        };)*
        d
    }};
}
pub(crate) use dict;

/// A literal string.
pub(crate) fn string(text: impl Into<Vec<u8>>) -> Object {
    Object::String(PdfString::literal(text))
}

/// A string written in hexadecimal.
pub(crate) fn hex(bytes: impl Into<Vec<u8>>) -> Object {
    Object::String(PdfString { bytes: bytes.into(), hex: true })
}

/// A stream of `data` as stored, its `/Length` written by the serializer.
pub(crate) fn stream(dict: Dict, data: impl Into<Vec<u8>>) -> Stream {
    Stream::from_raw(dict, data.into())
}

/// An array of integers.
pub(crate) fn ints(values: &[i64]) -> Object {
    Object::Array(values.iter().map(|v| Object::Int(*v)).collect())
}

/// A file's objects read as built, without writing them: for tests of what the inspector makes of
/// objects a file can't hold as they stand, and of objects alone.
impl crate::structure::Structure for Builder {
    fn trailer(&self) -> &Dict {
        &self.trailer
    }
    fn get_object(&self, id: ObjRef) -> Option<&Object> {
        self.objects.get(&id.num).filter(|_| id.generation == 0)
    }
    fn encrypted(&self) -> bool {
        false
    }
    fn decoded(&self, stream: &Stream, max: usize) -> Result<Vec<u8>, String> {
        stream.decoded_within(max).map_err(|e| e.to_string())
    }
}

/// A reference to object `num`, generation 0.
pub(crate) fn id(num: u32) -> ObjRef {
    ObjRef::new(num, 0)
}

/// Open `pdf` as inspection does.
pub(crate) fn open(pdf: impl AsRef<[u8]>) -> crate::structure::LazyStructure {
    match crate::structure::LazyStructure::new(std::sync::Arc::new(pdf.as_ref().to_vec()), None) {
        Ok(doc) => doc,
        Err(e) => panic!("the test file opens: {e}"),
    }
}
