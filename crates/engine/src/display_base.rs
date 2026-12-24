//! The display copy of an edited document, made from the one drawn before instead of from nothing.
//!
//! A file with thousands of comments or fields that leave their look to the viewer is shown from a copy in which all of
//! them are drawn ([`crate::document::display_bytes`]). An edit changes a handful of objects, and drawing and writing
//! the whole copy again for it took most of the time the edit did. So the copy last drawn in full is kept with the
//! document it was drawn from, and an edited document is shown as that copy with an update: the objects that differ
//! between the two documents, and the comments and fields whose look depends on one of them, drawn again.
//!
//! What a look depends on is collected once ([`Index`]). Where an edit reaches further than that (the page tree, the
//! form's fonts), or the documents can't be compared, the copy is drawn in full as before.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use halopdf_annot::{AppearanceCache, PageCrops, draw_missing_appearances, draws_from_itself, page_refs};
use halopdf_cos::{Dict, Document, ObjRef, Object};
use halopdf_forms::{FieldAppearanceCache, Form, FormInputs, draw_missing_field_appearances, field_inputs, form_inputs, same_form_looks};

/// Object numbers kept free between the document's own and those of the display copy's drawings, for what later edits
/// add to the document.
const ROOM: u32 = 1 << 16;
/// Readers take object numbers up to 8,388,607 (ISO 32000-1 Annex C): past this there is no room.
const LAST_WITH_ROOM: u32 = 4_000_000;
/// An edited document that differs from the drawn one in more objects than this is drawn in full.
const MOST_CHANGES: usize = 4096;
/// In a document with more objects than this, collecting what the looks depend on takes long enough to feel: it is done
/// ahead of the first edit, on a thread of its own.
#[cfg(not(target_arch = "wasm32"))]
const MANY_OBJECTS: usize = 5000;
/// How long that waits, for the pages to be drawn first.
#[cfg(not(target_arch = "wasm32"))]
const PAUSE: std::time::Duration = std::time::Duration::from_secs(1);
/// Larger display copies aren't kept: one is a whole file in memory beside the working file.
const LARGEST: usize = 256 << 20;

