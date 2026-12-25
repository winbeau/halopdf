//! What pages draw with beside their own content, looked through for what can't be read: pictures,
//! drawings kept like pictures, masks, patterns and gradients, fonts and colours, and the appearances
//! of annotations, however deep in one another. Pages share these, so each is told once, with the
//! pages it is on.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use halopdf_cos::{CosError, DecodeBudget, Dict, Document, ObjRef, Object, Stream};

use crate::page_damage::LostAnnotations;
use crate::unread_rest::{self, RestKind, UnreadRest, of_pages};

/// What a part of a page is, as far as the place that names it tells: the object itself can't be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PartKind {
    /// A picture, or a drawing the page places like one.
    Picture,
    /// The transparency mask of a picture or of what is drawn, or the settings that name one.
    Mask,
    /// A pattern or gradient that areas are filled with.
    Fill,
    /// How a comment or form field looks, or something drawn in it.
    Appearance,
    /// The list of what a page or a drawing draws with: pictures, fonts and the rest.
    Resources,
}

/// A part that can't be read, so that pages are shown without it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnreadPart {
    pub kind: PartKind,
    /// The pages it is missing from, 0-based, in order: those that draw it, or if none is seen to,
    /// those that could.
    pub pages: Vec<usize>,
}

/// An object that can't be read, or that this copy of the document was written without.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lost {
    pub(crate) obj: ObjRef,
    /// This copy holds [`STAND_IN`] for it.
    pub(crate) left_out: bool,
}

/// The object a copy for the application's own use has in place of a part of a page that can't be read, so
/// that it still says that something was there. To whoever draws the page, a name in these places is
/// nothing, as an object that can't be read is. Elsewhere it might be taken for something: what no page shows
/// as missing is noted in the catalog instead ([`unread_rest::note`]).
const STAND_IN: &[u8] = b"HaloPDFPartLeftOut";

/// Set to true in the catalog of a document that has [`STAND_IN`]s.
const HAS_STAND_INS: &[u8] = b"HaloPDFPartsLeftOut";

/// Whether `doc` is a copy that was written without something ([`mark`]).
pub(crate) fn marked(doc: &Document) -> bool {
    let holds = |catalog: &Dict| catalog.contains(HAS_STAND_INS) || catalog.contains(unread_rest::NOTED);
    doc.root().is_some_and(|root| doc.get(root).as_dict().is_some_and(holds))
}

/// What an object that a full save of a document comes to, `read` being what was read of it, says of what
/// the new file is without ([`halopdf_cos::look_through_saved`]).
pub(crate) fn lost_at(obj: ObjRef, read: Result<&Object, &CosError>) -> Option<Lost> {
    match read {
        Err(_) => Some(Lost { obj, left_out: false }),
        Ok(o) => stands_in(o).then_some(Lost { obj, left_out: true }),
    }
}

fn stands_in(o: &Object) -> bool {
    matches!(o, Object::Name(name) if name.as_slice() == STAND_IN)
}

/// Everything a file written anew from `doc` would be without, or is without already, wherever it is. The way
/// is the writer's own, so nothing it leaves out is missing here.
pub(crate) fn lost(doc: &Document) -> Vec<Lost> {
    let mut lost = Vec::new();
    // It fails only for more objects than a file can have, and then nothing can be written either.
    let _ = halopdf_cos::look_through_saved(doc, &mut |obj, read| lost.extend(lost_at(obj, read)));
    lost
}

