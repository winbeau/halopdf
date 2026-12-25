//! Open windows, their ids, the active window and most-recent order.

use std::num::NonZeroU64;

/// One top-level window, for as long as the process runs.
///
/// Ids come from one process-wide counter, so an id is never reused, even after its window closes
/// or across several [`WindowList`]s. Use it as a key for anything kept per window (UI state,
/// pending dialogs, an egui viewport).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WindowId(NonZeroU64);

impl WindowId {
    /// The raw number, for logs and for keys outside Rust (control and MCP protocols).
    pub fn get(self) -> u64 {
        self.0.get()
    }
}

struct Entry<T> {
    id: WindowId,
    data: T,
}

/// The app's open windows, each with the app's data `T` (per-window state, or a document key).
///
/// Windows are kept in opening order, which is the stable order for menus. Separately, the list
/// keeps most-recent order: the window focused last comes first. The first of that order is the
/// *active* window, the one menu commands go to (on macOS, the most recently focused document
/// window, even while another app has focus).
pub struct WindowList<T> {
    entries: Vec<Entry<T>>,
    /// Most recently focused first; always a permutation of the entries' ids.
    recent: Vec<WindowId>,
}

impl<T> Default for WindowList<T> {
    fn default() -> Self {
        Self { entries: Vec::new(), recent: Vec::new() }
    }
}

impl<T> WindowList<T> {
    /// An empty list.
    pub fn new() -> Self {
        Self::default()
    }

    /// The most recently focused open window.
    pub fn active(&self) -> Option<WindowId> {
        self.recent.first().copied()
    }

    /// Open windows and their data, in opening order.
    pub fn iter(&self) -> impl Iterator<Item = (WindowId, &T)> {
        self.entries.iter().map(|e| (e.id, &e.data))
    }

    /// The data of window `id`, if it is open.
    pub fn get(&self, id: WindowId) -> Option<&T> {
        self.entries.iter().find(|e| e.id == id).map(|e| &e.data)
    }

    /// The data of window `id`, if it is open, for changing.
    pub fn get_mut(&mut self, id: WindowId) -> Option<&mut T> {
        self.entries.iter_mut().find(|e| e.id == id).map(|e| &mut e.data)
    }

    /// The most recently focused window whose data matches, e.g. a window already showing the
    /// file being opened.
    pub fn find(&self, mut matches: impl FnMut(&T) -> bool) -> Option<WindowId> {
        self.recent.iter().copied().find(|&id| self.get(id).is_some_and(&mut matches))
    }

    /// Whether no window is open.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
