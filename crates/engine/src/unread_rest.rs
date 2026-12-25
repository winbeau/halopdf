//! What a file written anew would be without and no page shows: bookmarks, attachments, tags and the like, and what
//! belongs to a page in some other way than being drawn on it. What pages draw with is [`crate::unread_parts`]'s to
//! find; everything else that can't be read is told apart here by the way that leads to it.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use halopdf_cos::{CosError, Dict, Document, Object};

use crate::unread_parts::stands_in;

/// What something that can't be read belongs to, beside what is told as a part of a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RestKind {
    /// The fonts of pages: their text is drawn with others, or can't be copied and searched as it was.
    Fonts,
    /// The colour spaces of pages and pictures: colours may be others.
    Colours,
    /// Something of a page that isn't drawn, as what a link does.
    Page,
    Bookmarks,
    Attachments,
    /// The tags that say what is a heading, a list or a table, for screen readers and conversions.
    Tags,
    /// The places in the document that links go to by name.
    Destinations,
    Fields,
    Layers,
    PageLabels,
    /// The title, author and so on.
    Properties,
    /// None of these, or what it is can't be told.
    Other,
}

/// The kinds, by the names they have in a note ([`note`]).
const KINDS: [(&[u8], RestKind); 12] = [
    (b"Fonts", RestKind::Fonts),
    (b"Colours", RestKind::Colours),
    (b"Page", RestKind::Page),
    (b"Bookmarks", RestKind::Bookmarks),
    (b"Attachments", RestKind::Attachments),
    (b"Tags", RestKind::Tags),
    (b"Destinations", RestKind::Destinations),
    (b"Fields", RestKind::Fields),
    (b"Layers", RestKind::Layers),
    (b"PageLabels", RestKind::PageLabels),
    (b"Properties", RestKind::Properties),
    (b"Other", RestKind::Other),
];

impl RestKind {
    /// Whether copies of all the pages have it too when it is the document's.
    fn copied(self) -> bool {
        !matches!(self, Self::Tags | Self::Properties | Self::Other)
    }
}

/// Something of a kind that can't be read. How much of it is not known: with a bookmark, those after it are lost too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnreadRest {
    pub kind: RestKind,
    /// The pages that have it, 0-based, in order. None when it is only the document's as a whole.
    pub pages: Vec<usize>,
}

impl UnreadRest {
    /// What of it matters to a copy of `pages`, which picks some; `whole` when it is all of them.
    pub(crate) fn copied(mut self, pages: impl Fn(&usize) -> bool, whole: bool) -> Option<Self> {
        if self.pages.is_empty() {
            return (whole && self.kind.copied()).then_some(self);
        }
        self.pages.retain(pages);
        (!self.pages.is_empty()).then_some(self)
    }

    /// What it is called in a message.
    pub(crate) fn named(&self) -> &'static str {
        match self.kind {
            RestKind::Fonts => "the fonts",
            RestKind::Colours => "the colours",
            RestKind::Page => "other content",
            RestKind::Bookmarks => "the bookmarks",
            RestKind::Attachments => "the attached files",
            RestKind::Tags => "the accessibility tags",
            RestKind::Destinations => "the named destinations",
            RestKind::Fields => "the form fields",
            RestKind::Layers => "the layers",
            RestKind::PageLabels => "the page labels",
            RestKind::Properties => "the document properties",
            RestKind::Other => "other data",
        }
    }
}

/// Where the catalog of a copy for the application's own use says what it was written without: a list of dictionaries, each
/// with a `/Kind`, and the `/Pages` that had it unless it was only the document's.
pub(crate) const NOTED: &[u8] = b"HaloPDFRestLeftOut";

