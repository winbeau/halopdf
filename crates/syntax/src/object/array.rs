//! Arrays.

use crate::object::macros::object;
use crate::object::r#ref::MaybeRef;
use crate::object::{FromBytes, Null, Object, ObjectLike};
use crate::reader::Reader;
use crate::reader::{Readable, ReaderContext, ReaderExt, Skippable};
use alloc::vec::Vec;
use core::fmt::{Debug, Formatter};
use core::marker::PhantomData;
use smallvec::SmallVec;

/// An array of PDF objects.
#[derive(Clone)]
pub struct Array<'a> {
    data: &'a [u8],
    ctx: ReaderContext<'a>,
}

// Note that this is not structural equality, i.e. two arrays with the same
// items are still considered different if they have different whitespaces.
impl PartialEq for Array<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.data == other.data
    }
}

impl<'a> Array<'a> {
    /// Returns an iterator over the objects of the array.
    pub fn raw_iter(&self) -> ArrayIter<'a> {
        ArrayIter::new(self.data, &self.ctx)
    }

    /// Returns an iterator over the resolved objects of the array.
    pub fn iter<T>(&self) -> ResolvedArrayIter<'a, T>
    where
        T: ObjectLike<'a>,
    {
        ResolvedArrayIter::new(self.data, &self.ctx)
    }

    /// Return a flex iterator over the items in the array.
    pub fn flex_iter(&self) -> FlexArrayIter<'a> {
        FlexArrayIter::new(self.data, &self.ctx)
    }

    /// Return the raw data of the array.
    pub fn data(&self) -> &'a [u8] {
        self.data
    }
}

impl Debug for Array<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        let mut debug_list = f.debug_list();

        self.raw_iter().for_each(|i| {
            debug_list.entry(&i);
        });

        debug_list.finish()
    }
}

object!(Array<'a>, Array);

impl Skippable for Array<'_> {
    fn skip(r: &mut Reader<'_>, is_content_stream: bool) -> Option<()> {
        r.forward_tag(b"[")?;
        r.enter_container()?;

        // How many whole numbers in a row were skipped, up to two: with an `R` after them the last two are a reference.
        // Trying each number for the start of one read most numbers of a long list three times.
        let mut whole = 0_u8;
        // PdfCraft patch: leave even when an element's skip fails through `?`.
        let result = (|| loop {
            r.skip_white_spaces_and_comments();

            if let Some(()) = r.forward_tag(b"]") {
                return Some(());
            } else if is_content_stream {
                r.skip::<Object<'_>>(true)?;
            } else if whole == 2 && r.forward_tag(b"R").is_some() {
                whole = 0;
            } else if r.skip::<i32>(false).is_some() {
                whole = 2.min(whole + 1);
            } else {
                whole = 0;
                r.skip::<Object<'_>>(false)?;
            }
        })();
        r.leave_container();
        result
    }
}

impl Default for Array<'_> {
    fn default() -> Self {
        Self::from_bytes(b"[]").unwrap()
    }
}

impl<'a> Readable<'a> for Array<'a> {
    fn read(r: &mut Reader<'a>, ctx: &ReaderContext<'a>) -> Option<Self> {
        let bytes = r.skip::<Array<'_>>(ctx.in_content_stream())?;

        Some(Self { data: &bytes[1..bytes.len() - 1], ctx: ctx.clone() })
    }
}

impl<'a> Array<'a> {
    /// The items that are whole of an array whose data ends before it does. `None` for one that has its end.
    pub(crate) fn read_cut_short(r: &mut Reader<'a>, ctx: &ReaderContext<'a>) -> Option<Self> {
        r.forward_tag(b"[")?;
        let items = r.tail()?;
        let start = r.offset();
        let mut end = start;
        while skip_whole(r).is_some() {
            end = r.offset();
        }
        r.forward_tag(b"]").is_none().then(|| Self { data: &items[..end - start], ctx: ctx.clone() })
    }
}

