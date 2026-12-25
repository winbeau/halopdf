//! Writes down what names stand for where a file leaves it to two resource dictionaries.
//!
//! A form without `/Resources` that another form draws takes a name from that form's, and else from the page's
//! (`halopdf_model::resources`). Work that goes by one dictionary at a time would miss the page's: redaction rewrites content with
//! its dictionary, takes out what that content no longer draws and looks through the document for what still names a removed image,
//! and printing makes a page a form on another page. So before such work [`settle`] gives each of these forms what it takes from
//! the second dictionary, and each page whose own is empty the pictures of the page tree that it draws with. Nothing is drawn
//! differently, and a document that has none of these is left as it is.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use halopdf_cos::{CosError, DecodeBudget, Dict, Document, ObjRef, Object, Stream};

use crate::{Op, ops};

/// Why [`settle`] can't say what a name stands for.
#[derive(Debug, PartialEq)]
pub enum Unsettled {
    /// The forms that a page draws are more than one page may read.
    ReadLimit(CosError),
    /// A page (0-based) draws a form that takes a name from the page's resources, and it is not what it is on another page.
    Differs {
        page: usize,
    },
    /// A tagged form draws with the resources of more than one other form.
    Tagged,
    /// There are more forms than can be followed.
    TooMany,
    Cos(CosError),
}

