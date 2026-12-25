//! Changes to the recovery folder, made away from the interface's thread and in the order they were asked for: writing a
//! large document and waiting for the disk would hold up the window.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};

use halopdf_desktop::autosave::RecoveryStore;

/// A change to the folder. A write says how it went, for the timer.
type Job = Box<dyn FnOnce(&RecoveryStore) -> Option<Written> + Send>;

/// A copy that was written, or not.
pub(super) struct Written {
    pub(super) id: u64,
    pub(super) revision: u64,
    pub(super) result: Result<(), String>,
}

#[derive(Default)]
struct State {
    waiting: VecDeque<Job>,
    /// A thread is at work on them. It ends when none is left.
    running: bool,
    written: Vec<Written>,
}

/// The changes under way in one store's folder.
#[derive(Default)]
pub(super) struct Writes {
    state: Mutex<State>,
    done: Condvar,
}

/// The changes of `store`. They are kept by the store they belong to: an app has one, and it outlives them.
pub(super) fn of(store: &Arc<RecoveryStore>) -> Arc<Writes> {
    static ALL: Mutex<Vec<(Weak<RecoveryStore>, Arc<Writes>)>> = Mutex::new(Vec::new());
    let mut all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
    all.retain(|(known, _)| known.strong_count() > 0);
    if let Some((_, writes)) = all.iter().find(|(known, _)| known.as_ptr() == Arc::as_ptr(store)) {
        return writes.clone();
    }
    let writes = Arc::new(Writes::default());
    all.push((Arc::downgrade(store), writes.clone()));
    writes
}

impl Writes {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Has `job` done after the ones before it. `told` is called on the worker after each.
    pub(super) fn push(
        self: &Arc<Self>,
        store: &Arc<RecoveryStore>,
        job: impl FnOnce(&RecoveryStore) -> Option<Written> + Send + 'static,
        told: impl Fn() + Send + 'static,
    ) {
        let mut state = self.state();
        state.waiting.push_back(Box::new(job));
        if std::mem::replace(&mut state.running, true) {
            return;
        }
        drop(state);
        let (writes, at_work) = (self.clone(), store.clone());
        let spawned = std::thread::Builder::new().name("halopdf-recovery".into()).spawn(move || writes.work(at_work, told));
        if spawned.is_err() {
            // No thread to be had: the copy matters more than the wait.
            self.work(store.clone(), || {});
        }
    }

    fn work(&self, store: Arc<RecoveryStore>, told: impl Fn()) {
        loop {
            let mut state = self.state();
            let Some(job) = state.waiting.pop_front() else {
                // Whoever waits for the end may open the folder again, so the store goes first.
                drop(store);
                state.running = false;
                self.done.notify_all();
                return;
            };
            drop(state);
            let written = halopdf_engine::guard(|| job(&store)).unwrap_or_else(|e| {
                log::error!("a recovery copy could not be written: {e}");
                None
            });
            self.state().written.extend(written);
            told();
        }
    }

    /// Whether something is still to be done.
    pub(super) fn busy(&self) -> bool {
        self.state().running
    }

    /// Waits until nothing is left to do.
    pub(super) fn wait(&self) {
        let mut state = self.state();
        while state.running {
            state = self.done.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// How the writes that ended since the last call went.
    pub(super) fn take(&self) -> Vec<Written> {
        std::mem::take(&mut self.state().written)
    }
}