/// Skips the object at `r`, in data that is cut short, if all of it is there: a number or a name at the very end may go on.
pub(crate) fn skip_whole(r: &mut Reader<'_>) -> Option<()> {
    r.skip_white_spaces_and_comments();
    let object = r.skip::<MaybeRef<Object<'_>>>(false)?;
    let ends = matches!(object, [.., b')' | b'>' | b']'] | [b'0'..=b'9', .., b'R']);
    (ends || !r.at_end()).then_some(())
}

/// An iterator over the items of an array.
pub struct ArrayIter<'a> {
    reader: Reader<'a>,
    ctx: ReaderContext<'a>,
}

impl<'a> ArrayIter<'a> {
    fn new(data: &'a [u8], ctx: &ReaderContext<'a>) -> Self {
        Self { reader: Reader::new(data), ctx: ctx.clone() }
    }
}

impl<'a> Iterator for ArrayIter<'a> {
    type Item = MaybeRef<Object<'a>>;

    fn next(&mut self) -> Option<Self::Item> {
        self.reader.skip_white_spaces_and_comments();

        if !self.reader.at_end() {
            // Validation and object parsing can differ on malformed input. End
            // iteration on failure rather than relying on that parser invariant.
            let item = self.reader.read_with_context::<MaybeRef<Object<'_>>>(&self.ctx);
            if item.is_none() {
                self.reader.jump_to_end();
            }
            return item;
        }

        None
    }
}

/// PdfCraft patch (46): step over an array item at `start` that the first pass skipped but no
/// object is read from. `None` (end the iteration) if it can't be skipped or the skip makes no
/// progress, so a caller never loops.
fn skip_unreadable_item<'a>(mut start: Reader<'a>, ctx: &ReaderContext<'a>) -> Option<Reader<'a>> {
    let from = start.offset();
    if ctx.in_content_stream() {
        start.skip::<Object<'_>>(true)?;
    } else {
        start.skip::<MaybeRef<Object<'_>>>(false)?;
    }
    (start.offset() > from).then_some(start)
}

/// An iterator over the array that resolves objects of a specific type.
pub struct ResolvedArrayIter<'a, T> {
    flex_iter: FlexArrayIter<'a>,
    phantom_data: PhantomData<T>,
}

impl<'a, T> ResolvedArrayIter<'a, T> {
    fn new(data: &'a [u8], ctx: &ReaderContext<'a>) -> Self {
        Self { flex_iter: FlexArrayIter::new(data, ctx), phantom_data: PhantomData }
    }
}

impl<'a, T> Iterator for ResolvedArrayIter<'a, T>
where
    T: ObjectLike<'a>,
{
    type Item = T;

    fn next(&mut self) -> Option<Self::Item> {
        self.flex_iter.next_item::<T>()
    }
}

/// An iterator over the array that allows reading a different object each time.
pub struct FlexArrayIter<'a> {
    reader: Reader<'a>,
    ctx: ReaderContext<'a>,
}

impl<'a> FlexArrayIter<'a> {
    fn new(data: &'a [u8], ctx: &ReaderContext<'a>) -> Self {
        Self { reader: Reader::new(data), ctx: ctx.clone() }
    }

    /// Try reading the next item as a specific object from the array.
    pub fn next_item<T: ObjectLike<'a>>(&mut self) -> Option<T> {
        self.reader.skip_white_spaces_and_comments();

