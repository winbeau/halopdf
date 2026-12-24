//! `OpeningCard`: the card shown in the document area while a file opens.

use crate::contract::Pattern;
use crate::runtime::env::Label;

/// A centred card: "Opening {name}…" elided on one line with the full text on hover, the muted message, a progress bar
/// (indeterminate without a fraction), the percentage at the start and Cancel at the end of the last row. Job UI
/// only: the fraction and the cancel answer come from the app's engine job.
///
/// The card takes the room it is shown in and sits at its centre; its height follows its content. Cancel reports
/// `cancelled` in the pass of the click only, so a second pass in the same frame, which gets no input, reports none.
#[must_use = "show the card with `show`"]
#[derive(Pattern)]
pub(in crate) struct OpeningCard {
    name: Label,
    message: Option<Label>,
    fraction: Option<f32>,
    cancel: Option<Label>,
}

impl OpeningCard {
    /// A card for the file `name`.
    pub(in crate) fn new(name: impl Into<Label>) -> Self {
        OpeningCard { name: name.into(), message: None, fraction: None, cancel: None }
    }

    /// The muted message under the title.
    pub(in crate) fn message(mut self, message: impl Into<Label>) -> Self {
        self.message = Some(message.into());
        self
    }

    /// How far the job is, 0 to 1; `None` shows an indeterminate bar.
    pub(in crate) fn fraction(mut self, fraction: Option<f32>) -> Self {
        self.fraction = fraction;
        self
    }
}
