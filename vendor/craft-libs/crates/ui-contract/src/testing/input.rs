//! Key events and the egui input options, for trials that drive frames themselves.

use crate::runtime::egui::fixture;
use egui::{Context, Event, Key, Modifiers};

/// A key press event with `modifiers`.
pub(in crate) fn key_press(key: Key, modifiers: Modifiers) -> Event {
    fixture::key_press(key, modifiers)
}

/// An event of typed `text`.
pub(in crate) fn text(text: &str) -> Event {
    fixture::text_event(text)
}

/// How far a press may move and still be a click, in points: the framework's slop.
pub(in crate) fn slop(ctx: &Context) -> f32 {
    crate::runtime::frame::slop(ctx)
}
