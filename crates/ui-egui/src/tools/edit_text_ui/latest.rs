//! Work for the open paragraph that is done away from the interface: only the last thing asked for matters, so it takes the place
//! of one that still waits for its turn. What was known before stays in use until there is an answer.

use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

type Job<T> = Box<dyn FnOnce() -> T + Send>;

/// How long a pass waits for an answer at most, where the last one took no longer: it shows in the pass that asked then. A frame
/// has 16 milliseconds for everything.
const MOMENT: Duration = Duration::from_millis(4);

/// Where a test's wish is kept that every answer is waited for.
fn patient_id() -> egui::Id {
    egui::Id::unique("text-drafts-patient")
}

/// Has every pass wait until what it asked for is done, for tests that look at the result of a key at once.
#[doc(hidden)]
pub fn wait_for_drafts(ctx: &egui::Context) {
    ctx.data_mut(|data| data.insert_temp(patient_id(), true));
}

/// Whether `ctx` is one that waits for every answer.
fn is_patient(ctx: &egui::Context) -> bool {
    cfg!(test) || ctx.data(|data| data.get_temp::<bool>(patient_id())).unwrap_or(false)
}

/// The last thing that was asked for, and the one being done.
pub(super) struct Latest<T> {
    running: Option<Receiver<(T, Duration)>>,
    next: Option<Job<T>>,
    /// How long the last one took.
    took: Option<Duration>,
}

impl<T> Default for Latest<T> {
    fn default() -> Self {
        Latest { running: None, next: None, took: None }
    }
}

impl<T: Send + 'static> Latest<T> {
    /// Asks for `job`, in place of one that hasn't begun.
    pub(super) fn ask(&mut self, ctx: &egui::Context, job: impl FnOnce() -> T + Send + 'static) {
        self.next = Some(Box::new(job));
        if self.running.is_none() {
            self.start(ctx);
        }
    }

    fn start(&mut self, ctx: &egui::Context) {
        let Some(job) = self.next.take() else { return };
        let ((send, answer), wake) = (channel(), ctx.clone());
        let started = std::thread::Builder::new().name("text-draft".into()).spawn(move || {
            let begun = Instant::now();
            let done = job();
            // Whoever asked may have gone meanwhile.
            let _ = send.send((done, begun.elapsed()));
            wake.request_repaint();
        });
        self.running = started.is_ok().then_some(answer);
    }

    /// What has been done by now, the last of it.
    pub(super) fn hear(&mut self, ctx: &egui::Context) -> Option<T> {
        self.hear_within(ctx, Duration::ZERO)
    }

    /// [`Self::hear`] right after something was asked for: waits a moment for it when it is likely to be done by then.
    pub(super) fn hear_soon(&mut self, ctx: &egui::Context) -> Option<T> {
        let quick = self.took.is_some_and(|took| took < MOMENT);
        self.hear_within(ctx, if quick { MOMENT } else { Duration::ZERO })
    }

    fn hear_within(&mut self, ctx: &egui::Context, within: Duration) -> Option<T> {
        let until = Instant::now() + if is_patient(ctx) { Duration::from_secs(60) } else { within };
        let mut last = None;
        while let Some(answer) = &self.running {
            match answer.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok((done, took)) => (last, self.took) = (Some(done), Some(took)),
                Err(RecvTimeoutError::Timeout) => break,
                // It broke off without an answer.
                Err(RecvTimeoutError::Disconnected) => {}
            }
            self.running = None;
            self.start(ctx);
        }
        last
    }

    /// Whether something is being done.
    pub(super) fn is_busy(&self) -> bool {
        self.running.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// While one thing is being done, only the last of what is asked for meanwhile is done after it.
    #[test]
    fn the_last_wish_takes_the_place_of_those_that_wait() {
        let (ctx, mut work) = (egui::Context::default(), Latest::default());
        let (go, wait) = channel::<()>();
        let done = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let job = |n: usize, wait: Option<Receiver<()>>| {
            let done = done.clone();
            move || {
                if let Some(wait) = wait {
                    let _ = wait.recv();
                }
                done.lock().unwrap().push(n);
                n
            }
        };
        work.ask(&ctx, job(1, Some(wait)));
        for n in 2..=5 {
            work.ask(&ctx, job(n, None));
        }
        assert!(work.is_busy());
        go.send(()).unwrap();
        assert_eq!(work.hear(&ctx), Some(5));
        assert_eq!(*done.lock().unwrap(), [1, 5]);
        assert!(!work.is_busy());
    }

    /// One that breaks off leaves the next its turn.
    #[test]
    fn a_job_that_breaks_off_is_not_waited_for() {
        let (ctx, mut work) = (egui::Context::default(), Latest::<u8>::default());
        work.ask(&ctx, || panic!("on purpose"));
        assert_eq!((work.hear(&ctx), work.is_busy()), (None, false));
        work.ask(&ctx, || 7);
        assert_eq!(work.hear(&ctx), Some(7));
    }
}
