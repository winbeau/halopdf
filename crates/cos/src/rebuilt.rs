//! What the updates of a file say of its objects, for a document whose cross-reference data had to
//! be rebuilt. Rebuilding goes by the objects it finds, and an update leaves those it deletes or
//! replaces in the file: only its own section says so. That section can often still be read, when it
//! is the way to it that is broken.

use std::collections::{HashMap, HashSet};

use craft_pdf::cos::{Dict, Document, Lexer, ObjRef, Object, XrefEntry, is_whitespace, parse_indirect};

/// What [`settle`] did to a document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settled {
    /// Objects that an update had deleted, and that are deleted again.
    pub deleted: usize,
    /// Objects that an update had replaced, and that are the newer ones again.
    pub replaced: usize,
    /// What an update did can't be read, so something it deleted or replaced may still be there.
    pub uncertain: bool,
}

/// Deletes and replaces in `doc`, rebuilt from the objects of its file, what the updates of the file
/// had deleted and replaced, as far as they can be read, and takes no object from a file attached to
/// it. A document that wasn't rebuilt stays as it is; its last update may still be cut off.
pub fn settle(doc: &mut Document) -> Settled {
    let data = doc.bytes().clone();
    if !doc.reconstructed() {
        return Settled { uncertain: ends_in_an_update(&data), ..Settled::default() };
    }
    let scan = Scan::of(&data, doc);
    let mut settled = Settled { uncertain: scan.uncertain(), ..Settled::default() };
    // Where each object was written last.
    let mut newest: HashMap<u32, Place> = scan.headers.iter().map(|(num, at)| (*num, Place { at: *at, member: None })).collect();
    for (stream, at) in &scan.object_streams {
        for (index, (num, _)) in members(doc, *stream).into_iter().enumerate() {
            let place = Place { at: *at, member: Some((*stream, index)) };
            newest.entry(num).and_modify(|known| *known = if known.at < *at { place } else { *known }).or_insert(place);
        }
    }
    let mut deleted: Vec<u32> = Vec::new();
    for (num, (update, used)) in scan.stated() {
        // One that the same update writes, or a later one, is no deletion: the table is wrong, or
        // the number was used again.
        if !used && newest.get(&num).is_some_and(|place| scan.update_at(place.at) < update) {
            deleted.push(num);
        }
    }
    let root = doc.root().map(|root| root.num);
    settled.uncertain |= root.is_some_and(|root| deleted.contains(&root));
    deleted.retain(|num| Some(*num) != root);
    let mut replaced: Vec<(ObjRef, Object)> = Vec::new();
    let mut opened: HashMap<u32, Vec<(u32, Option<Object>)>> = HashMap::new();
    for (num, place) in &newest {
        // Where the object that was found is; `None` for one inside the data of a stream.
        let held = match doc.xref_entry(*num) {
            Some(XrefEntry::InFile { offset, .. }) => usize::try_from(offset).ok().filter(|at| scan.starts.binary_search(at).is_ok()),
            Some(XrefEntry::InStream { stream, .. }) => scan.headers.get(&stream).copied(),
            _ => continue,
        };
        if deleted.contains(num) {
            continue;
        }
        let newer = match place.member {
            Some((stream, index)) if held.is_none_or(|held| held < place.at) => {
                let held = opened.entry(stream).or_insert_with(|| members(doc, stream));
                held.get(index).and_then(|(_, object)| Some((ObjRef::new(*num, 0), object.clone()?)))
            }
            // What is read here is not decrypted.
            None if held.is_none() && doc.security().is_none() => parse_indirect(&data, place.at, &|r| doc.get(r).as_int()).ok(),
            _ => None,
        };
        replaced.extend(newer);
    }
    settled.deleted = deleted.len();
    settled.replaced = replaced.len();
    for (at, object) in replaced {
        doc.set(at, object);
    }
    for num in deleted {
        doc.free(ObjRef::new(num, doc.generation(num)));
    }
    settled
}