/// Notes in `doc`, a copy about to be written without it, `rest` beside what it says already.
pub(crate) fn note(doc: &mut Document, rest: Vec<UnreadRest>) -> Result<(), CosError> {
    let Some(root) = doc.root().filter(|_| !rest.is_empty()) else { return Ok(()) };
    let pages = halopdf_model::pages(doc);
    let entries = joined(noted(doc).into_iter().chain(rest)).into_iter().map(|rest| {
        let mut entry = Dict::new();
        let kind = KINDS.iter().find(|(_, kind)| *kind == rest.kind).map_or(b"Other".as_slice(), |(name, _)| *name);
        entry.set(b"Kind".to_vec(), Object::Name(kind.to_vec()));
        if !rest.pages.is_empty() {
            let pages = rest.pages.iter().filter_map(|page| Some(Object::Ref(pages.get(*page)?.obj)));
            entry.set(b"Pages".to_vec(), Object::Array(pages.collect()));
        }
        Object::Dict(entry)
    });
    let entries = Object::Array(entries.collect());
    doc.update_dict(root, |catalog| catalog.set(NOTED.to_vec(), entries))
}

/// What `doc` says it was written without ([`note`]). What only pages had that are deleted is gone with them.
pub(crate) fn noted(doc: &Document) -> Vec<UnreadRest> {
    let catalog = doc.root().map(|root| doc.get(root));
    let Some(Object::Array(entries)) = catalog.as_deref().and_then(Object::as_dict).and_then(|catalog| catalog.get(NOTED)) else { return Vec::new() };
    let pages: HashMap<_, usize> = halopdf_model::pages(doc).iter().enumerate().map(|(page, p)| (p.obj, page)).collect();
    let entries = entries.iter().filter_map(Object::as_dict).filter_map(|entry| {
        let kind = entry.name(b"Kind").and_then(|name| KINDS.iter().find(|(known, _)| *known == name)).map_or(RestKind::Other, |(_, kind)| *kind);
        let Some(listed) = entry.get(b"Pages") else { return Some(UnreadRest { kind, pages: Vec::new() }) };
        let on: BTreeSet<usize> = listed.as_array()?.iter().filter_map(|page| pages.get(&page.as_ref()?).copied()).collect();
        (!on.is_empty()).then(|| UnreadRest { kind, pages: on.into_iter().collect() })
    });
    entries.collect()
}

/// `rest` with each kind once, or twice when both pages and the document as a whole have some, in the order of the kinds.
pub(crate) fn joined(rest: impl Iterator<Item = UnreadRest>) -> Vec<UnreadRest> {
    let mut found: BTreeMap<(RestKind, bool), BTreeSet<usize>> = BTreeMap::new();
    for UnreadRest { kind, pages } in rest {
        found.entry((kind, !pages.is_empty())).or_default().extend(pages);
    }
    found.into_iter().map(|((kind, _), pages)| UnreadRest { kind, pages: pages.into_iter().collect() }).collect()
}

/// The numbers of the objects that the page tree of `doc` and the content of its pages are made of. One that can't be read
/// is told as a missing page, or as a page with content that can't be read.
pub(crate) fn of_pages(doc: &Document) -> HashSet<u32> {
    let mut found = HashSet::new();
    // The number is noted before the object is read, so rings of references end.
    let read = |found: &mut HashSet<u32>, value: &Object| match value.as_ref() {
        Some(r) if !found.insert(r.num) => None,
        Some(r) => doc.try_get(r.num).ok(),
        None => Some(Arc::new(value.clone())),
    };
    let catalog = doc.root().map(|root| doc.get(root));
    let mut pending: Vec<Object> = catalog.iter().filter_map(|c| c.as_dict()?.get(b"Pages").cloned()).collect();
    while let Some(value) = pending.pop() {
        match read(&mut found, &value).as_deref() {
            Some(Object::Dict(node)) => pending.extend([node.get(b"Kids"), node.get(b"Contents")].into_iter().flatten().cloned()),
            Some(Object::Array(items)) => pending.extend(items.iter().filter(|item| item.as_ref().is_some()).cloned()),
            Some(Object::Ref(r)) => pending.push(Object::Ref(*r)),
            _ => {}
        }
    }
    found
}

