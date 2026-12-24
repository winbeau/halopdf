//! Raw egui scenarios the `egui_surface` trials read: each runs a few frames on a bare context and returns what
//! egui did, so the trials pin the egui behaviours the runtime relies on without calling egui themselves.

 /*G68*/
pub(in crate) use super::areas::layer_order; /*G68*/
use egui::{Event, Pos2, RawInput, Rect};

/// The screen the scenarios run on.
const SCREEN_WIDTH: f32 = 800.0;
const SCREEN_HEIGHT: f32 = 600.0;

pub(super) fn raw(time: f64, events: Vec<Event>) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_max(Pos2::ZERO, Pos2::new(SCREEN_WIDTH, SCREEN_HEIGHT))),
        time: Some(time),
        events,
        ..RawInput::default()
    }
}

