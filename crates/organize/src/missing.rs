//! Pages the page tree names and the file can't give: the object of a page, or of a branch of the
//! tree, is damaged. A walk over the pages goes on with the next one, so nothing else shows that
//! there were more.

use std::collections::{HashMap, HashSet};

use halopdf_cos::{Dict, Document, ObjRef, Object};

use crate::{Held, OrganizeError, held};

/// A place in the page tree where pages are missing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gap {
    /// How many pages come before it.
    pub after: usize,
    /// How many are missing there, when the counts kept in the tree tell.
    pub pages: Option<usize>,
    /// This copy of the document was written without them ([`mark_gaps`]).
    pub left_out: bool,
    /// What stands for them in the tree: each entry, and the branch that lists it.
    entries: Vec<(ObjRef, ObjRef)>,
}

/// Where pages of `doc` are missing, in page order.
pub fn gaps(doc: &Document) -> Vec<Gap> {
    Survey::of(doc).map(|survey| survey.gaps).unwrap_or_default()
}

/// The object that [`mark_gaps`] puts in a page tree, `[/HaloPDFMissingPages 3]`, or with null
/// for a number that isn't known. Walks over the pages pass it, since it is no dictionary.
const MARK: &[u8] = b"HaloPDFMissingPages";

/// Whether `o` is a mark, and how many pages it stands for.
fn marked(o: &Object) -> Option<Option<usize>> {
    let [Object::Name(name), pages] = o.as_array()?.as_slice() else { return None };
    (name.as_slice() == MARK).then(|| pages.as_int().and_then(|n| usize::try_from(n).ok()))
}

/// Puts a mark in the page tree for each gap, in place of what can't be read. A copy written anew
/// has nothing for that, and would not show that pages are missing; the mark goes into it, and
/// keeps its place among the pages when they are moved.
pub fn mark_gaps(doc: &mut Document) -> Result<(), OrganizeError> {
    for gap in gaps(doc).into_iter().filter(|gap| !gap.left_out) {
        let pages = gap.pages.and_then(|n| i64::try_from(n).ok()).map_or(Object::Null, Object::Int);
        let mut mark = Some(doc.add(Object::Array(vec![Object::Name(MARK.to_vec()), pages])));
        for (entry, branch) in gap.entries {
            let kids = doc.get(branch).as_dict().and_then(|d| d.get(b"Kids").cloned());
            let Some(kids) = kids else { continue };
            let listed = doc.resolve(&kids);
            let Some(list) = listed.as_array() else { continue };
            let mark = mark.take();
            let list = list.iter().filter_map(|kid| if kid.as_ref() == Some(entry) { mark.map(Object::Ref) } else { Some(kid.clone()) });
            let list = Object::Array(list.collect());
            doc.update_dict(branch, |d| d.set(b"Kids".to_vec(), list))?;
        }
    }
    Ok(())
}

/// Writes the page tree without the gaps that `which` picks, so that a file which is to be without
/// those pages doesn't name them either, and counts only the ones it has.
pub fn drop_gaps(doc: &mut Document, which: impl Fn(&Gap) -> bool) -> Result<(), OrganizeError> {
    let order = crate::walk(doc)?;
    let Some(mut tree) = Survey::of(doc) else { return Ok(()) };
    tree.gaps.retain(|gap| !which(gap));
    let (kids, count) = tree.kids(order.iter().map(|(page, _)| *page));
    crate::lay_out(doc, &order, kids, count)
}

/// How deep a page tree is followed. Real ones are a few levels deep.
const MAX_DEPTH: usize = 64;

/// The page tree as it is written, what can't be read included.
pub(crate) struct Survey<'a> {
    doc: &'a Document,
    seen: HashSet<ObjRef>,
    /// The pages that can be read, in order.
    pages: Vec<ObjRef>,
    pub(crate) gaps: Vec<Gap>,
}

impl<'a> Survey<'a> {
    /// `None` without a page tree, or for one no writer makes, too deep or too large to follow.
    pub(crate) fn of(doc: &'a Document) -> Option<Self> {
        let root = crate::pages_root(doc).ok()?;
        let mut survey = Self { doc, seen: HashSet::from([root]), pages: Vec::new(), gaps: Vec::new() };
        let top = doc.get(root);
        survey.branch(root, top.as_dict()?, 0)?;
        let mut gaps: Vec<Gap> = Vec::new();
        for gap in std::mem::take(&mut survey.gaps) {
            match gaps.last_mut().filter(|last| last.after == gap.after && last.left_out == gap.left_out) {
                Some(last) => {
                    last.pages = last.pages.zip(gap.pages).map(|(a, b)| a.saturating_add(b));
                    last.entries.extend(gap.entries);
                }
                None => gaps.push(gap),
            }
        }
        survey.gaps = gaps;
        Some(survey)
    }