/// Whether anything that the pages `wanted` picks lead to, their content aside, can't be read or was left out.
pub(crate) fn any_lost_on(doc: &Document, wanted: impl Fn(&usize) -> bool) -> bool {
    let mut seen = of_pages(doc);
    for (_, p) in halopdf_model::pages(doc).iter().enumerate().filter(|(page, _)| wanted(page)) {
        let mut pending = page_refs(doc, p);
        while let Some((_, num)) = pending.pop() {
            if !seen.insert(num) {
                continue;
            }
            match doc.try_get(num) {
                Ok(o) if !stands_in(&o) => pending.extend(refs(RestKind::Page, &o, ELSEWHERE)),
                _ => return true,
            }
        }
    }
    false
}

/// A box leads to its field, but not on to the other boxes of it, nor a page to the articles that go on elsewhere.
const ELSEWHERE: &[&[u8]] = &[b"Kids", b"B"];

/// What the page `p` refers to: what it inherits is in the one dictionary, its private data in the other.
fn page_refs(doc: &Document, p: &halopdf_model::Page) -> Vec<(RestKind, u32)> {
    let own = doc.get(p.obj);
    let entries = [own.as_dict(), Some(&p.dict)].into_iter().flatten().flat_map(|dict| dict.iter());
    entries.filter(|(key, _)| *key != b"Parent" && *key != b"B").flat_map(|(_, value)| refs(RestKind::Page, value, ELSEWHERE)).collect()
}

/// Tells what the objects `lost` of `doc`, by number, belong to: each to the first of the kinds, in the order below, that it
/// is reached from. Of a kind there may be some that pages have and some that only the document has: those are told apart.
pub(crate) fn told(doc: &Document, lost: HashSet<u32>) -> Vec<UnreadRest> {
    let tree = of_pages(doc);
    let mut search = Search { doc, lost, kinds: HashMap::new(), owners: HashMap::new() };
    search.lost.retain(|num| !tree.contains(num));
    if search.lost.is_empty() {
        return Vec::new();
    }
    let catalog = doc.root().map(|root| doc.get(root));
    let empty = Dict::new();
    let catalog = catalog.as_deref().and_then(Object::as_dict).unwrap_or(&empty);
    let names = catalog.get(b"Names").map(|names| doc.resolve(names));
    let names = names.as_deref().and_then(Object::as_dict).unwrap_or(&empty);
    let mut seen = tree.clone();
    // Fields before the pages, which have their boxes; tags after them, since they lead to links and comments.
    for (kind, value) in [
        (RestKind::Layers, catalog.get(b"OCProperties")),
        (RestKind::Fields, catalog.get(b"AcroForm")),
        (RestKind::Bookmarks, catalog.get(b"Outlines")),
        (RestKind::Attachments, names.get(b"EmbeddedFiles")),
        (RestKind::Attachments, catalog.get(b"AF")),
        (RestKind::Destinations, names.get(b"Dests")),
        (RestKind::Destinations, catalog.get(b"Dests")),
    ] {
        search.document(kind, value, &mut seen);
    }
    search.pages(tree);
    for (kind, value) in [
        (RestKind::Tags, catalog.get(b"StructTreeRoot")),
        (RestKind::PageLabels, catalog.get(b"PageLabels")),
        (RestKind::Properties, catalog.get(b"Metadata")),
        (RestKind::Properties, doc.trailer().get(b"Info")),
    ] {
        search.document(kind, value, &mut seen);
    }
    search.told()
}

/// What refers to an object that a page leads to.
enum Owner {
    Page(usize),
    Object(u32),
}

struct Search<'a> {
    doc: &'a Document,
    lost: HashSet<u32>,
    /// What each lost object that was found is.
    kinds: HashMap<u32, RestKind>,
    /// For every object that pages lead to, what refers to it on the way: pages share many.
    owners: HashMap<u32, Vec<Owner>>,
}

