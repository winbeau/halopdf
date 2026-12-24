//! The members of a status `Bar` beside `StatusReadout`: the status message and a background task's progress.

use crate::buttons::Link;
use crate::contract::{Outcome as _, Props as _, Show as _, TooltipSpec};
use crate::display::{Divider, Elide, Shade, Text};
use crate::primitives::Wrap;
use crate::runtime::commands::CommandRef;
use crate::runtime::env::Label;
use craft_theme::variant::Tone;
use egui::{Response, Ui};

/// A message for the status bar and its tone. A component with something to say in the status bar reports this in
/// its output; the host keeps the newest one and shows it as the last member of its status bar's body.
#[derive(Clone, Debug, PartialEq, crate::contract::Pattern, crate::contract::MemoProps)]
#[non_exhaustive]
pub struct StatusMessage {
    /// The message.
    pub(in crate) text: Label,
    /// The tone it reads in; `Neutral` reads faint.
    pub(in crate) tone: Tone,
    /// The command a click on the message runs; the message then shows as a link.
    pub(in crate) command: Option<CommandRef>,
    /// The tooltip the message shows.
    pub(in crate) tooltip: Option<Label>,
}

impl StatusMessage {
    /// A neutral message of `text`.
    pub(in crate) fn new(text: impl Into<Label>) -> Self {
        StatusMessage { text: text.into(), tone: Tone::Neutral, command: None, tooltip: None }
    }

    /// Sets the tone the message reads in.
    #[must_use]
    pub(in crate) fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Makes the message a link that runs `command` on a click, Enter or Space.
    #[must_use]
    pub fn command(mut self, command: impl Into<CommandRef>) -> Self {
        self.command = Some(command.into());
        self
    }

    /// Sets the tooltip the message shows.
    #[must_use]
    pub fn tooltip(mut self, text: impl Into<Label>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    /// Shows the message after a rule: faint, or in the colour of its tone, on one line that ends in an ellipsis when
    /// it does not fit and then shows whole in a tooltip. The status bar's live region announces it. An empty message
    /// shows nothing, its rule included.
    pub fn show(&self, ui: &mut Ui) -> Option<Response> {
        if self.text.as_str().is_empty() {
            return None;
        }
        Divider::vertical().show(ui);
        if let Some(command) = &self.command {
            // The underline keeps colour from being the only cue that the message is a link.
            let mut link = Link::new(self.text.clone()).wrap(Wrap::Elide).command(command.clone());
            if self.tone != Tone::Neutral {
                link = link.tone(self.tone);
            }
            if let Some(tooltip) = &self.tooltip {
                link = link.tooltip(TooltipSpec::new(tooltip.clone()));
            }
            return Some(link.show(ui).response().clone());
        }
        let text = Text::new(self.text.clone()).elide(Elide::End);
        let text = if self.tone == Tone::Neutral { text.shade(Shade::Faint) } else { text.tone(self.tone) };
        let text = match &self.tooltip {
            Some(tooltip) => text.tooltip(TooltipSpec::new(tooltip.clone())),
            None => text,
        };
        Some(text.show(ui))
    }
}

