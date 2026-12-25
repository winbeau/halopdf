//! A document's comments as one reading listed them, shared, with where each is at hand.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use super::model::{Annotation, group_primaries, thread_tops};

/// The comments of a document as one reading listed them. A clone is the same list, and a list that is changed becomes
/// another one, so what is worked out from it holds as long as it is [the same](Self::same).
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

impl std::ops::DerefMut for Annotations {
    /// The list to change: another one from now on, whose indexes are made again.
    fn deref_mut(&mut self) -> &mut Vec<Annotation> {
        *self = std::mem::take(Arc::make_mut(&mut self.0)).all.into();
        &mut Arc::make_mut(&mut self.0).all
    }
}

impl Clone for Listing {
    /// The comments; the indexes are made again when they are asked for.
    fn clone(&self) -> Self {
        Self { all: self.all.clone(), ..Self::default() }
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

#[cfg(test)]
mod tests {
    use super::super::link_replies;
    use super::*;

    fn comment(page: usize, index: usize, subtype: &str, parent: Option<(usize, usize)>, grouped: bool) -> Annotation {
        Annotation {
            page,
            subtype: subtype.into(),
            author: None,
            contents: None,
            modified: None,
            modified_pdf: None,
            name: None,
            in_reply_to: None,
            parent,
            grouped,
            rect: [0.0; 4],
            color: None,
            index,
            state: None,
            quads: Vec::new(),
            locked: false,
            intent: None,
            fill_sign: false,
            no_rotate: false,
            points: Vec::new(),
            text_box: None,
            popup: None,
        }
    }

    fn places<'a>(found: impl Iterator<Item = &'a Annotation>) -> Vec<(usize, usize)> {
        found.map(|a| (a.page, a.index)).collect()
    }

    /// Every index says what going through the whole list says.
    #[test]
    fn what_is_looked_up_is_what_the_list_holds() {
        let mut all = vec![
            comment(0, 4, "Caret", None, false),
            comment(0, 1, "StrikeOut", Some((0, 4)), true),
            comment(0, 7, "Text", Some((0, 1)), false),
            comment(2, 0, "Text", None, false),
            comment(2, 3, "Text", Some((2, 0)), false),
            comment(2, 5, "Text", Some((2, 3)), false),
            comment(2, 6, "Text", Some((9, 9)), false),
            comment(3, 0, "Square", Some((0, 4)), true),
        ];
        link_replies(&mut all);
        let list = Annotations::from(all.clone());
        for page in 0..5 {
            let by_hand: Vec<_> = all.iter().enumerate().filter(|(_, a)| a.page == page).map(|(i, a)| (i, a.index)).collect();
            assert_eq!(list.on_page(page).map(|(i, a)| (i, a.index)).collect::<Vec<_>>(), by_hand, "page {page}");
        }
        for (i, a) in all.iter().enumerate() {
            assert_eq!(list.at((a.page, a.index)).map(|a| (a.page, a.index)), Some((a.page, a.index)));
            assert_eq!(places(list.replies_to(a)), places(all.iter().filter(|r| r.replies_to(a))));
            let members = all.iter().zip(group_primaries(&all)).filter(|(_, primary)| *primary == Some(i)).map(|(m, _)| m);
            assert_eq!(places(list.members(i)), places(members));
        }
        assert!(list.at((0, 5)).is_none() && list.at((4, 0)).is_none());
        assert_eq!(list.primaries(), group_primaries(&all));
        assert_eq!(*list.tops(), thread_tops(&all));
        assert_eq!(list.counts(), (4, 3), "the caret, the note, the one whose comment is gone and the one grouped across pages");
    }

    /// A list that is changed is another list, with nothing left of what was looked up before; a clone kept from before
    /// stays what it was.
    #[test]
    fn a_changed_list_is_looked_up_afresh() {
        let mut list = Annotations::from(vec![comment(0, 0, "Text", None, false)]);
        assert_eq!((list.counts(), list.on_page(1).count()), ((1, 0), 0));
        let before = list.clone();
        assert!(before.same(&list));
        list.push(comment(1, 0, "Text", None, false));
        assert!(!before.same(&list));
        assert_eq!((list.counts(), list.on_page(1).count(), list.at((1, 0)).is_some()), ((2, 0), 1, true));
        assert_eq!((before.counts(), before.on_page(1).count()), ((1, 0), 0));
        let once = list.clone();
        list.clear();
        assert!(!once.same(&list) && list.at((1, 0)).is_none() && once.at((1, 0)).is_some());
        assert!(!Annotations::from(Vec::new()).same(&Annotations::from(Vec::new())), "equal lists of two readings");
    }
}