/// Where an object was written: its header, or that of the object stream it is a member of.
#[derive(Clone, Copy)]
struct Place {
    at: usize,
    /// The object stream, and which of its members it is.
    member: Option<(u32, usize)>,
}

/// One revision of a file: what was written up to a `startxref`.
#[derive(Default)]
struct Update {
    start: usize,
    /// Whether the objects its sections name are in use, or free.
    stated: HashMap<u32, bool>,
    /// It has a section that can be read, and none that can't.
    read: bool,
    broken: bool,
    objects: HashSet<u32>,
    /// An object is in it twice, as when what divides two updates is gone.
    repeated: bool,
}

struct Scan {
    updates: Vec<Update>,
    /// Where every header is, in order.
    starts: Vec<usize>,
    /// Where the last header of each number is.
    headers: HashMap<u32, usize>,
    object_streams: Vec<(u32, usize)>,
}

enum Word {
    Obj,
    Stream,
    Xref,
    StartXref,
}

impl Scan {
    fn of(data: &[u8], doc: &Document) -> Self {
        let mut scan = Self { updates: vec![Update::default()], starts: Vec::new(), headers: HashMap::new(), object_streams: Vec::new() };
        // The section of the first page of a linearized file is no update of what follows it.
        let mut first_page = data.get(..2048).unwrap_or(data).windows(11).any(|w| w == b"/Linearized");
        let mut object: Option<(u32, usize, usize)> = None;
        let mut pos = 0;
        while let Some((at, word)) = next_word(data, pos) {
            match word {
                Word::Obj => {
                    pos = at + 3;
                    let Some((num, header)) = header_before(data, at) else { continue };
                    object = Some((num, header, pos));
                    scan.headers.insert(num, header);
                    scan.starts.push(header);
                    if let Some(update) = scan.updates.last_mut() {
                        update.repeated |= !update.objects.insert(num);
                    }
                }
                Word::Stream => {
                    pos = at + 6;
                    let Some((num, header, body)) = object.take() else { continue };
                    let Ok(Object::Dict(dict)) = Lexer::new(data, body).object() else { continue };
                    let length = |r: ObjRef| doc.get(r).as_int();
                    pos = stream_end(data, pos, &dict, &length);
                    match dict.name(b"Type") {
                        Some(b"ObjStm") => scan.object_streams.push((num, header)),
                        Some(b"XRef") => scan.section(stream_section(data, header, &length)),
                        _ => {}
                    }
                }
                Word::Xref => {
                    let (section, end) = table_section(data, at + 4);
                    pos = end.max(at + 4);
                    scan.section(section);
                }
                Word::StartXref => {
                    pos = at + 9;
                    if !std::mem::take(&mut first_page) {
                        scan.updates.push(Update { start: pos, ..Update::default() });
                    }
                }
            }
        }
        scan
    }

    fn section(&mut self, section: Option<Vec<(u32, bool)>>) {
        let Some(update) = self.updates.last_mut() else { return };
        match section {
            None => update.broken = true,
            Some(entries) => {
                update.read = true;
                // A file for old readers too has a table that calls free what its stream lists.
                for (num, used) in entries {
                    *update.stated.entry(num).or_default() |= used;
                }
            }
        }
    }

    /// The last word on each object: the update it is from, and whether it says the object is in use.
    fn stated(&self) -> HashMap<u32, (usize, bool)> {
        let all = self.updates.iter().enumerate().flat_map(|(at, update)| update.stated.iter().map(move |(num, used)| (*num, (at, *used))));
        all.collect()
    }

    /// The update that has the byte `at`.
    fn update_at(&self, at: usize) -> usize {
        self.updates.partition_point(|update| update.start <= at).saturating_sub(1)
    }

    /// Whether there is an update that may have deleted something without a trace. The first
    /// revision has nothing before it to delete.
    fn uncertain(&self) -> bool {
        let mut updates = self.updates.iter().filter(|update| !update.objects.is_empty());
        let whole = |update: &Update| update.read && !update.broken;
        updates.next().is_some_and(|first| !whole(first) && first.repeated) || updates.any(|update| !whole(update))
    }
}

