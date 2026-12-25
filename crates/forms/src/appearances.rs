use super::read::{acroform, fields, form};
use super::values::merged_appearance;
use super::{Dict, Document, FieldKind, Form, ObjRef, Object, appearance, name_bytes};

/// Whether the form asks viewers to draw its fields' appearances themselves (`/NeedAppearances`).
pub fn need_appearances(doc: &Document) -> bool {
    acroform(doc).is_some_and(|af| matches!(af.get(b"NeedAppearances").map(|o| doc.resolve(o)).as_deref(), Some(Object::Bool(true))))
}

/// A copy of `doc` in which form fields are drawn the way the file leaves to the viewer, for
/// displaying the document (`None` when no widget needs it). Text and choice fields are drawn from
/// their values: every one when the form sets `/NeedAppearances` (ISO 32000-2 Table 224: the
/// writer left the appearances to the viewer), and otherwise each widget whose normal appearance
/// (`/AP /N`) gives no stream to draw, as typing the value would draw it (#3470). Check boxes and
/// radio buttons with no normal appearance stream for their state (`/AS`; an Off state may have
/// none) are drawn from their `/MK` background, border and caption, and with `/NeedAppearances`
/// every one that has an `/MK` is, over its own appearance; push buttons with none are drawn from
/// their `/MK` and `/BS` (Table 192). `doc` is not changed: saving writes the file as it was.
pub fn with_field_appearances(doc: &Document) -> Option<Document> {
    with_field_appearances_cached(doc, &mut FieldAppearanceCache::default())
}

/// [`with_field_appearances`], reusing the appearances `cache` drew for widgets whose inputs are
/// the same objects as then (see [`FieldAppearanceCache`]).
pub fn with_field_appearances_cached(doc: &Document, cache: &mut FieldAppearanceCache) -> Option<Document> {
    with_appearances_of(&form(doc), doc, cache)
}

/// [`with_field_appearances_cached`] for a `doc` whose form was read already, or that differs from
/// the document it was read from only in what isn't a field (comments drawn for display): reading
/// the form of a long document goes through all of its pages.
pub fn with_appearances_of(form: &Form, doc: &Document, cache: &mut FieldAppearanceCache) -> Option<Document> {
    let mut copy = None;
    draw_missing_field_appearances(form, None, doc, cache, &mut copy, || doc.clone());
    copy
}