#[cfg(test)]
thread_local! {
    static UPDATES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many display copies this thread has made from the one before ([`DisplayBase::update`]).
#[cfg(test)]
pub(crate) fn updates_on_this_thread() -> usize {
    UPDATES.get()
}

/// The last display copy drawn in full. Cheap to clone.
#[derive(Clone, Default)]
pub(crate) struct DisplayBase(Option<Arc<Base>>);

struct Base {
    /// The document it was drawn from, and its form.
    doc: Document,
    form: Form,
    /// The copy as written, or `None` when nothing needed drawing and the document's own file is shown.
    shown: Option<Arc<Vec<u8>>>,
    /// The first object number of the copy's own.
    own: u32,
    /// The catalog and the page tree without its pages: with one of them changed, the copy is drawn in full.
    tree: OnceLock<Option<HashSet<u32>>>,
    /// `None` inside: this document's looks can't be told apart, so it is always drawn in full.
    index: OnceLock<Option<Index>>,
}

/// What the looks of a [`Base`]'s comments and fields depend on, by object number.
struct Index {
    /// The written copy, opened.
    shown: Option<Document>,
    /// What every field's look may depend on.
    form: FormInputs,
    pages: HashMap<u32, ObjRef>,
    /// The page of each `/Annots` array that is an object of its own.
    lists: HashMap<u32, ObjRef>,
    /// The page of each listed annotation.
    listed: HashMap<u32, (ObjRef, ObjRef)>,
    /// The comments whose own appearance dictionary is each object.
    comments: HashMap<u32, Vec<ObjRef>>,
    /// The comments that lack an appearance and may be drawn from more than their own dictionary.
    loose: Vec<ObjRef>,
    /// The widgets whose look each object goes into.
    widgets: HashMap<u32, Vec<ObjRef>>,
    crops: PageCrops,
}

/// A copy of `doc` for drawing into, whose new objects take numbers past those `doc` may still give out, and the first
/// of them. 0 when there is no room past the numbers in use: such a copy can't be updated ([`DisplayBase::update`]).
pub(crate) fn with_room(doc: &Document) -> (Document, u32) {
    let next = doc.clone().add(Object::Null).num;
    if next > LAST_WITH_ROOM {
        return (doc.clone(), 0);
    }
    let own = next + ROOM;
    let mut copy = doc.clone();
    copy.set(ObjRef::new(own, 0), Object::Null);
    (copy, own)
}

/// A document that is written anew as a whole: its copy has other object numbers.
fn rewritten(doc: &Document) -> bool {
    doc.reconstructed() || doc.full_save_required() || doc.encryption_changed() || doc.security().is_some() || doc.output_handler().is_some()
}

impl DisplayBase {
    /// Keep the copy just drawn from `doc`: `shown` as written, its own objects numbered from `own`.
    pub(crate) fn new(doc: &Document, form: &Form, shown: Option<Arc<Vec<u8>>>, own: u32) -> Self {
        if rewritten(doc) || shown.as_ref().is_some_and(|bytes| bytes.len() > LARGEST) {
            return Self(None);
        }
        let base = Arc::new(Base { doc: doc.clone(), form: form.clone(), shown, own, tree: OnceLock::new(), index: OnceLock::new() });
        #[cfg(not(target_arch = "wasm32"))]
        if base.shown.is_some() && doc.object_numbers().len() > MANY_OBJECTS {
            let ahead = Arc::downgrade(&base);
            // Without the thread the first edit waits for the index, as one made within the pause does.
            let _ = std::thread::Builder::new().name("halopdf-looks".into()).spawn(move || {
                std::thread::sleep(PAUSE);
                if let Some(base) = ahead.upgrade() {
                    let _ = crate::guard(|| base.index.get_or_init(|| Index::of(&base)).is_some());
                }
            });
        }
        Self(Some(base))
    }

    /// The display copy of `doc`, whose form is `form`: `None` when it has to be drawn in full, `Some(None)` when nothing
    /// in it needs drawing.
    pub(crate) fn update(
        &self,
        doc: &Document,
        form: &Form,
        comments: &mut AppearanceCache,
        fields: &mut FieldAppearanceCache,
    ) -> Option<Option<Document>> {
        let base = self.0.as_deref()?;
        let same_file = base.doc.source_identity() == doc.source_identity() && base.doc.root() == doc.root() && base.doc.version() == doc.version();
        if !same_file || rewritten(doc) {
            return None;
        }
        let live = doc.object_numbers();
        let changed = changes(&base.doc, doc, &live)?;
        let tree = base.tree.get_or_init(|| page_tree(&base.doc)).as_ref()?;
        if changed.iter().any(|n| *n >= base.own || tree.contains(n)) {
            return None;
        }
        let index = base.index.get_or_init(|| Index::of(base)).as_ref()?;
        if changed.iter().any(|n| index.form.contents.contains(n)) {
            return None;
        }
        // Filling in the first field makes objects of the form's fonts, which changes no look.
        let mut held = changed.iter().filter(|n| index.form.holders.contains(n)).peekable();
        if held.peek().is_some() && (held.any(|n| live.binary_search(n).is_err()) || !same_form_looks(&base.doc, doc)) {
            return None;
        }

        // The comments that may look different, each with its page.
        let mut redrawn: Vec<(ObjRef, ObjRef)> = Vec::new();
        let page_of = |r: ObjRef| index.listed.get(&r.num).map(|(page, _)| (*page, r));
        redrawn.extend(index.loose.iter().filter_map(|r| page_of(*r)));
        let mut added: HashMap<u32, ObjRef> = HashMap::new();
        for n in &changed {
            redrawn.extend(index.listed.get(n));
            redrawn.extend(index.comments.get(n).into_iter().flatten().filter_map(|r| page_of(*r)));
            let page = index.pages.get(n).inspect(|page| debug_assert_eq!(page.num, *n)).or_else(|| index.lists.get(n));
            for (page, r) in page.map_or(Some(Vec::new()), |page| index.newly_listed(&base.doc, doc, *page))? {
                // On two pages: the first one's counts, which only the whole document tells.
                if added.insert(r.num, page).is_some_and(|other| other != page) {
                    return None;
                }
                redrawn.push((page, r));
            }
        }

        // The widgets that may look different: those of the fields that read differently, or that draw from a changed object.
        let mut widgets: HashSet<ObjRef> = changed.iter().filter_map(|n| index.widgets.get(n)).flatten().copied().collect();
        for at in 0..form.len().max(base.form.len()) {
            let (before, now) = (base.form.get(at), form.get(at));
            if !before.zip(now).is_some_and(|(before, now)| before.same_look(now)) {
                widgets.extend(before.into_iter().chain(now).flat_map(|f| f.widgets.iter().map(|w| w.obj)));
            }
        }

        let mut copy = index.shown.clone();
        if let Some(copy) = &mut copy {
            let of_looks = redrawn.iter().map(|(_, r)| r.num).chain(widgets.iter().map(|w| w.num));
            let bring: BTreeSet<u32> = changed.iter().copied().chain(of_looks).collect();
            for n in bring {
                let r = ObjRef::new(n, doc.generation(n));
                if live.binary_search(&n).is_err() {
                    copy.free(r);
                    continue;
                }
                let object = doc.get(r);
                // The file has it and it can't be read.
                if matches!(*object, Object::Null) && !doc.is_edited(n) {
                    return None;
                }
                copy.set(r, (*object).clone());
            }
            *copy.trailer_mut() = doc.trailer().clone();
        }
        draw_missing_appearances(doc, redrawn, &index.crops, comments, &mut copy, || doc.clone());
        draw_missing_field_appearances(form, Some(&widgets), doc, fields, &mut copy, || doc.clone());
        #[cfg(test)]
        UPDATES.set(UPDATES.get() + 1);
        Some(copy)
    }
}

/// The numbers of the objects that differ between `before` and `now`, documents of one file; `live` are `now`'s. `None`
/// when they are many.
fn changes(before: &Document, now: &Document, live: &[u32]) -> Option<Vec<u32>> {
    let edited: BTreeSet<u32> = before.modified_objects().into_iter().chain(now.modified_objects()).collect();
    let differs = |n: &u32| {
        let (a, b) = (ObjRef::new(*n, before.generation(*n)), ObjRef::new(*n, now.generation(*n)));
        // An object that neither changed since is the same allocation in both.
        a != b || before.is_edited(*n) != now.is_edited(*n) || !Arc::ptr_eq(&before.get(a), &now.get(b)) || live.binary_search(n).is_err()
    };
    let mut changed = Vec::new();
    for n in edited.into_iter().filter(differs) {
        if changed.len() == MOST_CHANGES {
            return None;
        }
        changed.push(n);
    }
    Some(changed)
}

/// Whether a page box of `d`, or an entry of one, is an object of its own.
fn boxes_elsewhere(d: &Dict) -> bool {
    [&b"MediaBox"[..], b"CropBox"].iter().filter_map(|key| d.get(key)).any(|value| match value {
        Object::Array(sides) => sides.iter().any(|side| matches!(side, Object::Ref(_))),
        other => matches!(other, Object::Ref(_)),
    })
}

/// The `/Annots` of the page `d`: the array's own reference, if it has one, and its entries that are references.
/// `None` when the array is behind more than one reference.
fn list_of(doc: &Document, d: &Dict) -> Option<(Option<ObjRef>, Vec<ObjRef>)> {
    let entries = |o: &Object| o.as_array().into_iter().flatten().filter_map(Object::as_ref).collect();
    Some(match d.get(b"Annots") {
        None => (None, Vec::new()),
        Some(Object::Ref(r)) => match &*doc.get(*r) {
            Object::Ref(_) => return None,
            array => (Some(*r), entries(array)),
        },
        Some(array) => (None, entries(array)),
    })
}

impl Index {
    fn of(base: &Base) -> Option<Self> {
        let doc = &base.doc;
        let shown = match &base.shown {
            Some(bytes) => {
                let shown = Document::open(bytes.clone()).ok()?;
                if rewritten(&shown) || shown.root() != doc.root() {
                    return None;
                }
                Some(shown)
            }
            None => None,
        };
        let mut index = Index {
            shown,
            form: form_inputs(doc)?,
            pages: HashMap::new(),
            lists: HashMap::new(),
            listed: HashMap::new(),
            comments: HashMap::new(),
            loose: Vec::new(),
            widgets: HashMap::new(),
            crops: PageCrops::default(),
        };
        for page in page_refs(doc).ok()? {
            let held = doc.get_without_piece_info(page);
            let d = held.as_dict()?;
            let (array, entries) = list_of(doc, d)?;
            if boxes_elsewhere(d) || index.pages.insert(page.num, page).is_some() {
                return None;
            }
            // An array or an annotation that several pages share is the first one's.
            if array.is_some_and(|array| index.lists.insert(array.num, page).is_some()) {
                return None;
            }
            for r in entries {
                if index.listed.insert(r.num, (page, r)).is_some() {
                    return None;
                }
                index.comment(doc, r);
            }
        }
        for w in base.form.iter().flat_map(|f| &f.widgets) {
            for n in field_inputs(doc, w.obj)? {
                index.widgets.entry(n).or_default().push(w.obj);
            }
        }
        Some(index)
    }

    /// Notes what the look of the annotation `r` depends on besides itself.
    fn comment(&mut self, doc: &Document, r: ObjRef) {
        let held = doc.get(r);
        let Some(d) = held.as_dict() else { return };
        if matches!(d.name(b"Subtype"), None | Some(b"Link" | b"Widget" | b"Popup")) {
            return;
        }
        if let Some(Object::Ref(ap)) = d.get(b"AP") {
            self.comments.entry(ap.num).or_default().push(r);
        }
        let has_normal = d.get(b"AP").is_some_and(|ap| doc.resolve(ap).as_dict().is_some_and(|ap| ap.contains(b"N")));
        if !has_normal && !draws_from_itself(&held) {
            self.loose.push(r);
        }
    }

    /// The annotations that `page` lists in `now` and no page did in `before`. `None` when the page changed in more than
    /// what it lists and draws, or lists one that another page did.
    fn newly_listed(&self, before: &Document, now: &Document, page: ObjRef) -> Option<Vec<(ObjRef, ObjRef)>> {
        let (old, new) = (before.get(page), now.get(page));
        let (old, new) = (old.as_dict()?, new.as_dict()?);
        let kept = [&b"Type"[..], b"Parent", b"Kids", b"MediaBox", b"CropBox"];
        if kept.iter().any(|key| old.get(key) != new.get(key)) {
            return None;
        }
        let (array, entries) = list_of(now, new)?;
        // The array of another page, or one that some edit gives two pages.
        if array.is_some_and(|array| self.lists.get(&array.num).is_some_and(|of| *of != page)) {
            return None;
        }
        let mut fresh = Vec::new();
        for r in entries {
            match self.listed.get(&r.num) {
                Some((of, _)) if *of == page => {}
                Some(_) => return None,
                None => fresh.push((page, r)),
            }
        }
        Some(fresh)
    }
}

/// The numbers of the catalog, the nodes of the page tree and their `/Kids` arrays, but not of the pages. `None` when a
/// box the pages inherit is an object of its own.
fn page_tree(doc: &Document) -> Option<HashSet<u32>> {
    let root = doc.root()?;
    let mut seen = HashSet::from([root.num]);
    let mut open = vec![doc.get(root).as_dict()?.reference(b"Pages")?];
    while let Some(r) = open.pop() {
        let held = doc.get_without_piece_info(r);
        let Some(d) = held.as_dict() else { continue };
        let Some(kids) = d.get(b"Kids").filter(|_| d.name(b"Type") != Some(b"Page")) else { continue };
        if boxes_elsewhere(d) {
            return None;
        }
        if !seen.insert(r.num) {
            continue;
        }
        let list = match kids {
            Object::Ref(array) => {
                seen.insert(array.num);
                doc.get(*array)
            }
            direct => Arc::new(direct.clone()),
        };
        if matches!(*list, Object::Ref(_)) {
            return None;
        }
        open.extend(list.as_array().into_iter().flatten().filter_map(Object::as_ref));
    }
    Some(seen)
}