    /// Goes through what `branch`, whose dictionary is `dict`, lists.
    fn branch(&mut self, branch: ObjRef, dict: &Dict, depth: usize) -> Option<()> {
        if depth > MAX_DEPTH {
            return None;
        }
        let count = |d: &Dict| d.get(b"Count").and_then(|c| self.doc.resolve(c).as_int()).and_then(|n| usize::try_from(n).ok());
        let expected = count(dict);
        let kids = dict.get(b"Kids").map(|kids| held(self.doc, kids));
        let kids = match &kids {
            Some(Held::Object(kids)) => kids.as_array(),
            _ => None,
        };
        let Some(kids) = kids else { return Some(()) };
        // The pages the readable entries stand for, and the gaps the others leave here.
        let (mut accounted, mut here, mut none_there) = (0usize, Vec::new(), true);
        for kid in kids {
            let Some(r) = kid.as_ref() else { continue };
            if self.seen.len() >= 1_000_000 {
                return None;
            }
            if !self.seen.insert(r) {
                continue;
            }
            let object = self.doc.get_without_piece_info(r);
            if let Some(d) = object.as_dict() {
                let is_branch = d.name(b"Type") == Some(b"Pages") || (d.contains(b"Kids") && d.name(b"Type") != Some(b"Page"));
                if !is_branch {
                    self.pages.push(r);
                    accounted = accounted.saturating_add(1);
                    continue;
                }
                let expected = count(d);
                // A branch that can be read, but not the list of what is on it.
                if d.get(b"Kids").is_some_and(|kids| matches!(held(self.doc, kids), Held::Lost)) {
                    self.gaps.push(Gap { after: self.pages.len(), pages: expected, left_out: false, entries: vec![(r, branch)] });
                    accounted = accounted.saturating_add(expected.unwrap_or(0));
                    continue;
                }
                let before = self.pages.len();
                self.branch(r, d, depth + 1)?;
                accounted = accounted.saturating_add(expected.unwrap_or(self.pages.len() - before));
                continue;
            }
            match held(self.doc, kid) {
                Held::Nothing => {}
                Held::Object(o) => {
                    if let Some(pages) = marked(&o) {
                        self.gaps.push(Gap { after: self.pages.len(), pages, left_out: true, entries: vec![(r, branch)] });
                        accounted = accounted.saturating_add(pages.unwrap_or(0));
                    }
                }
                Held::Lost => {
                    // An entry for an object the file doesn't have may be left from a page taken out.
                    none_there &= self.doc.try_get(r.num).is_ok();
                    let at = self.gaps.len();
                    match self.gaps.last_mut().filter(|last| here.last() == Some(&(at - 1)) && last.after == self.pages.len()) {
                        Some(last) => last.entries.push((r, branch)),
                        None => {
                            here.push(at);
                            self.gaps.push(Gap { after: self.pages.len(), pages: None, left_out: false, entries: vec![(r, branch)] });
                        }
                    }
                }
            }
        }
        let missing = expected.map(|n| n.saturating_sub(accounted));
        if none_there && missing == Some(0) {
            let mut at = 0;
            self.gaps.retain(|_| {
                at += 1;
                !here.contains(&(at - 1))
            });
            return Some(());
        }
        let entries: usize = here.iter().filter_map(|at| self.gaps.get(*at)).map(|gap| gap.entries.len()).sum();
        let one = here.len() == 1;
        for at in here {
            let Some(gap) = self.gaps.get_mut(at) else { continue };
            // One gap has all that is missing. Several have a page for each entry, if that adds up.
            gap.pages = if one { missing.filter(|n| *n >= entries) } else { missing.filter(|n| *n == entries).map(|_| gap.entries.len()) };
        }
        Some(())
    }

    /// `/Kids` and `/Count` of a page tree with the pages `order` and these gaps, each after the
    /// page it came after, or the last one before that which is still there.
    pub(crate) fn kids(&self, order: impl Iterator<Item = ObjRef> + Clone) -> (Vec<Object>, usize) {
        let kept: HashSet<ObjRef> = if self.gaps.is_empty() { HashSet::new() } else { order.clone().collect() };
        let mut gaps: HashMap<Option<ObjRef>, Vec<Object>> = HashMap::new();
        let mut missing = 0usize;
        for gap in &self.gaps {
            let before = self.pages.get(..gap.after).unwrap_or_default().iter().rev().find(|page| kept.contains(page));
            gaps.entry(before.copied()).or_default().extend(gap.entries.iter().map(|(entry, _)| Object::Ref(*entry)));
            missing = missing.saturating_add(gap.pages.unwrap_or(0));
        }
        let mut kids = gaps.remove(&None).unwrap_or_default();
        let mut pages = 0usize;
        for page in order {
            pages = pages.saturating_add(1);
            kids.push(Object::Ref(page));
            kids.extend(gaps.remove(&Some(page)).unwrap_or_default());
        }
        (kids, pages.saturating_add(missing))
    }
}