/// Draws the fields of `form` that `doc` leaves to the viewer (see [`with_field_appearances`]) in `target`, a copy of
/// `doc` that may show more already; with `only`, no other widgets than those. Nothing to draw leaves `target` as it
/// is, and `copy` makes it when it is `None` and something is drawn.
pub fn draw_missing_field_appearances(
    form: &Form,
    only: Option<&std::collections::HashSet<ObjRef>>,
    doc: &Document,
    cache: &mut FieldAppearanceCache,
    target: &mut Option<Document>,
    mut copy: impl FnMut() -> Document,
) {
    if only.is_some_and(std::collections::HashSet::is_empty) {
        return;
    }
    let all = need_appearances(doc);
    cache.draw_from(shared_inputs(doc));
    for f in form {
        for w in f.widgets.iter().filter(|w| only.is_none_or(|only| only.contains(&w.obj))) {
            let widget = doc.get(w.obj);
            let normal = widget
                .as_dict()
                .and_then(|d| d.get(b"AP"))
                .and_then(|ap| doc.resolve(ap).as_dict().and_then(|ap| ap.get(b"N").map(|n| doc.resolve(n))));
            // A check box or radio button shows the appearance of its state (12.7.5.2.3): `/AS`,
            // else the value when it names this widget's on state (any check box value when the
            // widget names none), else Off. An Off state may go without one (it shows nothing);
            // an on state needs one.
            let state = match f.kind {
                FieldKind::CheckBox | FieldKind::Radio => {
                    let mine = |v: &&String| w.on_state.as_ref().map_or(f.kind == FieldKind::CheckBox, |on| on == *v);
                    let value = f.value.first().filter(|v| !v.is_empty() && v.as_str() != "Off").filter(mine);
                    Some(w.state.clone().or_else(|| value.cloned()).unwrap_or_else(|| "Off".into()))
                }
                _ => None,
            };
            // With /NeedAppearances a check box or radio button that describes its look in /MK is
            // drawn from it (Table 192), its own appearance or not; one without /MK keeps its own.
            let described = || widget.as_dict().and_then(|d| d.get(b"MK")).is_some_and(|mk| doc.resolve(mk).as_dict().is_some());
            let missing = match f.kind {
                FieldKind::Text | FieldKind::Combo | FieldKind::List => all || !shows_stream(doc, normal.as_deref(), w.state.as_deref()),
                FieldKind::PushButton => !shows_stream(doc, normal.as_deref(), w.state.as_deref()),
                FieldKind::CheckBox | FieldKind::Radio => match (normal.as_deref(), state.as_deref()) {
                    _ if all && described() => true,
                    (Some(Object::Stream(_)), _) => false,
                    // An Off state may go without an appearance; an on state needs a stream.
                    (Some(Object::Dict(_)), Some("Off")) => false,
                    (n, s) => !shows_stream(doc, n, s),
                },
                FieldKind::Signature => false,
            };
            if !missing {
                continue;
            }
            let inputs = own_inputs(doc, w.obj).into_iter().map(|r| doc.get(r)).collect::<Vec<_>>();
            let stream = match cache.get(w.obj, &inputs) {
                Some(stream) => stream,
                None => {
                    let stream = match f.kind {
                        FieldKind::CheckBox | FieldKind::Radio => appearance::button_state_shown(doc, f, w, state.as_deref() != Some("Off")),
                        FieldKind::PushButton => appearance::push_button_shown(doc, f, w),
                        _ => appearance::field_appearance_drawn(doc, f, w, &f.value, true).0,
                    };
                    cache.insert(w.obj, inputs, &stream);
                    stream
                }
            };
            let target = target.get_or_insert_with(&mut copy);
            let mut stream = stream;
            // The glyphs of the faces beside its font are streams of their own.
            halopdf_fonts::shaped_text::store_streams(target, &mut stream.dict);
            let ap = target.add(Object::Stream(stream));
            let mut fresh = Dict::new();
            match &state {
                // The drawn look under its state's name, and that state as the widget's own.
                Some(s) => {
                    let mut states = Dict::new();
                    states.set(name_bytes(s), Object::Ref(ap));
                    fresh.set(b"N".to_vec(), Object::Dict(states));
                }
                None => fresh.set(b"N".to_vec(), Object::Ref(ap)),
            }
            // Kept from `doc`: `target` may show another field drawn already, where a damaged file has the two share.
            let apd = merged_appearance(doc, w.obj, &fresh);
            // Fails only when the widget isn't a dictionary; that widget then keeps its own look.
            target
                .update_dict(w.obj, |d| {
                    d.set(b"AP".to_vec(), Object::Dict(apd));
                    if let Some(s) = &state {
                        d.set(b"AS".to_vec(), Object::Name(name_bytes(s)));
                    }
                })
                .ok();
        }
    }
}

/// Whether a widget's normal appearance `normal` (`/AP /N`, resolved) gives a stream to draw: the
/// entry itself when it is a stream, or the stream it names for the appearance state `state`
/// (`/AS`) when it is a subdictionary of states (ISO 32000-2 12.5.5, Table 170), as the renderer
/// picks it. Anything else (no entry, null, a subdictionary without `/AS` or without a stream for
/// that state, a dictionary that only looks like a form XObject) draws nothing.
fn shows_stream(doc: &Document, normal: Option<&Object>, state: Option<&str>) -> bool {
    match (normal, state) {
        (Some(Object::Stream(_)), _) => true,
        (Some(Object::Dict(states)), Some(s)) => states.get(&name_bytes(s)).is_some_and(|a| matches!(doc.resolve(a).as_ref(), Object::Stream(_))),
        _ => false,
    }
}

/// Entries of a field that link it to other objects, or say what it does, rather than how it looks. The drawn
/// appearance itself is no input, and `/Kids` and `/Fields` can be long.
const LINKS: [&[u8]; 5] = [b"Kids", b"Fields", b"P", b"Parent", b"AP"];

/// The objects that entries of `d` refer to and a look may depend on.
fn referred(d: &Dict) -> impl Iterator<Item = ObjRef> {
    d.iter().filter(|(k, _)| !LINKS.contains(&k.as_slice())).filter_map(|(_, v)| v.as_ref())
}