/// Marks in `doc`, a copy about to be written anew, everything it holds and can't be read. Not pages and their
/// content, which are marked where they are missing.
pub(crate) fn mark(doc: &mut Document) -> Result<(), CosError> {
    let mut lost = lost(doc);
    lost.retain(|lost| !lost.left_out);
    let Some(root) = doc.root().filter(|_| !lost.is_empty()) else { return Ok(()) };
    let pages = of_pages(doc);
    let survey = Survey::of(doc);
    let stood_in: HashSet<u32> = survey.drawn().filter(|num| !pages.contains(num)).collect();
    let mut rest = survey.findings().rest;
    let found: HashSet<u32> = survey.objects().collect();
    rest.extend(unread_rest::told(doc, lost.iter().map(|lost| lost.obj.num).filter(|num| !found.contains(num)).collect()));
    for lost in lost.iter().filter(|lost| stood_in.contains(&lost.obj.num)) {
        doc.set(lost.obj, Object::Name(STAND_IN.to_vec()));
    }
    if !stood_in.is_empty() {
        doc.update_dict(root, |catalog| catalog.set(HAS_STAND_INS.to_vec(), Object::Bool(true)))?;
    }
    unread_rest::note(doc, rest)
}

/// Takes the marks out of `doc`, for a file of the user's.
pub(crate) fn unmark(doc: &mut Document) -> Result<(), CosError> {
    let Some(root) = doc.root().filter(|_| marked(doc)) else { return Ok(()) };
    for lost in lost(doc).into_iter().filter(|lost| lost.left_out) {
        doc.free(lost.obj);
    }
    doc.update_dict(root, |catalog| {
        catalog.remove(HAS_STAND_INS);
        catalog.remove(unread_rest::NOTED);
    })
}

/// What an object is looked at as, which decides what it needs in turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Role {
    Resources,
    /// A list of resources, from names to objects of a role.
    Pictures,
    Fills,
    Shadings,
    States,
    Fonts,
    Colours,
    /// An image or form XObject.
    Picture,
    Mask,
    /// A pattern or shading, or what one is made of.
    Fill,
    /// A graphics state parameter dictionary.
    State,
    /// A font, or what one is made of.
    Font,
    /// A colour space, or what one is made of.
    Colour,
    /// An annotation's `/AP`, or an entry of it with so many levels of lists below.
    Look(u8),
}

/// The lists of resources that are looked through.
const LISTS: [(&[u8], Role); 6] = [
    (b"XObject", Role::Pictures),
    (b"Pattern", Role::Fills),
    (b"Shading", Role::Shadings),
    (b"ExtGState", Role::States),
    (b"Font", Role::Fonts),
    (b"ColorSpace", Role::Colours),
];

/// What something found on a page is told as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Told {
    Part(PartKind),
    /// Text and colours stay without it, but look different.
    Rest(RestKind),
    /// It can be read, but its own drawing instructions break off or are garbled: a save keeps it as it is.
    Broken,
}

impl Role {
    fn told(self) -> Told {
        Told::Part(match self {
            Self::Resources | Self::Pictures | Self::Fills | Self::Shadings | Self::States | Self::Fonts | Self::Colours => PartKind::Resources,
            Self::Picture => PartKind::Picture,
            Self::Mask | Self::State => PartKind::Mask,
            Self::Fill => PartKind::Fill,
            Self::Look(_) => PartKind::Appearance,
            Self::Font => return Told::Rest(RestKind::Fonts),
            Self::Colour => return Told::Rest(RestKind::Colours),
        })
    }

    /// Whether `stream` in this role is drawn by instructions of its own.
    fn draws(self, stream: &Stream) -> bool {
        match self {
            Self::Picture | Self::Mask => stream.dict.name(b"Subtype") == Some(b"Form"),
            Self::Look(_) => true,
            Self::Fill => stream.dict.int(b"PatternType") == Some(1),
            _ => false,
        }
    }

