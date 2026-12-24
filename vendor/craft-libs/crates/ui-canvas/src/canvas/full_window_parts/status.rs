//! `FullWindowStatus`: the progress or error line of a preview a full-window workspace computes off the UI thread.

/// What a preview's job is doing, as the status line shows it.
#[derive(Clone, Debug, PartialEq)]
enum Phase {
    /// Done: nothing to show.
    Idle,
    /// Running, with the last reported fraction.
    Loading(Option<f32>),
    /// Failed, with the error's text.
    Failed(String),
    /// Ended without delivering.
    Lost,
}

/// The status of a preview over a [`Pending`]: nothing while it is ready, a progress bar (with the polite label
/// "Updating preview") while it loads, a notice with the error while it failed and a notice that the preview is
/// unavailable when its job ended without delivering. A stale result needs no ticket here: `Remember::pending`
/// cancels a job whose key changed, so a result that lands is the latest one.
///
/// The zoom bar shows the same progress in its strip: pass [`progress`](Self::progress) to it.
#[derive(crate::contract::Pattern)]
#[must_use = "show the status with `show`"]
pub struct FullWindowStatus {
    phase: Phase,
}
