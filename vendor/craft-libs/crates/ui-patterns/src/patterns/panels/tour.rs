//! `Tour` (24.4): a guided walk through the interface, one step at a time, a card beside the part it explains.

use crate::contract::{Bind, Pattern, Props};
use crate::runtime::env::Label;
use egui::Rect;

/// One step of a tour: what it says and the part of the window it points at.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub(in crate) struct TourStep {
    /// The part the step points at, in window coordinates. The card sits beside it; a step without one shows its card
    /// in the middle of the window.
    pub(in crate) target: Option<Rect>,
    /// The step's heading.
    pub(in crate) title: Label,
    /// The step's text.
    pub(in crate) text: Label,
}

/// A guided tour of the interface: a card with the step count and a close button, the step's heading and text, Skip,
/// Back and Next (Done on the last step), beside the part the step points at, which a pulsing ring marks. The rest of
/// the window stays usable and undimmed: only the card takes presses, and a press outside it leaves the tour running.
///
/// - Show it while the tour runs; the app stops showing it on `Finished` and `Skipped`.
/// - The index binding holds the step; Next and Back change it and report the event. An index past the last step
///   shows the last step.
/// - Skip and the close button leave the tour on every step; Back is off on the first.
/// - Keys: Next has the focus when the step opens, so Enter goes on; Right and Left step forward and back (mirrored
///   in a right-to-left interface); Escape skips; Tab reaches the other buttons.
#[derive(Pattern, Props)]
pub(in crate) struct Tour<'a> {
    label: Label,
    steps: &'a [TourStep],
    index: Bind<'a, usize>,
}