    /// What `o` in this role needs in turn, and as what.
    fn needs(self, o: &Object) -> Vec<(Role, &Object)> {
        let dict = match o {
            Object::Dict(d) => d,
            Object::Stream(s) => &s.dict,
            Object::Array(items) if matches!(self, Self::Fill | Self::Font | Self::Colour) => {
                return items.iter().filter(|item| holds(item)).map(|item| (self, item)).collect();
            }
            _ => return Vec::new(),
        };
        let all = |role| dict.iter().map(|(_, value)| (role, value)).collect();
        let named = |keys: &[(&[u8], Role)]| keys.iter().filter_map(|(key, role)| Some((*role, dict.get(key)?))).collect();
        match self {
            Self::Resources => named(&LISTS),
            Self::Pictures => all(Self::Picture),
            Self::Fills | Self::Shadings => all(Self::Fill),
            Self::States => all(Self::State),
            Self::Fonts => all(Self::Font),
            Self::Colours => all(Self::Colour),
            Self::Look(levels @ 1..) if matches!(o, Object::Dict(_)) => all(Self::Look(levels - 1)),
            // `/Mask` may be a list of colours instead, which names nothing.
            Self::Picture | Self::Mask | Self::Look(_) => named(&[
                (b"Resources", Self::Resources),
                (b"SMask", Self::Mask),
                (b"Mask", Self::Mask),
                (b"G", Self::Mask),
                (b"ColorSpace", Self::Colour),
                (b"Group", Self::Colour),
            ]),
            Self::State => named(&[(b"SMask", Self::Mask), (b"Font", Self::Font)]),
            // The glyphs of a font that is drawn by instructions have resources of their own.
            Self::Font => dict
                .iter()
                .filter(|(_, value)| holds(value))
                .map(|(key, value)| (if key == b"Resources" { Self::Resources } else { self }, value))
                .collect(),
            Self::Colour => all(Self::Colour),
            Self::Fill => named(&[
                (b"Resources", Self::Resources),
                (b"Shading", Self::Fill),
                (b"ExtGState", Self::State),
                (b"Function", Self::Fill),
                (b"Functions", Self::Fill),
                (b"ColorSpace", Self::Fill),
            ]),
        }
    }
}

/// Whether `o` may lead to another object.
fn holds(o: &Object) -> bool {
    matches!(o, Object::Ref(_) | Object::Array(_) | Object::Dict(_) | Object::Stream(_))
}

type Key = (Role, u32);

/// What was read of an object: which part is lost with it, and what it needs in turn.
#[derive(Default)]
struct Node {
    lost: Option<usize>,
    next: Vec<Key>,
}

/// Something in the resources of a page that can't be read in full.
struct Entry {
    /// The list and the name the page draws it by; `None` when the list itself can't be read.
    name: Option<(Role, Vec<u8>)>,
    /// Which parts are lost with it, by index.
    parts: Vec<usize>,
}

/// What can't be read of the pages of a document, their content aside.
pub(crate) struct Survey<'a> {
    doc: &'a Document,
    /// What was found, and the number of its object.
    parts: Vec<(u32, Told)>,
    by_object: HashMap<u32, usize>,
    /// Look for drawings whose own instructions can't be read in full, too.
    broken: bool,
    nodes: HashMap<Key, Arc<Node>>,
    /// Lists of resources that pages share, each looked through once.
    lists: HashMap<Key, Arc<Vec<Entry>>>,
    /// The page each was found on, and what is lost through its resources.
    listed: Vec<(usize, Arc<Vec<Entry>>)>,
    /// The pages with annotations drawn with a part.
    annotated: BTreeSet<(usize, usize)>,
    /// Annotations, and lists of them, that can't be read.
    unread: Vec<u32>,
    pub(crate) annotations: Vec<LostAnnotations>,
    /// Looking through annotations: what is found first there belongs to them.
    in_annotation: bool,
}

/// An object a reference leads to, or the number of one that can't be read or was left out.
enum Read {
    Object(Arc<Object>),
    Lost(u32),
}

/// What a [`Survey`] found, for the user.
#[derive(Default)]
pub(crate) struct Findings {
    /// Those on the first pages first.
    pub(crate) parts: Vec<UnreadPart>,
    /// Fonts and colours, each kind once.
    pub(crate) rest: Vec<UnreadRest>,
    /// Pages with a drawing whose own instructions can't be read in full.
    pub(crate) broken: BTreeSet<usize>,
}