/// The objects the drawn appearance of the widget `w` is built from, apart from [`shared_inputs`]: the widget
/// and the fields above it (value, `/DA`, `/Q`, flags, options, `/MK`, formatting actions), each with the objects its
/// entries refer to (an indirect `/MK` or `/V`). Not the page: a field's rotation is its own `/MK /R`.
fn own_inputs(doc: &Document, w: ObjRef) -> Vec<ObjRef> {
    let mut inputs = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut node = Some(w);
    // The /Parent chain; the seen-set and the cap end a cycle or an absurd depth.
    while let Some(r) = node.filter(|r| seen.insert(*r) && seen.len() <= 64) {
        let obj = doc.get(r);
        node = obj.as_dict().and_then(|d| {
            inputs.extend(referred(d));
            d.reference(b"Parent")
        });
        inputs.push(r);
    }
    inputs
}

/// The objects every field is drawn from: the form dictionary (`/DA`) and the fonts of its `/DR`, each with the objects
/// its entries refer to.
fn shared_inputs(doc: &Document) -> Vec<std::sync::Arc<Object>> {
    let mut inputs = Vec::new();
    let Some(root) = doc.root() else { return inputs };
    let catalog = doc.get(root);
    let form = match catalog.as_dict().and_then(|c| c.reference(b"AcroForm")) {
        Some(r) => doc.get(r),
        None => catalog,
    };
    if let Some(f) = form.as_dict() {
        inputs.extend(referred(f).map(|r| doc.get(r)));
        // The fonts of /DR. An indirect /DR or /Font is listed through the entries that refer to
        // it; a direct one is part of the object that holds it. `held` only finds them: a copy
        // of a direct object is a new one each time, never an input.
        let held = |o: &Object| o.as_ref().map_or_else(|| std::sync::Arc::new(o.clone()), |r| doc.get(r));
        if let Some(dr) = f.get(b"DR").map(held)
            && let Some(dr) = dr.as_dict()
        {
            inputs.extend(referred(dr).map(|r| doc.get(r)));
            if let Some(font) = dr.get(b"Font").map(held)
                && let Some(fonts) = font.as_dict()
            {
                inputs.extend(referred(fonts).map(|r| doc.get(r)));
            }
        }
    }
    inputs.push(form);
    inputs
}

/// The numbers of all objects that what the display copy shows of the widget `w` may depend on, besides those of
/// [`form_inputs`]: the widget, the fields above it and everything they refer to, at any depth; and the appearances it
/// has. `None` when they are many.
pub fn field_inputs(doc: &Document, w: ObjRef) -> Option<Vec<u32>> {
    let mut found = Reach::new(doc, 256);
    for r in own_inputs(doc, w) {
        found.follow(&Object::Ref(r))?;
    }
    // The appearances: which there are and whether they are streams, not what those draw.
    if let Some(ap) = doc.get(w).as_dict().and_then(|d| d.get(b"AP")) {
        let looks = found.step(ap)?;
        for (_, look) in looks.as_dict().into_iter().flat_map(Dict::iter) {
            if let Object::Dict(states) = &*found.step(look)? {
                for (_, state) in states.iter() {
                    found.step(state)?;
                }
            }
        }
    }
    Some(found.seen.into_iter().collect())
}

/// Entries of the form that say nothing of how its fields look.
const NOT_LOOKS: [&[u8]; 4] = [b"Fields", b"CO", b"XFA", b"SigFlags"];

/// The numbers of the objects that all fields' looks may depend on: the form's defaults and resources with everything
/// they refer to. The catalog, which holds the form, is not among them.
#[derive(Default)]
pub struct FormInputs {
    /// The form dictionary, its resources and their list of fonts, those that are objects of their own.
    pub holders: std::collections::HashSet<u32>,
    /// What these refer to, such as the fonts: a drawn field may use them by number.
    pub contents: std::collections::HashSet<u32>,
}

/// `None` when they are many.
pub fn form_inputs(doc: &Document) -> Option<FormInputs> {
    let mut found = Reach::new(doc, 1 << 16);
    let Some(form) = doc.root().and_then(|root| doc.get(root).as_dict().and_then(|c| c.get(b"AcroForm").cloned())) else {
        return Some(FormInputs::default());
    };
    let form = found.step(&form)?;
    if let Some(resources) = form.as_dict().and_then(|d| d.get(b"DR"))
        && let Some(fonts) = found.step(resources)?.as_dict().and_then(|d| d.get(b"Font"))
    {
        found.step(fonts)?;
    }
    let holders = std::mem::take(&mut found.seen);
    for (_, value) in form.as_dict().into_iter().flat_map(Dict::iter).filter(|(k, _)| !NOT_LOOKS.contains(&k.as_slice())) {
        found.follow(value)?;
    }
    let contents = found.seen.difference(&holders).copied().collect();
    Some(FormInputs { holders, contents })
}