        if !self.reader.at_end() {
            // PdfCraft patch (32): its items each follow a reference. Read as one that might be, a
            // reference at the start was taken for the whole group, which it can't be, and lost.
            if T::GROUP {
                return self.reader.read_with_context::<T>(&self.ctx);
            }

            let start = self.reader.clone();
            return match self.reader.read_with_context::<MaybeRef<T>>(&self.ctx) {
                Some(MaybeRef::Ref(r)) => self.ctx.xref().get_with::<T>(r.into(), &self.ctx),
                Some(MaybeRef::NotRef(i)) => Some(i),
                // PdfCraft patch (46): an item no object is read from (a lone sign such as `+`)
                // reads as null in its slot, as in `raw_iter`, instead of ending the iteration
                // and losing the items after it. An object of another type still ends it. The
                // slot is passed only when null is a `T`: a typed read that fails leaves it in
                // place, as a value of another type is, so the caller can read it as another type.
                None => {
                    let mut probe = start.clone();
                    if probe.read_with_context::<MaybeRef<Object<'a>>>(&self.ctx).is_some() {
                        return None;
                    }
                    let after = skip_unreadable_item(start, &self.ctx)?;
                    let item = Object::Null(Null).cast::<T>()?;
                    self.reader = after;
                    Some(item)
                }
            };
        }

        None
    }
}

impl<'a, T: ObjectLike<'a> + Copy + Default, const C: usize> TryFrom<Array<'a>> for [T; C] {
    type Error = ();

    fn try_from(value: Array<'a>) -> Result<Self, Self::Error> {
        let mut iter = value.iter::<T>();

        let mut val = [T::default(); C];

        for i in 0..C {
            val[i] = iter.next().ok_or(())?;
        }

        if iter.next().is_some() {
            warn!("found excess elements in array");

            return Err(());
        }

        Ok(val)
    }
}

impl<'a, T: ObjectLike<'a> + Copy + Default, const C: usize> TryFrom<Object<'a>> for [T; C]
where
    [T; C]: TryFrom<Array<'a>, Error = ()>,
{
    type Error = ();

    fn try_from(value: Object<'a>) -> Result<Self, Self::Error> {
        match value {
            Object::Array(a) => a.try_into(),
            _ => Err(()),
        }
    }
}

impl<'a, T: ObjectLike<'a> + Copy + Default, const C: usize> Readable<'a> for [T; C] {
    fn read(r: &mut Reader<'a>, ctx: &ReaderContext<'a>) -> Option<Self> {
        let array = Array::read(r, ctx)?;
        array.try_into().ok()
    }
}

impl<'a, T: ObjectLike<'a> + Copy + Default, const C: usize> ObjectLike<'a> for [T; C] {}

impl<'a, T: ObjectLike<'a>> TryFrom<Array<'a>> for Vec<T> {
    type Error = ();

    fn try_from(value: Array<'a>) -> Result<Self, Self::Error> {
        Ok(value.iter::<T>().collect())
    }
}

impl<'a, T: ObjectLike<'a>> TryFrom<Object<'a>> for Vec<T> {
    type Error = ();

    fn try_from(value: Object<'a>) -> Result<Self, Self::Error> {
        match value {
            Object::Array(a) => a.try_into(),
            _ => Err(()),
        }
    }
}

impl<'a, T: ObjectLike<'a>> Readable<'a> for Vec<T> {
    fn read(r: &mut Reader<'a>, ctx: &ReaderContext<'a>) -> Option<Self> {
        let array = Array::read(r, ctx)?;
        array.try_into().ok()
    }
}

impl<'a, T: ObjectLike<'a>> ObjectLike<'a> for Vec<T> {}

impl<'a, U: ObjectLike<'a>, T: ObjectLike<'a> + smallvec::Array<Item = U>> TryFrom<Array<'a>> for SmallVec<T> {
    type Error = ();

    fn try_from(value: Array<'a>) -> Result<Self, Self::Error> {
        Ok(value.iter::<U>().collect())
    }
}

impl<'a, U: ObjectLike<'a>, T: ObjectLike<'a> + smallvec::Array<Item = U>> TryFrom<Object<'a>> for SmallVec<T> {
    type Error = ();

    fn try_from(value: Object<'a>) -> Result<Self, Self::Error> {
        match value {
            Object::Array(a) => a.try_into(),
            _ => Err(()),
        }
    }
}

