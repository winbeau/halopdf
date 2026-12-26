//! Work done side by side on a few threads that wait for more of it: a line's typeface is measured in many short steps, each
//! shorter than a thread takes to start.

use std::cell::Cell;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};

type Job = Box<dyn FnOnce() + Send>;

/// The most threads that work on one thing.
const MOST: usize = 8;

thread_local! {
    /// How many threads what runs here may take.
    static HERE: Cell<usize> = const { Cell::new(MOST) };
}

/// How many threads what runs here may take.
pub(super) fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get().min(MOST)).min(HERE.get())
}

/// Do `work` with no more than `most` threads.
pub(super) fn with_threads<R>(most: usize, work: impl FnOnce() -> R) -> R {
    let before = HERE.replace(most.max(1));
    let out = work();
    HERE.set(before);
    out
}

fn send(job: Job) -> Result<(), Job> {
    static CREW: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();
    let crew = CREW.get_or_init(|| {
        let (sender, jobs) = channel::<Job>();
        let jobs = Arc::new(Mutex::new(jobs));
        for _ in 0..std::thread::available_parallelism().map_or(1, |n| n.get().min(MOST)) {
            let jobs = jobs.clone();
            // Without a thread, whoever sends the work does it.
            let _ = std::thread::Builder::new().name("scan-text".into()).spawn(move || {
                HERE.set(1);
                loop {
                    let job = jobs.lock().unwrap_or_else(|e| e.into_inner()).recv();
                    match job {
                        Ok(job) => job(),
                        Err(_) => return,
                    }
                }
            });
        }
        Mutex::new(sender)
    });
    crew.lock().unwrap_or_else(|e| e.into_inner()).send(job).map_err(|e| e.0)
}

/// `work` done with each of `items`, in their order. `None` where it failed.
pub(super) fn each<T: Send + 'static, R: Send + 'static>(items: Vec<T>, work: impl Fn(T) -> R + Send + Sync + 'static) -> Vec<Option<R>> {
    let count = items.len();
    if count < 2 || threads() < 2 {
        return items.into_iter().map(|item| Some(work(item))).collect();
    }
    let work = Arc::new(work);
    let (sender, results) = channel();
    let mut mine = None;
    for (k, item) in items.into_iter().enumerate() {
        // One of them is done here, by the thread that waits anyway.
        if k + 1 == count {
            mine = Some((k, item));
            break;
        }
        let (work, sender) = (work.clone(), sender.clone());
        let job = Box::new(move || {
            if let Ok(result) = crate::guard(|| work(item)) {
                let _ = sender.send((k, result));
            }
        });
        if let Err(job) = send(job) {
            job();
        }
    }
    drop(sender);
    let mut out: Vec<Option<R>> = (0..count).map(|_| None).collect();
    if let Some((k, item)) = mine {
        out[k] = Some(work(item));
    }
    for (k, result) in results {
        out[k] = Some(result);
    }
    out
}

/// What `of` gives for each pixel of a picture, or for so many of anything that is as quickly made, made side by side.
pub(super) fn map<R: Send>(count: usize, of: impl Fn(usize) -> R + Sync) -> Vec<R> {
    /// Fewer than this are made faster than threads are started.
    const FEW: usize = 40_000;
    let threads = threads().min(count.div_ceil(FEW));
    if threads < 2 {
        return (0..count).map(of).collect();
    }
    let long = count.div_ceil(threads);
    let part = |k: usize| (k * long..((k + 1) * long).min(count)).map(&of).collect::<Vec<R>>();
    std::thread::scope(|scope| {
        let others: Vec<_> = (1..threads).map(|k| scope.spawn(move || part(k))).collect();
        let mut out = part(0);
        out.reserve(count - out.len());
        for other in others {
            match other.join() {
                Ok(other) => out.extend(other),
                // As it would be without threads.
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_come_in_the_order_of_the_work() {
        let wanted: Vec<Option<usize>> = (0..200).map(|k| Some(k * k)).collect();
        assert_eq!(each((0..200usize).collect(), |k| k * k), wanted);
        assert_eq!(with_threads(1, || each((0..200usize).collect(), |k| k * k)), wanted);
        assert_eq!(each(Vec::<usize>::new(), |k| k), []);
    }

    #[test]
    fn pixels_made_side_by_side_are_in_their_places() {
        for count in [0, 1, 79_999, 80_001, 400_003] {
            assert!(map(count, |i| i * 3).into_iter().eq((0..count).map(|i| i * 3)), "{count}");
        }
    }

    #[test]
    fn work_that_fails_leaves_the_rest() {
        let done = each(vec![1usize, 2, 3, 4], |k| if k == 2 { panic!("two") } else { k });
        assert_eq!(done, [Some(1), None, Some(3), Some(4)]);
    }

    #[test]
    fn the_number_of_threads_goes_back_to_what_it_was() {
        let before = threads();
        assert_eq!(with_threads(1, threads), 1);
        assert_eq!(threads(), before);
    }
}
