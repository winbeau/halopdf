//! Pointer events and gestures for trials that drive frames themselves.

use crate::runtime::egui::fixture;
use egui::{Event, Pos2};

/// The pointer moving to `pos`.
pub fn moved(pos: Pos2) -> Event {
    fixture::pointer_moved(pos)
}

/// The primary button going down at `pos`.
pub fn press(pos: Pos2) -> Event {
    fixture::primary_button(pos, true)
}

/// The primary button going up at `pos`.
pub fn release(pos: Pos2) -> Event {
    fixture::primary_button(pos, false)
}