impl<'a> Survey<'a> {
    /// What can't be read at all, which a save would lose.
    pub(crate) fn of(doc: &'a Document) -> Self {
        Self::looking(doc, false)
    }

    /// [`Self::of`], and the drawings that can be read only in part. All of them are decoded for it.
    pub(crate) fn with_broken(doc: &'a Document) -> Self {
        Self::looking(doc, true)
    }

    fn looking(doc: &'a Document, broken: bool) -> Self {
        let mut survey = Self {
            doc,
            parts: Vec::new(),
            by_object: HashMap::new(),
            broken,
            nodes: HashMap::new(),
            lists: HashMap::new(),
            listed: Vec::new(),
            annotated: BTreeSet::new(),
            unread: Vec::new(),
            annotations: Vec::new(),
            in_annotation: false,
        };
        let pages = halopdf_model::pages(doc);
        for (page, p) in pages.iter().enumerate() {
            // A page that draws nothing needs nothing to draw with.
            let draws = || p.dict.get(b"Contents").is_some_and(|contents| draws_something(&doc.resolve(contents)));
            if let Some(resources) = p.dict.get(b"Resources").filter(|_| draws()) {
                let found = survey.entries(Role::Resources, resources);
                if !found.is_empty() {
                    survey.listed.push((page, found));
                }
            }
        }
        survey.in_annotation = true;
        for (page, p) in pages.iter().enumerate() {
            if let Some(annotations) = p.dict.get(b"Annots") {
                survey.annotations_of(page, annotations);
            }
        }
        survey
    }