impl Search<'_> {
    /// Looks through everything that `value`, an entry of the document's, leads to and that isn't among `seen`.
    fn document(&mut self, kind: RestKind, value: Option<&Object>, seen: &mut HashSet<u32>) {
        let mut pending = value.map(|value| refs(kind, value, &[])).unwrap_or_default();
        while let Some((kind, num)) = pending.pop() {
            if seen.insert(num)
                && let Some(o) = self.read(kind, num)
            {
                pending.extend(refs(kind, &o, &[]));
            }
        }
    }

    /// Looks through everything the pages lead to. `seen` are the pages themselves.
    fn pages(&mut self, mut seen: HashSet<u32>) {
        for (page, p) in halopdf_model::pages(self.doc).iter().enumerate() {
            let mut pending = page_refs(self.doc, p);
            for (_, num) in &pending {
                self.owners.entry(*num).or_default().push(Owner::Page(page));
            }
            while let Some((kind, num)) = pending.pop() {
                if !seen.insert(num) {
                    continue;
                }
                let Some(o) = self.read(kind, num) else { continue };
                for (kind, next) in refs(kind, &o, ELSEWHERE) {
                    self.owners.entry(next).or_default().push(Owner::Object(num));
                    pending.push((kind, next));
                }
            }
        }
    }

    /// Object `num`, unless it is lost, which is noted then.
    fn read(&mut self, kind: RestKind, num: u32) -> Option<Arc<Object>> {
        if self.lost.contains(&num) {
            self.kinds.entry(num).or_insert(kind);
            return None;
        }
        self.doc.try_get(num).ok()
    }

    fn told(self) -> Vec<UnreadRest> {
        // By kind, those of pages after those of the document.
        let mut found: BTreeMap<(RestKind, bool), BTreeSet<usize>> = BTreeMap::new();
        let mut on_pages: BTreeMap<RestKind, Vec<u32>> = BTreeMap::new();
        for num in &self.lost {
            let kind = self.kinds.get(num).copied().unwrap_or(RestKind::Other);
            if self.owners.contains_key(num) {
                on_pages.entry(kind).or_default().push(*num);
            } else {
                found.entry((kind, false)).or_default();
            }
        }
        for (kind, mut pending) in on_pages {
            let pages = found.entry((kind, true)).or_default();
            let mut seen = HashSet::new();
            while let Some(num) = pending.pop() {
                if !seen.insert(num) {
                    continue;
                }
                for owner in self.owners.get(&num).into_iter().flatten() {
                    match owner {
                        Owner::Page(page) => {
                            pages.insert(*page);
                        }
                        Owner::Object(num) => pending.push(*num),
                    }
                }
            }
        }
        found.into_iter().map(|((kind, _), pages)| UnreadRest { kind, pages: pages.into_iter().collect() }).collect()
    }
}

/// The objects that `value`, something of a kind, refers to, and what they are. Entries called one of `skipped` are not looked at.
fn refs(kind: RestKind, value: &Object, skipped: &[&[u8]]) -> Vec<(RestKind, u32)> {
    let (mut found, mut pending) = (Vec::new(), vec![(kind, value)]);
    while let Some((kind, value)) = pending.pop() {
        let dict = match value {
            Object::Ref(r) => {
                found.push((kind, r.num));
                continue;
            }
            Object::Array(items) => {
                pending.extend(items.iter().map(|item| (kind, item)));
                continue;
            }
            Object::Dict(dict) => dict,
            Object::Stream(stream) => &stream.dict,
            _ => continue,
        };
        let entries = dict.iter().filter(|(key, _)| !skipped.contains(&key.as_slice()));
        pending.extend(entries.map(|(key, value)| (under(kind, key), value)));
    }
    found
}

/// What the entry `key` of something of a kind is.
fn under(kind: RestKind, key: &[u8]) -> RestKind {
    match key {
        b"AF" | b"EF" | b"FS" => RestKind::Attachments,
        b"OC" => RestKind::Layers,
        // The tag a bookmark or a destination goes to.
        b"SE" | b"SD" => RestKind::Tags,
        // The field that a box on a page is of.
        b"Parent" if kind == RestKind::Page => RestKind::Fields,
        _ => kind,
    }
}