/// Whether objects were written after the last `startxref`: an update that was cut off, so that the
/// file is read as it was before.
fn ends_in_an_update(data: &[u8]) -> bool {
    let Some(last) = data.windows(9).rposition(|w| w == b"startxref") else { return false };
    let mut pos = last + 9;
    while let Some((at, word)) = next_word(data, pos) {
        match word {
            Word::Obj if header_before(data, at).is_some_and(|(_, start)| start > last) => return true,
            _ => pos = at + 3,
        }
    }
    false
}

/// The next word from `pos` on that the structure of a file shows in.
fn next_word(data: &[u8], pos: usize) -> Option<(usize, Word)> {
    let mut at = pos;
    loop {
        let rest = data.get(at..)?;
        at += rest.iter().position(|b| matches!(b, b'o' | b's' | b'x'))?;
        let rest = data.get(at..)?;
        let before = at.checked_sub(1).and_then(|before| data.get(before)).copied();
        let apart = before.is_none_or(|b| is_whitespace(b) || b == b'>');
        let word = if !apart {
            None
        } else if rest.starts_with(b"obj") {
            Some(Word::Obj)
        } else if rest.starts_with(b"stream\r") || rest.starts_with(b"stream\n") {
            Some(Word::Stream)
        } else if rest.starts_with(b"xref") {
            Some(Word::Xref)
        } else if rest.starts_with(b"startxref") {
            Some(Word::StartXref)
        } else {
            None
        };
        if let Some(word) = word {
            return Some((at, word));
        }
        at += 1;
    }
}

/// The number before the `obj` at `at`, and where it starts.
fn header_before(data: &[u8], at: usize) -> Option<(u32, usize)> {
    let back = |mut end: usize, of: fn(&u8) -> bool| {
        while end.checked_sub(1).and_then(|before| data.get(before)).is_some_and(of) {
            end -= 1;
        }
        end
    };
    let (space, digit): (fn(&u8) -> bool, fn(&u8) -> bool) = (|b| is_whitespace(*b), u8::is_ascii_digit);
    let generation = back(back(at, space), digit);
    let number = back(generation, space);
    let start = back(number, digit);
    if start == number || number == generation || !data.get(generation).is_some_and(u8::is_ascii_digit) {
        return None;
    }
    Some((std::str::from_utf8(data.get(start..number)?).ok()?.parse().ok()?, start))
}

/// Where the data of the stream that starts at `start` ends: what a file attached to this one
/// holds is no part of its structure.
fn stream_end(data: &[u8], start: usize, dict: &Dict, length: &dyn Fn(ObjRef) -> Option<i64>) -> usize {
    let length = match dict.get(b"Length") {
        Some(Object::Int(n)) => Some(*n),
        Some(Object::Ref(r)) => length(*r),
        _ => None,
    };
    let stated = length.and_then(|n| usize::try_from(n).ok()).and_then(|n| start.checked_add(n));
    if let Some(end) = stated.filter(|end| *end <= data.len()) {
        // The line end after `stream` is not counted.
        let after = |end| Lexer::new(data, end).eat_keyword(b"endstream");
        if after(end) || after(end.saturating_add(1)) || after(end.saturating_add(2)) {
            return end;
        }
    }
    data.get(start..).and_then(|rest| rest.windows(9).position(|w| w == b"endstream")).map_or(data.len(), |at| start + at)
}