impl std::fmt::Display for Unsettled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ReadLimit(error) => write!(f, "the forms a page draws are more than one page may read ({error})"),
            Self::Differs { page } => {
                write!(
                    f,
                    "page {} draws a form that takes a name from the page's resources, where it is not what it is on another page",
                    page.saturating_add(1)
                )
            }
            Self::Tagged => f.write_str("a tagged form draws with the resources of more than one other form"),
            Self::TooMany => f.write_str("the forms the document's pages draw are more than can be followed"),
            Self::Cos(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Unsettled {}

impl From<CosError> for Unsettled {
    fn from(error: CosError) -> Self {
        Self::Cos(error)
    }
}

/// A kind of name, which is its category in a resource dictionary, and the name.
type Use = (&'static [u8], Vec<u8>);

/// The most objects one pass follows, as for the other walks of the document's resources.
const MAX_VISITS: usize = 1_000_000;

fn named(doc: &Document, dict: &Dict, key: &[u8], name: &[u8]) -> bool {
    dict.get(key).is_some_and(|value| doc.resolve(value).as_name() == Some(name))
}

fn entries(doc: &Document, resources: &Dict, kind: &[u8]) -> Dict {
    resources.get(kind).and_then(|names| doc.resolve(names).as_dict().cloned()).unwrap_or_default()
}

/// What `name` is in `resources`, unless it is said to be null or is an object the file does not have.
fn listed(doc: &Document, resources: &Dict, kind: &[u8], name: &[u8]) -> Option<Object> {
    let names = resources.get(kind).map(|names| doc.resolve(names))?;
    names.as_dict()?.get(name).filter(|value| !matches!(&*doc.resolve(value), Object::Null)).cloned()
}

/// The glyph procedures of a Type 3 font that draw with the resources of the text they show in: neither they nor it have any.
fn borrowing_glyphs(doc: &Document, font: &Object) -> Vec<ObjRef> {
    let font = doc.resolve(font);
    let Some(font) = font.as_dict().filter(|font| named(doc, font, b"Subtype", b"Type3")) else { return Vec::new() };
    let own = |dict: &Dict| dict.get(b"Resources").is_some_and(|own| doc.resolve(own).as_dict().is_some());
    if own(font) {
        return Vec::new();
    }
    let glyphs = entries(doc, font, b"CharProcs");
    glyphs.iter().filter_map(|(_, glyph)| glyph.as_ref()).filter(|r| matches!(&*doc.get(*r), Object::Stream(s) if !own(&s.dict))).collect()
}

/// The group a graphics state's soft mask draws.
fn mask_group(doc: &Document, state: &Object) -> Option<ObjRef> {
    let mask = doc.resolve(doc.resolve(state).as_dict()?.get(b"SMask")?);
    mask.as_dict()?.reference(b"G")
}

/// Whether the form or soft mask group at `r` has no `/Resources`, so that it draws with those of what draws it. An entry that is
/// no dictionary gives it none, as the renderer reads it, and nothing is lent to it.
fn borrows(doc: &Document, r: ObjRef) -> bool {
    matches!(&*doc.resolve(&Object::Ref(r)), Object::Stream(s) if halopdf_model::resources::entry(doc, &s.dict).is_none())
}

/// The resources of its own that the object at `r` has.
fn own(doc: &Document, r: ObjRef) -> Option<Dict> {
    let object = doc.resolve(&Object::Ref(r));
    doc.resolve(object.as_dict()?.get(b"Resources")?).as_dict().cloned()
}

/// What a resource dictionary leads to.
#[derive(Default)]
struct Reach {
    /// Forms and mask groups without resources: they draw with these.
    borrowers: Vec<ObjRef>,
    /// What draws with a dictionary of its own: forms, mask groups, patterns, Type 3 fonts and their glyphs.
    owners: Vec<(ObjRef, Dict)>,
}

impl Reach {
    fn add(&mut self, doc: &Document, r: ObjRef) {
        match own(doc, r) {
            Some(own) => self.owners.push((r, own)),
            None if borrows(doc, r) => self.borrowers.push(r),
            None => {}
        }
    }

    fn of(doc: &Document, resources: &Dict) -> Self {
        let mut found = Self::default();
        for (_, x) in entries(doc, resources, b"XObject").iter() {
            if matches!(&*doc.resolve(x), Object::Stream(s) if named(doc, &s.dict, b"Subtype", b"Form")) {
                x.as_ref().into_iter().for_each(|r| found.add(doc, r));
            }
        }
        for (_, state) in entries(doc, resources, b"ExtGState").iter() {
            mask_group(doc, state).into_iter().for_each(|r| found.add(doc, r));
        }
        // These never draw with what a form would be lent: a pattern has only its own, and a glyph has the font's or those of the
        // text it is shown in.
        let mut alone: Vec<ObjRef> = Vec::new();
        for (_, pattern) in entries(doc, resources, b"Pattern").iter() {
            if matches!(&*doc.resolve(pattern), Object::Stream(_)) {
                alone.extend(pattern.as_ref());
            }
        }
        for (_, font) in entries(doc, resources, b"Font").iter() {
            let object = doc.resolve(font);
            if let Some(dict) = object.as_dict().filter(|font| named(doc, font, b"Subtype", b"Type3")) {
                alone.extend(font.as_ref());
                alone.extend(entries(doc, dict, b"CharProcs").iter().filter_map(|(_, glyph)| glyph.as_ref()));
            }
        }
        found.owners.extend(alone.into_iter().filter_map(|r| Some((r, own(doc, r)?))));
        found
    }
}

/// The document's streams as read for names.
struct Names<'a> {
    doc: &'a Document,
    read: HashMap<ObjRef, Rc<HashSet<Use>>>,
    budget: DecodeBudget,
}

impl Names<'_> {
    /// The names `op` uses.
    fn of(op: &Op, uses: &mut HashSet<Use>) {
        let mut add = |kind: &'static [u8], name: Option<&[u8]>| {
            if let Some(name) = name {
                uses.insert((kind, name.to_vec()));
            }
        };
        match op.op.as_slice() {
            b"Do" => add(b"XObject", op.last_name()),
            b"gs" => add(b"ExtGState", op.last_name()),
            b"Tf" => add(b"Font", op.name_back(1)),
            b"cs" | b"CS" => add(b"ColorSpace", op.last_name()),
            b"scn" | b"SCN" => add(b"Pattern", op.last_name()),
            b"sh" => add(b"Shading", op.last_name()),
            b"BDC" | b"DP" => add(b"Properties", op.last_name()),
            _ => {}
        }
        if let Some((image, _)) = &op.inline {
            add(b"ColorSpace", image.name(b"CS").or_else(|| image.name(b"ColorSpace")));
        }
    }

    /// The names the stream `r` uses. One that can't be decoded draws nothing; one past what is left to read is refused.
    fn stream(&mut self, r: ObjRef) -> Result<Rc<HashSet<Use>>, CosError> {
        if let Some(uses) = self.read.get(&r) {
            return Ok(uses.clone());
        }
        let mut uses = HashSet::new();
        if let Object::Stream(s) = &*self.doc.resolve(&Object::Ref(r)) {
            let refused = self.budget.refused();
            match self.budget.decode(&self.doc.with_direct_parms(s)) {
                Ok(data) => ops(&data).for_each(|op| Self::of(&op, &mut uses)),
                Err(error) if self.budget.refused() > refused => return Err(error),
                Err(_) => {}
            }
        }
        let uses = Rc::new(uses);
        self.read.insert(r, uses.clone());
        Ok(uses)
    }

    /// The names that `borrower` uses and all without resources that it draws in turn, where `meaning` says what a name is.
    fn all(&mut self, borrower: ObjRef, meaning: impl Fn(&Use) -> Option<Object>) -> Result<HashSet<Use>, CosError> {
        let doc = self.doc;
        let mut found: HashSet<Use> = HashSet::new();
        let mut read: HashSet<ObjRef> = HashSet::new();
        let mut fresh: Vec<Use> = Vec::new();
        let mut streams = vec![borrower];
        while let Some(next) = streams.pop() {
            if read.insert(next) {
                fresh.extend(self.stream(next)?.iter().filter(|name| !found.contains(*name)).cloned());
            }
            while let Some(name) = fresh.pop() {
                if !found.insert(name.clone()) {
                    continue;
                }
                let Some(value) = meaning(&name) else { continue };
                match name.0 {
                    b"XObject" => {
                        let form = matches!(&*doc.resolve(&value), Object::Stream(s) if named(doc, &s.dict, b"Subtype", b"Form"));
                        streams.extend(value.as_ref().filter(|r| form && borrows(doc, *r)));
                    }
                    b"Font" => streams.extend(borrowing_glyphs(doc, &value)),
                    b"ExtGState" => {
                        streams.extend(mask_group(doc, &value).filter(|r| borrows(doc, *r)));
                        let font = doc.resolve(&value).as_dict().and_then(|state| state.get(b"Font")).map(|font| doc.resolve(font));
                        if let Some(font) = font.as_deref().and_then(Object::as_array).and_then(|font| font.first()) {
                            streams.extend(borrowing_glyphs(doc, font));
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(found)
    }
}

/// `own` with those of `uses` that are something else, or nothing, in it than `all` says. `None` when there are none.
fn with_uses(doc: &Document, own: &Dict, all: &Dict, uses: &HashSet<Use>) -> Option<Dict> {
    let mut uses: Vec<&Use> = uses.iter().collect();
    uses.sort_unstable();
    let mut settled = None;
    for (kind, name) in uses {
        let Some(value) = listed(doc, all, kind, name) else { continue };
        if listed(doc, own, kind, name).as_ref() == Some(&value) {
            continue;
        }
        let settled = settled.get_or_insert_with(|| own.clone());
        let mut names = entries(doc, settled, kind);
        names.set(name.clone(), value);
        settled.set(kind.to_vec(), Object::Dict(names));
    }
    settled
}

/// The appearance streams that a page's annotations can show: each of the normal, rollover and down appearance is one, or a
/// dictionary of them by state (ISO 32000-2 §12.5.5).
fn appearances(doc: &Document, page: &Dict) -> Vec<ObjRef> {
    let mut streams = Vec::new();
    let annotations = page.get(b"Annots").map(|annotations| doc.resolve(annotations));
    for annotation in annotations.as_deref().and_then(Object::as_array).into_iter().flatten() {
        let looks = doc.resolve(annotation).as_dict().map(|annotation| entries(doc, annotation, b"AP")).unwrap_or_default();
        for look in [b"N", b"R", b"D"].into_iter().filter_map(|key| looks.get(key)) {
            match &*doc.resolve(look) {
                Object::Dict(states) => streams.extend(states.iter().filter_map(|(_, state)| state.as_ref())),
                _ => streams.extend(look.as_ref()),
            }
        }
    }
    streams
}

/// The `/Resources` entry nearest to `page`: its own, or that of a page-tree node above it.
fn nearest(doc: &Document, page: ObjRef) -> Option<Object> {
    let mut at = Some(page);
    let mut seen = HashSet::new();
    while let Some(r) = at.filter(|r| seen.insert(*r)) {
        let node = doc.get(r);
        let node = node.as_dict()?;
        if let Some(resources) = node.get(b"Resources") {
            return Some(resources.clone());
        }
        at = node.reference(b"Parent");
    }
    None
}

/// Gives every page for which the entry nearest to it is empty, or no dictionary, the resources it draws with instead.
fn settle_pages(doc: &mut Document) -> Result<(), CosError> {
    for page in halopdf_model::pages(doc) {
        let Some(resources) = page.dict.get(b"Resources") else { continue };
        if nearest(doc, page.obj).is_some_and(|nearest| nearest != *resources) {
            doc.update_dict(page.obj, |d| d.set(b"Resources".to_vec(), resources.clone()))?;
        }
    }
    Ok(())
}

/// What draws `borrower`: an owner of resources, or `None` for a page.
type Lender = Option<ObjRef>;

/// Gives every form without resources that another form draws the names it takes from the page, for those that `only` some pages
/// draw, or all.
fn settle_forms(doc: &mut Document, only: Option<&[usize]>) -> Result<(), Unsettled> {
    let mut pages = halopdf_model::pages(doc);
    if let Some(only) = only {
        let mut at = 0..;
        pages.retain(|_| at.next().is_some_and(|at| only.contains(&at)));
    }
    let resources: Vec<Dict> =
        pages.iter().map(|page| page.dict.get(b"Resources").and_then(|r| doc.resolve(r).as_dict().cloned()).unwrap_or_default()).collect();
    // What each dictionary leads to, those of all pages first: most documents have no such form, and end here.
    let mut reached: HashMap<ObjRef, (Dict, Reach)> = HashMap::new();
    let mut shared: HashMap<ObjRef, Rc<Reach>> = HashMap::new();
    let mut roots: Vec<[Rc<Reach>; 2]> = Vec::new();
    for (page, resources) in pages.iter().zip(&resources) {
        // Pages often share one dictionary.
        let held = page.dict.get(b"Resources").and_then(Object::as_ref);
        let drawn_by_page = held.and_then(|r| shared.get(&r).cloned()).unwrap_or_else(|| Rc::new(Reach::of(doc, resources)));
        shared.extend(held.map(|r| (r, drawn_by_page.clone())));
        let mut looks = Reach::default();
        appearances(doc, &page.dict).into_iter().for_each(|r| looks.add(doc, r));
        roots.push([drawn_by_page, Rc::new(looks)]);
    }
    let mut pending: Vec<(ObjRef, Dict)> = Vec::new();
    let mut lending = false;
    for root in roots.iter().flatten() {
        pending.extend(root.owners.iter().filter(|(r, _)| !reached.contains_key(r)).cloned());
        while let Some((r, own)) = pending.pop() {
            if reached.contains_key(&r) {
                continue;
            }
            if reached.len() >= MAX_VISITS {
                return Err(Unsettled::TooMany);
            }
            let found = Reach::of(doc, &own);
            lending |= !found.borrowers.is_empty();
            pending.extend(found.owners.iter().filter(|(r, _)| !reached.contains_key(r)).cloned());
            reached.insert(r, (own, found));
        }
    }
    if !lending {
        return Ok(());
    }

    // What each borrower draws with, for each that lends to it. `None` while that is all it needs.
    let mut lent: HashMap<(ObjRef, ObjRef), Option<Dict>> = HashMap::new();
    let mut lenders: HashMap<ObjRef, HashSet<Lender>> = HashMap::new();
    let mut names = Names { doc, read: HashMap::new(), budget: DecodeBudget::page() };
    let mut visits = 0usize;
    for (index, (root, page)) in roots.iter().zip(&resources).enumerate() {
        // Each stream is read once, for the first page that draws it.
        names.budget = DecodeBudget::page();
        for r in root.iter().flat_map(|root| &root.borrowers) {
            lenders.entry(*r).or_default().insert(None);
        }
        let mut seen: HashSet<ObjRef> = HashSet::new();
        let mut next: Vec<ObjRef> = root.iter().flat_map(|root| &root.owners).map(|(r, _)| *r).collect();
        while let Some(owner) = next.pop() {
            if !seen.insert(owner) {
                continue;
            }
            visits += 1;
            if visits > MAX_VISITS {
                return Err(Unsettled::TooMany);
            }
            let Some((own, found)) = reached.get(&owner) else { continue };
            next.extend(found.owners.iter().map(|(r, _)| *r));
            if found.borrowers.is_empty() {
                continue;
            }
            let all = halopdf_model::resources::lent(doc, own, page);
            for &borrower in &found.borrowers {
                lenders.entry(borrower).or_default().insert(Some(owner));
                let needed = match &all {
                    Some(all) => {
                        let uses = names.all(borrower, |(kind, name)| listed(doc, all, kind, name));
                        with_uses(doc, own, all, &uses.map_err(Unsettled::ReadLimit)?)
                    }
                    None => None,
                };
                let before = lent.entry((owner, borrower)).or_insert_with(|| needed.clone());
                if *before != needed {
                    return Err(Unsettled::Differs { page: only.and_then(|only| only.get(index).copied()).unwrap_or(index) });
                }
            }
        }
    }

    let mut changes: Vec<((ObjRef, ObjRef), Dict)> = lent.iter().filter_map(|(key, needed)| Some((*key, needed.clone()?))).collect();
    changes.sort_unstable_by_key(|(key, _)| *key);
    for ((owner, borrower), settled) in changes {
        // The only thing that draws it, or all that do need the same.
        let alone = lenders.get(&borrower).is_some_and(|all| {
            all.iter().all(|lender| lender.and_then(|lender| lent.get(&(lender, borrower))).and_then(Option::as_ref) == Some(&settled))
        });
        if alone {
            doc.update_dict(borrower, |d| d.set(b"Resources".to_vec(), Object::Dict(settled)))?;
            continue;
        }
        let Object::Stream(mut copy) = (*doc.resolve(&Object::Ref(borrower))).clone() else { continue };
        // Its tags name the form itself, not a copy.
        if copy.dict.contains(b"StructParents") || copy.dict.contains(b"StructParent") {
            return Err(Unsettled::Tagged);
        }
        copy.dict.set(b"Resources".to_vec(), Object::Dict(settled));
        point_to_copy(doc, owner, borrower, copy)?;
    }
    Ok(())
}

/// Makes `owner` draw `copy` where its resources name `borrower`.
fn point_to_copy(doc: &mut Document, owner: ObjRef, borrower: ObjRef, copy: Stream) -> Result<(), Unsettled> {
    let held = doc.get(owner);
    let Some(mut own) = held.as_dict().and_then(|d| d.get(b"Resources")).and_then(|own| doc.resolve(own).as_dict().cloned()) else { return Ok(()) };
    let copy = Object::Ref(doc.add(Object::Stream(copy)));
    let mut forms = entries(doc, &own, b"XObject");
    let named: Vec<Vec<u8>> = forms.iter().filter(|(_, x)| x.as_ref() == Some(borrower)).map(|(name, _)| name.clone()).collect();
    if !named.is_empty() {
        for name in named {
            forms.set(name, copy.clone());
        }
        own.set(b"XObject".to_vec(), Object::Dict(forms));
    }
    let mut states = entries(doc, &own, b"ExtGState");
    let masked: Vec<(Vec<u8>, Object)> =
        states.iter().filter(|(_, state)| mask_group(doc, state) == Some(borrower)).map(|(name, state)| (name.clone(), state.clone())).collect();
    if !masked.is_empty() {
        for (name, state) in masked {
            let Some(mut state) = doc.resolve(&state).as_dict().cloned() else { continue };
            let mut mask = entries(doc, &state, b"SMask");
            mask.set(b"G".to_vec(), copy.clone());
            state.set(b"SMask".to_vec(), Object::Dict(mask));
            states.set(name, Object::Dict(state));
        }
        own.set(b"ExtGState".to_vec(), Object::Dict(states));
    }
    // A dictionary of this owner's alone: its resources may be an object that others use too.
    doc.update_dict(owner, |d| d.set(b"Resources".to_vec(), Object::Dict(own)))?;
    Ok(())
}

/// Gives each page and form of `doc` that draws with two resource dictionaries one that has all the names it uses (see the module).
/// With `only` some pages (0-based, ascending), the forms they draw are settled for them: the document may then not be used for
/// the others.
///
/// # Errors
///
/// When a form would need more than one meaning of a name, or the forms are more than can be read. `doc` may then be settled in
/// part, which draws nothing differently either.
pub fn settle(doc: &mut Document, only: Option<&[usize]>) -> Result<(), Unsettled> {
    settle_pages(doc)?;
    settle_forms(doc, only)
}