/// Whether the forms of `a` and `b` say the same of how all fields look: equal defaults and resources, though one may
/// hold as an object of its own what is written in place in the other (filling in a field does that to its fonts).
pub fn same_form_looks(a: &Document, b: &Document) -> bool {
    /// Values compared before two forms count as different.
    const MOST: usize = 1 << 16;
    let form = |doc: &Document| {
        let mut form = acroform(doc).unwrap_or_default();
        for key in NOT_LOOKS {
            form.remove(key);
        }
        Object::Dict(form)
    };
    let held = |doc: &Document, o: &Object| if matches!(o, Object::Ref(_)) { (*doc.resolve(o)).clone() } else { o.clone() };
    let mut seen = std::collections::HashSet::new();
    let mut open = vec![(form(a), form(b))];
    let mut compared = 0usize;
    while let Some((x, y)) = open.pop() {
        compared += 1;
        if compared > MOST {
            return false;
        }
        // The same two objects again: compared already, or being compared.
        if let (Object::Ref(r), Object::Ref(s)) = (&x, &y)
            && !seen.insert((*r, *s))
        {
            continue;
        }
        let (x, y) = (held(a, &x), held(b, &y));
        let (dx, dy) = match (&x, &y) {
            (Object::Array(xs), Object::Array(ys)) if xs.len() == ys.len() => {
                open.extend(xs.iter().cloned().zip(ys.iter().cloned()));
                continue;
            }
            (Object::Dict(dx), Object::Dict(dy)) => (dx, dy),
            (Object::Stream(sx), Object::Stream(sy)) if sx.raw == sy.raw => (&sx.dict, &sy.dict),
            _ if x == y => continue,
            _ => return false,
        };
        if dx.len() != dy.len() {
            return false;
        }
        for (key, value) in dx.iter() {
            match dy.get(key) {
                Some(other) => open.push((value.clone(), other.clone())),
                None => return false,
            }
        }
    }
    true
}

/// The objects reached from a value, by number.
struct Reach<'a> {
    doc: &'a Document,
    seen: std::collections::HashSet<u32>,
    most: usize,
}

impl<'a> Reach<'a> {
    fn new(doc: &'a Document, most: usize) -> Self {
        Self { doc, seen: std::collections::HashSet::new(), most }
    }

    /// `o`, or the object it refers to, noting the references on the way.
    fn step(&mut self, o: &Object) -> Option<std::sync::Arc<Object>> {
        let mut held = std::sync::Arc::new(o.clone());
        // As many references in a row as the document follows.
        for _ in 0..32 {
            let Some(r) = held.as_ref().as_ref() else { break };
            self.seen.insert(r.num);
            held = self.doc.get(r);
        }
        (self.seen.len() <= self.most).then_some(held)
    }

    /// Notes everything `o` refers to, at any depth. What an entry links to or does is left out.
    fn follow(&mut self, o: &Object) -> Option<()> {
        fn references(o: &Object, out: &mut Vec<ObjRef>) {
            match o {
                Object::Ref(r) => out.push(*r),
                Object::Array(items) => items.iter().for_each(|o| references(o, out)),
                Object::Dict(d) => entries(d, out),
                Object::Stream(s) => entries(&s.dict, out),
                _ => {}
            }
        }
        fn entries(d: &Dict, out: &mut Vec<ObjRef>) {
            for (_, v) in d.iter().filter(|(k, _)| !LINKS.contains(&k.as_slice()) && !matches!(k.as_slice(), b"A" | b"AA")) {
                references(v, out);
            }
        }
        let mut open = Vec::new();
        references(o, &mut open);
        while let Some(r) = open.pop() {
            if self.seen.insert(r.num) {
                if self.seen.len() > self.most {
                    return None;
                }
                references(&self.doc.get(r), &mut open);
            }
        }
        Some(())
    }
}

/// The data of the streams written directly into `d`: an appearance not yet in a document holds its glyphs so.
fn held_bytes(d: &Dict) -> usize {
    d.iter()
        .map(|(_, o)| match o {
            Object::Stream(s) => s.raw.len(),
            Object::Dict(d) => held_bytes(d),
            _ => 0,
        })
        .sum()
}

fn same_objects(a: &[std::sync::Arc<Object>], b: &[std::sync::Arc<Object>]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| std::sync::Arc::ptr_eq(a, b))
}