    /// Those of [`Self::objects`] that pages, or comments on them, are shown without.
    pub(crate) fn drawn(&self) -> impl Iterator<Item = u32> + '_ {
        self.parts.iter().filter(|(_, told)| matches!(told, Told::Part(_))).map(|(num, _)| *num).chain(self.unread.iter().copied())
    }

    /// The numbers of the objects found that can't be read or were left out.
    pub(crate) fn objects(&self) -> impl Iterator<Item = u32> + '_ {
        self.parts.iter().filter(|(_, told)| *told != Told::Broken).map(|(num, _)| *num).chain(self.unread.iter().copied())
    }

    /// What was found, with the pages it is on. Decodes the content of pages that could draw
    /// something of it, to see which do.
    pub(crate) fn findings(&self) -> Findings {
        let mut drawn: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); self.parts.len()];
        let mut could = drawn.clone();
        let add = |to: &mut Vec<BTreeSet<usize>>, part: usize, page: usize| {
            if let Some(pages) = to.get_mut(part) {
                pages.insert(page);
            }
        };
        for &(page, part) in &self.annotated {
            add(&mut drawn, part, page);
        }
        let pages = if self.listed.is_empty() { Vec::new() } else { halopdf_model::pages(self.doc) };
        for (page, entries) in &self.listed {
            let names = pages.get(*page).and_then(|p| self.names_drawn(&p.dict));
            for entry in entries.iter() {
                // Of a page that can't be read in full, what it draws isn't known.
                let used = names.as_ref().zip(entry.name.as_ref()).is_none_or(|(names, name)| names.contains(name) || by_default(name));
                for &part in &entry.parts {
                    add(if used { &mut drawn } else { &mut could }, part, *page);
                }
            }
        }
        let mut found = Findings::default();
        let mut looks: BTreeMap<RestKind, BTreeSet<usize>> = BTreeMap::new();
        for ((_, told), (drawn, could)) in self.parts.iter().zip(drawn.into_iter().zip(could)) {
            let pages = if drawn.is_empty() { could } else { drawn };
            match told {
                Told::Part(kind) => found.parts.push(UnreadPart { kind: *kind, pages: pages.into_iter().collect() }),
                Told::Rest(kind) => looks.entry(*kind).or_default().extend(pages),
                Told::Broken => found.broken.extend(pages),
            }
        }
        found.parts.sort_by_key(|part| part.pages.first().copied());
        found.rest = looks.into_iter().map(|(kind, pages)| UnreadRest { kind, pages: pages.into_iter().collect() }).collect();
        found
    }

    /// The names by which the content of `page` draws what its resources list; `None` when the
    /// content can't be read in full.
    fn names_drawn(&self, page: &Dict) -> Option<HashSet<(Role, Vec<u8>)>> {
        let contents = self.doc.resolve(page.get(b"Contents")?);
        let pieces = match &*contents {
            Object::Array(pieces) => pieces.iter().map(|piece| self.doc.resolve(piece)).collect(),
            _ => vec![contents],
        };
        let (mut budget, mut data) = (DecodeBudget::page(), Vec::new());
        for piece in &pieces {
            let Object::Stream(stream) = &**piece else { return None };
            let (piece, damaged) = budget.decode_with_damage(self.doc, stream, usize::MAX).ok()?;
            if damaged || budget.exhausted() {
                return None;
            }
            data.extend_from_slice(&piece);
            data.push(b'\n');
        }
        let names = halopdf_content::ops(&data).filter_map(|op| {
            let list = match op.op.as_slice() {
                b"Do" => Role::Pictures,
                b"sh" => Role::Shadings,
                b"gs" => Role::States,
                b"scn" | b"SCN" => Role::Fills,
                b"cs" | b"CS" => Role::Colours,
                // The size comes after the name.
                b"Tf" => return Some((Role::Fonts, op.operands.first()?.as_name()?.to_vec())),
                _ => return None,
            };
            Some((list, op.operands.last()?.as_name()?.to_vec()))
        });
        Some(names.collect())
    }

    /// What is lost through `resources`, or through one list of them.
    fn entries(&mut self, role: Role, resources: &Object) -> Arc<Vec<Entry>> {
        let key = resources.as_ref().map(|r| (role, r.num));
        if let Some(known) = key.and_then(|key| self.lists.get(&key)) {
            return known.clone();
        }
        let mut found = Vec::new();
        match self.read(resources) {
            Read::Lost(lost) => found.push(Entry { name: None, parts: vec![self.part(lost, role.told())] }),
            Read::Object(o) if role == Role::Resources => {
                for (list, value) in role.needs(&o) {
                    let entries = self.entries(list, value);
                    found.extend(entries.iter().map(|e| Entry { name: e.name.clone(), parts: e.parts.clone() }));
                }
            }
            Read::Object(o) => {
                for ((name, _), listed) in o.as_dict().iter().flat_map(|d| d.iter()).zip(role.needs(&o)) {
                    let parts = self.reached(listed);
                    if !parts.is_empty() {
                        found.push(Entry { name: Some((role, name.clone())), parts });
                    }
                }
            }
        }
        let found = Arc::new(found);
        if let Some(key) = key {
            self.lists.insert(key, found.clone());
        }
        found
    }

    fn annotations_of(&mut self, page: usize, annotations: &Object) {
        let listed = match self.read(annotations) {
            Read::Object(listed) => listed,
            Read::Lost(lost) => {
                self.unread.push(lost);
                self.annotations.push(LostAnnotations { page, count: None });
                return;
            }
        };
        let mut unread = 0usize;
        for entry in listed.as_array().into_iter().flatten() {
            match self.read(entry) {
                Read::Object(annotation) => {
                    let Some(look) = annotation.as_dict().and_then(|d| d.get(b"AP")) else { continue };
                    for part in self.reached((Role::Look(2), look)) {
                        self.annotated.insert((page, part));
                    }
                }
                // Only one that is there and can't be read: entries for deleted ones are common.
                Read::Lost(lost) => {
                    self.unread.push(lost);
                    unread += 1;
                }
            }
        }
        if unread > 0 {
            self.annotations.push(LostAnnotations { page, count: Some(unread) });
        }
    }

    /// The parts that a value in a role can't be drawn without.
    fn reached(&mut self, value: (Role, &Object)) -> Vec<usize> {
        let mut parts = BTreeSet::new();
        let mut pending = refs(vec![value]);
        let mut seen: HashSet<Key> = pending.iter().copied().collect();
        while let Some(key) = pending.pop() {
            let node = self.node(key);
            parts.extend(node.lost);
            pending.extend(node.next.iter().filter(|next| seen.insert(**next)));
        }
        parts.into_iter().collect()
    }

    fn node(&mut self, key: Key) -> Arc<Node> {
        if let Some(known) = self.nodes.get(&key) {
            return known.clone();
        }
        let (role, num) = key;
        let node = Arc::new(match self.read(&Object::Ref(ObjRef::new(num, self.doc.generation(num)))) {
            Read::Lost(lost) => Node { lost: Some(self.part(lost, role.told())), next: Vec::new() },
            Read::Object(o) => {
                let broken = self.broken && matches!(&*o, Object::Stream(stream) if role.draws(stream) && self.breaks_off(stream));
                Node { lost: broken.then(|| self.part(num, Told::Broken)), next: refs(role.needs(&o)) }
            }
        });
        self.nodes.insert(key, node.clone());
        node
    }

    /// The index of object `num` among the parts.
    fn part(&mut self, num: u32, told: Told) -> usize {
        *self.by_object.entry(num).or_insert_with(|| {
            let told = if self.in_annotation && matches!(told, Told::Part(_)) { Told::Part(PartKind::Appearance) } else { told };
            self.parts.push((num, told));
            self.parts.len() - 1
        })
    }

    /// Whether the instructions in `stream` can be read only in part, as [`crate::PageCheck`] tells it of
    /// the content of a page.
    fn breaks_off(&self, stream: &Stream) -> bool {
        let mut budget = DecodeBudget::page();
        let read = budget.decode_with_damage(self.doc, stream, usize::MAX);
        // More than is read of any drawing: too long to judge.
        !budget.exhausted() && read.map_or(true, |(data, damaged)| damaged || halopdf_content::parse(&data).skipped > 0)
    }

    /// Reads what `value` names. Only an object that is there and can't be read is lost: a name for
    /// one that the file doesn't have is common, and mostly one that no page uses.
    fn read(&self, value: &Object) -> Read {
        let mut value = Arc::new(value.clone());
        let mut last = None;
        for _ in 0..32 {
            let Some(r) = Object::as_ref(&value) else { break };
            last = Some(r);
            match self.doc.try_get(r.num) {
                Ok(o) => value = o,
                Err(_) => return Read::Lost(r.num),
            }
        }
        match last {
            Some(r) if stands_in(&value) => Read::Lost(r.num),
            _ => Read::Object(value),
        }
    }
}

/// Whether pages use an entry of their resources without naming it: colour spaces put in place of the plain ones.
fn by_default((list, name): &(Role, Vec<u8>)) -> bool {
    *list == Role::Colours && matches!(name.as_slice(), b"DefaultGray" | b"DefaultRGB" | b"DefaultCMYK")
}

/// Whether `contents`, the `/Contents` of a page, has any piece.
fn draws_something(contents: &Object) -> bool {
    !matches!(contents, Object::Null) && contents.as_array().is_none_or(|pieces| !pieces.is_empty())
}

/// The objects `values` refer to, those within them included.
fn refs(values: Vec<(Role, &Object)>) -> Vec<Key> {
    let (mut found, mut pending) = (Vec::new(), values);
    while let Some((role, value)) = pending.pop() {
        match value.as_ref() {
            Some(r) => found.push((role, r.num)),
            None => pending.extend(role.needs(value)),
        }
    }
    found
}