/// The entries of the table whose first line is at `pos`, and where it ends; `None` for one that
/// can't be read to its end.
fn table_section(data: &[u8], pos: usize) -> (Option<Vec<(u32, bool)>>, usize) {
    let mut lx = Lexer::new(data, pos);
    let mut entries = Vec::new();
    let number = |lx: &mut Lexer<'_>| {
        lx.skip_ws();
        std::str::from_utf8(lx.token()).ok().and_then(|token| token.parse::<u32>().ok())
    };
    loop {
        if lx.eat_keyword(b"trailer") {
            return (Some(entries), lx.pos);
        }
        let (Some(mut first), Some(count)) = (number(&mut lx), number(&mut lx)) else { return (None, lx.pos) };
        for i in 0..count {
            lx.skip_ws();
            let at = lx.token();
            lx.skip_ws();
            let generation = lx.token();
            lx.skip_ws();
            let used = match lx.token() {
                b"n" => true,
                b"f" => false,
                _ => return (None, lx.pos),
            };
            if at.is_empty() {
                return (None, lx.pos);
            }
            // The head of the list of free objects is number 0, whatever number a careless writer
            // starts its table with.
            if i == 0 && !used && generation == b"65535" && first > 0 {
                first -= 1;
            }
            entries.push((first.saturating_add(i), used));
        }
    }
}

/// The entries of the cross-reference stream whose header is at `header`.
fn stream_section(data: &[u8], header: usize, length: &dyn Fn(ObjRef) -> Option<i64>) -> Option<Vec<(u32, bool)>> {
    const MAX: usize = 1 << 26;
    /// More objects than any file has (ISO 32000-1 Annex C gives 8 388 607).
    const MAX_ENTRIES: usize = 1 << 23;
    let (_, Object::Stream(stream)) = parse_indirect(data, header, length).ok()? else { return None };
    let rows = stream.decoded_strict_within(MAX).ok()?;
    let ints = |key: &[u8]| -> Option<Vec<usize>> {
        stream.dict.get(key)?.as_array()?.iter().map(|n| n.as_int().and_then(|n| usize::try_from(n).ok())).collect()
    };
    let widths = ints(b"W")?;
    let &[kind, second, third] = widths.as_slice() else { return None };
    let width = kind.checked_add(second)?.checked_add(third).filter(|width| *width > 0)?;
    let index = match stream.dict.get(b"Index") {
        Some(_) => ints(b"Index")?,
        None => vec![0, usize::try_from(stream.dict.int(b"Size")?).ok()?],
    };
    let mut rows = rows.chunks_exact(width);
    let mut entries = Vec::new();
    for range in index.chunks_exact(2) {
        let &[first, count] = range else { return None };
        for num in first..first.checked_add(count)? {
            let row = rows.next()?;
            // Without a field for it, an entry is of an object in use.
            let used = row.get(..kind).is_none_or(|kind| kind.is_empty() || kind.iter().any(|b| *b != 0));
            if entries.len() >= MAX_ENTRIES {
                return None;
            }
            entries.push((u32::try_from(num).ok()?, used));
        }
    }
    Some(entries)
}

/// The members of object stream `num`, in order: their numbers, and the objects that can be read.
fn members(doc: &Document, num: u32) -> Vec<(u32, Option<Object>)> {
    let held = doc.get(ObjRef::new(num, doc.generation(num)));
    let Object::Stream(stream) = &*held else { return Vec::new() };
    let (Some(count), Some(first)) = (stream.dict.int(b"N"), stream.dict.int(b"First").and_then(|n| usize::try_from(n).ok())) else {
        return Vec::new();
    };
    let Ok(data) = stream.decoded() else { return Vec::new() };
    let mut index = Lexer::new(&data, 0);
    let mut places = Vec::new();
    for _ in 0..count.clamp(0, 1_000_000) {
        let (Ok(Object::Int(num)), Ok(Object::Int(at))) = (index.object(), index.object()) else { break };
        let at = usize::try_from(at).ok().and_then(|at| at.checked_add(first));
        let (Ok(num), Some(at)) = (u32::try_from(num), at) else { break };
        places.push((num, at));
    }
    let ends: Vec<usize> = places.iter().map(|(_, at)| *at).skip(1).chain([data.len()]).collect();
    let read = |at: usize, end: usize| Lexer::new(data.get(..end)?, at).object().ok();
    places.into_iter().zip(ends).map(|((num, at), end)| (num, read(at, end))).collect()
}