/// Field appearances drawn for the display copy ([`with_field_appearances_cached`]), so a refresh
/// redraws only the widgets whose inputs changed: a form that leaves every appearance to the
/// viewer otherwise redrew all of its fields on each keystroke in any one of them (#3470). An
/// entry holds the input objects it was drawn from and is used only while each is still the same
/// object (`Arc::ptr_eq`); the document replaces an object it edits, so a changed input is a
/// miss, never a stale hit.
#[derive(Clone, Debug, Default)]
pub struct FieldAppearanceCache {
    /// What all entries were drawn from besides their own inputs ([`shared_inputs`]).
    shared: Vec<std::sync::Arc<Object>>,
    entries: std::collections::HashMap<ObjRef, (Vec<std::sync::Arc<Object>>, halopdf_cos::Stream)>,
    bytes: usize,
    hits: u64,
    builds: u64,
}

impl FieldAppearanceCache {
    /// Cached appearance data restarts past this instead of growing without bound.
    const MAX_BYTES: usize = 64 << 20;

    /// Forget every entry.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// From here on fields are drawn from `shared` besides their own inputs: entries drawn from anything else go.
    fn draw_from(&mut self, shared: Vec<std::sync::Arc<Object>>) {
        if !same_objects(&self.shared, &shared) {
            self.entries.clear();
            self.bytes = 0;
            self.shared = shared;
        }
    }

    fn get(&mut self, w: ObjRef, inputs: &[std::sync::Arc<Object>]) -> Option<halopdf_cos::Stream> {
        let (from, stream) = self.entries.get(&w)?;
        if !same_objects(from, inputs) {
            return None;
        }
        self.hits += 1;
        Some(stream.clone())
    }

    fn insert(&mut self, w: ObjRef, inputs: Vec<std::sync::Arc<Object>>, stream: &halopdf_cos::Stream) {
        self.builds += 1;
        let bytes = held_bytes(&stream.dict).saturating_add(stream.raw.len());
        if self.bytes.saturating_add(bytes) > Self::MAX_BYTES {
            self.entries.clear();
            self.bytes = 0;
        }
        self.bytes = self.bytes.saturating_add(bytes);
        if let Some((_, old)) = self.entries.insert(w, (inputs, stream.clone())) {
            self.bytes = self.bytes.saturating_sub(held_bytes(&old.dict).saturating_add(old.raw.len()));
        }
    }

    /// Cache hits so far (reused appearances); for tests.
    pub fn hits(&self) -> u64 {
        self.hits
    }

    /// Appearances drawn so far; for tests.
    pub fn builds(&self) -> u64 {
        self.builds
    }
}

/// The most each filter stage of the XMP metadata stream may decode for its PDF/A declaration to
/// be read, the cap preflight's Standards panel reads it with: past it, metadata declares nothing
/// there either.
pub(crate) const MAX_XMP_BYTES: usize = 8 << 20;

/// Whether the document's XMP metadata declares PDF/A conformance (the bytes `pdfaid:part`).
/// Metadata a filter stage of which decodes past [`MAX_XMP_BYTES`] doesn't.
pub fn declares_pdfa(doc: &Document) -> bool {
    let Some(root) = doc.root() else { return false };
    let Some(m) = doc.get(root).as_dict().and_then(|c| c.get(b"Metadata").cloned()) else { return false };
    let m = doc.resolve(&m);
    match &*m {
        // Not a `DecodeBudget`, which counts every stage against one allowance: preflight bounds
        // each stage, and the two must agree on metadata stored through a chain of filters.
        // `/DecodeParms` is read only when direct, as preflight and organize read metadata too:
        // PDF/A asks for it unfiltered, so only a file that breaks that reaches parameters here,
        // and the readers go to `with_direct_parms` together or they disagree.
        Object::Stream(s) => s.decoded_within(MAX_XMP_BYTES).is_ok_and(|b| b.windows(11).any(|w| w == b"pdfaid:part")),
        _ => false,
    }
}

/// Every field with a widget whose appearance HaloPDF drew with `?` for a character its font
/// can't hold (`halopdf_fonts::UNDRAWN_MARK`): the field's name and that character, once per
/// field.
pub fn undrawn_fields(doc: &Document) -> Vec<(String, char)> {
    fields(doc)
        .into_iter()
        .filter_map(|f| {
            let c = f.widgets.iter().find_map(|w| doc.get(w.obj).as_dict().and_then(halopdf_fonts::undrawn_mark))?;
            Some((f.name, c))
        })
        .collect()
}
