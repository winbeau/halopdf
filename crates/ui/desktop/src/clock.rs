//! The app's clock: monotonic seconds for animation, autosave, deadlines and background work, and
//! a manual mode tests set by hand.
//!
//! `Context::input(|i| i.time)` is the UI pass's time: it is stale in `App::logic` and doesn't
//! move while the window is hidden. Wall-clock time can jump. [`Clock`] reads
//! `web_time::Instant`, which is monotonic on native targets and in the browser (`performance.now()`
//! there, where `std::time::Instant` panics). A test switches a clock to manual time with
//! [`Clock::set`] or starts one with [`Clock::manual`], and moves it with [`Clock::advance`], so
//! a deadline or an animation is checked without sleeping.
//!
//! ```ignore
//! let mut clock = Clock::manual(0.0);
//! app.autosave_due = clock.now() + AUTOSAVE_SECS;
//! clock.advance(AUTOSAVE_SECS);
//! assert!(app.autosave_due <= clock.now());
//! ```
//!
//! [`monotonic_ms`] is the process-wide clock for code that holds no `Clock` (profilers, log
//! lines); [`unix_ms`] is wall time, only for names that must be unique across runs.

/// Wall-clock milliseconds since the Unix epoch, 0.0 for a clock set before 1970. Only for names
/// that must be unique across runs (`library-restored-<ms>`), never for timing or deadlines.
pub fn unix_ms() -> f64 {
    use web_time::{SystemTime, UNIX_EPOCH};
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}
