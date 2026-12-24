//! A document's comments as one reading listed them, shared, with where each is at hand.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use super::model::{Annotation, group_primaries, thread_tops};

/// The comments of a document as one reading listed them. The list never changes: an edited document has another one,
/// so what is worked out from it holds as long as it is [the same](Self::same). A clone is the same list.
///
/// What is asked again and again (the comments of a page, the one with a given place, the comment a reply is about) is
/// looked up in indexes, each made when first asked for: a document can have tens of thousands of comments, and the page
/// view asks every frame.
#[derive(Clone, Default)]
pub struct Annotations(Arc<Listing>);

#[derive(Default)]
struct Listing {
    all: Vec<Annotation>,
    /// Each page's comments, as positions in `all`, ascending.
    pages: OnceLock<HashMap<usize, Vec<usize>>>,
    groups: OnceLock<Groups>,
    tops: OnceLock<HashMap<(usize, usize), (usize, usize)>>,
    /// The annotations whose `/IRT` points at each place, as positions in `all`, ascending.
    replies: OnceLock<HashMap<(usize, usize), Vec<usize>>>,
    counts: OnceLock<(usize, usize)>,
}

/// The groups (`/RT /Group`) of a list, by position.
#[derive(Default)]
struct Groups {
    /// [`group_primaries`].
    primaries: Vec<Option<usize>>,
    /// The subordinates of each primary, ascending.
    members: HashMap<usize, Vec<usize>>,
}

impl Annotations {
    /// Whether this is the same list as `other`, not only an equal one.
    pub fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// The comments of `page` (0-based) in the order of the list, each with its position in it.
    pub fn on_page(&self, page: usize) -> impl DoubleEndedIterator<Item = (usize, &Annotation)> {
        let pages = self.0.pages.get_or_init(|| {
            let mut pages: HashMap<usize, Vec<usize>> = HashMap::new();
            for (i, a) in self.0.all.iter().enumerate() {
                pages.entry(a.page).or_default().push(i);
            }
            pages
        });
        pages.get(&page).into_iter().flatten().filter_map(|&i| Some((i, self.0.all.get(i)?)))
    }

    /// The annotation at `index` of `page`'s `/Annots`: the first listed, should a list name a place twice.
    pub fn at(&self, (page, index): (usize, usize)) -> Option<&Annotation> {
        self.on_page(page).map(|(_, a)| a).find(|a| a.index == index)
    }

    /// For each annotation of the list, the position of the primary of the group it is a subordinate of
    /// ([`group_primaries`]).
    pub fn primaries(&self) -> &[Option<usize>] {
        &self.groups().primaries
    }

    /// The subordinates of the group whose primary is at `position`, in the order of the list.
    pub fn members(&self, position: usize) -> impl Iterator<Item = &Annotation> {
        self.groups().members.get(&position).into_iter().flatten().filter_map(|&i| self.0.all.get(i))
    }

    fn groups(&self) -> &Groups {
        self.0.groups.get_or_init(|| {
            let primaries = group_primaries(&self.0.all);
            let mut members: HashMap<usize, Vec<usize>> = HashMap::new();
            for (i, primary) in primaries.iter().enumerate() {
                if let Some(primary) = primary {
                    members.entry(*primary).or_default().push(i);
                }
            }
            Groups { primaries, members }
        })
    }

    /// What names `a` as its parent, replies, states and group subordinates alike, in the order of the list
    /// ([`Annotation::replies_to`]).
    pub fn replies_to(&self, a: &Annotation) -> impl Iterator<Item = &Annotation> {
        let replies = self.0.replies.get_or_init(|| {
            let mut replies: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
            for (i, a) in self.0.all.iter().enumerate() {
                if let Some(parent) = a.parent {
                    replies.entry(parent).or_default().push(i);
                }
            }
            replies
        });
        replies.get(&(a.page, a.index)).into_iter().flatten().filter_map(|&i| self.0.all.get(i))
    }

    /// How many comments there are, and how many replies to them at any depth: status changes, checkmarks and group
    /// subordinates (part of their comment) are neither.
    pub fn counts(&self) -> (usize, usize) {
        *self.0.counts.get_or_init(|| {
            let comments = self.0.all.iter().filter(|a| a.is_comment()).count();
            let replies = self.0.all.iter().filter(|a| a.is_reply() && a.state.is_none() && !a.is_group_member()).count();
            (comments, replies)
        })
    }

    /// The comment at the top of the thread each reply is in ([`thread_tops`]).
    pub fn tops(&self) -> &HashMap<(usize, usize), (usize, usize)> {
        self.0.tops.get_or_init(|| thread_tops(&self.0.all))
    }
}

impl std::ops::Deref for Annotations {
    type Target = Vec<Annotation>;

    fn deref(&self) -> &Vec<Annotation> {
        &self.0.all
    }
}

impl From<Vec<Annotation>> for Annotations {
    fn from(all: Vec<Annotation>) -> Self {
        Self(Arc::new(Listing { all, ..Listing::default() }))
    }
}

impl<'a> IntoIterator for &'a Annotations {
    type Item = &'a Annotation;
    type IntoIter = std::slice::Iter<'a, Annotation>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.all.iter()
    }
}

impl std::fmt::Debug for Annotations {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.all.fmt(f)
    }
}