impl<'a, U: ObjectLike<'a>, T: ObjectLike<'a> + smallvec::Array<Item = U>> Readable<'a> for SmallVec<T> {
    fn read(r: &mut Reader<'a>, ctx: &ReaderContext<'a>) -> Option<Self> {
        let array = Array::read(r, ctx)?;
        array.try_into().ok()
    }
}

impl<'a, U: ObjectLike<'a>, T: ObjectLike<'a> + smallvec::Array<Item = U>> ObjectLike<'a> for SmallVec<T>
where
    U: Clone,
    U: Debug,
{
}

#[cfg(test)]
mod tests {
    use crate::object::Array;
    use crate::object::Object;
    use crate::object::r#ref::{MaybeRef, ObjRef};
    use crate::reader::Reader;
    use crate::reader::{ReaderContext, ReaderExt};
    use crate::xref::XRef;

    fn array_impl(data: &[u8]) -> Option<Vec<Object<'_>>> {
        Reader::new(data)
            .read_with_context::<Array<'_>>(&ReaderContext::new(XRef::dummy(), false))
            .map(|a| a.iter::<Object<'_>>().collect::<Vec<_>>())
    }

    fn array_ref_impl(data: &[u8]) -> Option<Vec<MaybeRef<Object<'_>>>> {
        Reader::new(data).read_with_context::<Array<'_>>(&ReaderContext::new(XRef::dummy(), false)).map(|a| a.raw_iter().collect::<Vec<_>>())
    }

    #[test]
    fn raw_iteration_accepts_standalone_plus_and_preserves_later_items() {
        // The array validator accepts '+', but the old Number reader rejected it,
        // making raw iteration panic before reaching the following number.
        for bytes in [b"[+ 3]".as_slice(), b"[- 3]", b"[. 3]", b"[+. 3]", b"[-. 3]"] {
            let values = array_ref_impl(bytes).unwrap();
            assert_eq!(values.len(), 2);
            assert!(matches!(values[0], MaybeRef::NotRef(Object::Number(n)) if n.as_i64() == 0));
            assert!(matches!(values[1], MaybeRef::NotRef(Object::Number(n)) if n.as_i64() == 3));
        }
    }

    #[test]
    fn raw_iteration_ends_on_object_parse_failure_without_panicking() {
        // Exercise the defensive branch directly, independently of validation.
        let mut iter = super::ArrayIter::new(b"+abc 3", ReaderContext::dummy_ref());
        assert!(iter.next().is_none());
        assert!(iter.reader.at_end());
        assert!(iter.next().is_none());
    }

    #[test]
    fn empty_array_1() {
        let res = array_impl(b"[]").unwrap();
        assert!(res.is_empty());
    }

    #[test]
    fn empty_array_2() {
        let res = array_impl(b"[   \n]").unwrap();
        assert!(res.is_empty());
    }

    #[test]
    fn array_1() {
        let res = array_impl(b"[34]").unwrap();
        assert!(matches!(res[0], Object::Number(_)));
    }

    #[test]
    fn array_2() {
        let res = array_impl(b"[true  ]").unwrap();
        assert!(matches!(res[0], Object::Boolean(_)));
    }

    #[test]
    fn array_3() {
        let res = array_impl(b"[true \n false 34.564]").unwrap();
        assert!(matches!(res[0], Object::Boolean(_)));
        assert!(matches!(res[1], Object::Boolean(_)));
        assert!(matches!(res[2], Object::Number(_)));
    }

    #[test]
    fn array_4() {
        let res = array_impl(b"[(A string.) << /Hi 34.35 >>]").unwrap();
        assert!(matches!(res[0], Object::String(_)));
        assert!(matches!(res[1], Object::Dict(_)));
    }

    #[test]
    fn array_5() {
        let res = array_impl(b"[[32]  345.6]").unwrap();
        assert!(matches!(res[0], Object::Array(_)));
        assert!(matches!(res[1], Object::Number(_)));
    }

    #[test]
    fn array_with_ref() {
        let res = array_ref_impl(b"[345 34 5 R 34.0]").unwrap();
        assert!(matches!(res[0], MaybeRef::NotRef(Object::Number(_))));
        assert!(matches!(res[1], MaybeRef::Ref(ObjRef { obj_number: 34, gen_number: 5 })));
        assert!(matches!(res[2], MaybeRef::NotRef(Object::Number(_))));
    }

    #[test]
    fn malformed_ref_is_not_valid_array() {
        assert!(array_ref_impl(b"[8 0R]").is_none());
    }

    #[test]
    fn array_with_single_number_is_valid() {
        assert!(array_ref_impl(b"[345345345]").is_some());
    }

    #[test]
    fn array_with_comment() {
        let res = array_impl(b"[true % A comment \n false]").unwrap();
        assert!(matches!(res[0], Object::Boolean(_)));
        assert!(matches!(res[1], Object::Boolean(_)));
    }

    #[test]
    fn array_with_trailing() {
        let res = array_impl(b"[(Hi) /Test]trialing data").unwrap();
        assert!(matches!(res[0], Object::String(_)));
        assert!(matches!(res[1], Object::Name(_)));
    }

    /// The items of an array are told apart in one pass. It ends where trying each of them for a reference and then for
    /// anything else does, whatever the array is made of.
    #[test]
    fn an_array_ends_where_reading_it_item_by_item_does() {
        fn by_item(r: &mut Reader<'_>) -> Option<()> {
            r.forward_tag(b"[")?;
            loop {
                r.skip_white_spaces_and_comments();
                if r.forward_tag(b"]").is_some() {
                    return Some(());
                }
                r.skip::<MaybeRef<Object<'_>>>(false)?;
            }
        }
        const PARTS: [&str; 26] = [
            "1",
            "20",
            "R",
            "R",
            " ",
            " ",
            " ",
            "\n",
            "0",
            "65535",
            "-3",
            "+4",
            "4.5",
            ".5",
            "--6",
            "-",
            "7-8",
            "%c\n",
            "/N",
            "(s)",
            "<41>",
            "[2 0 R]",
            "<</K 3 0 R>>",
            "true",
            "null",
            "Rx",
        ];
        let mut state = 5_u64;
        let mut below = |n: usize| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (state >> 33) as usize % n
        };
        let (mut read, mut refused) = (0, 0);
        for _ in 0..200_000 {
            let mut text = alloc::string::String::from("[");
            for _ in 0..below(12) {
                text.push_str(PARTS[below(PARTS.len())]);
                // Most writers put a space between two items.
                if below(4) > 0 {
                    text.push(' ');
                }
            }
            text.push_str("] 9");
            let (mut one, mut other) = (Reader::new(text.as_bytes()), Reader::new(text.as_bytes()));
            let ends = (one.skip::<Array<'_>>(false).map(|_| one.offset), by_item(&mut other).map(|()| other.offset));
            assert_eq!(ends.0, ends.1, "{text}");
            if ends.0.is_some() { read += 1 } else { refused += 1 }
        }
        assert!(read > 20_000 && refused > 20_000, "{read} read, {refused} refused");
    }

    #[test]
    fn array_with_unreadable_item() {
        for bytes in [b"[true false /#zz true]".as_slice(), b"[true false 12-.5 true]"] {
            let values = array_ref_impl(bytes).unwrap();
            assert_eq!(values.len(), 2);
            assert!(matches!(values[0], MaybeRef::NotRef(Object::Boolean(true))));
            assert!(matches!(values[1], MaybeRef::NotRef(Object::Boolean(false))));

            let array = Reader::new(bytes).read_with_context::<Array<'_>>(&ReaderContext::new(XRef::dummy(), false)).unwrap();
            assert_eq!(alloc::format!("{array:?}"), "[Boolean(true), Boolean(false)]");
        }
    }
}
