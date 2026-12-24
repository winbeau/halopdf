//! Pointer events and gestures for trials that drive frames themselves.

use crate::runtime::egui::fixture;
use crate::testing::Frames;
use egui::{Event, Pos2, Ui, Vec2};

/// The pointer moving to `pos`.
pub(in crate) fn moved(pos: Pos2) -> Event {
    fixture::pointer_moved(pos)
}

/// The primary button going down at `pos`.
pub(in crate) fn press(pos: Pos2) -> Event {
    fixture::primary_button(pos, true)
}

/// The primary button going up at `pos`.
pub(in crate) fn release(pos: Pos2) -> Event {
    fixture::primary_button(pos, false)
}

/// The pointer leaving the window.
pub(in crate) fn gone() -> Event {
    fixture::pointer_gone()
}

/// A vertical wheel event of `dy` points.
pub(in crate) fn wheel(dy: f32) -> Event {
    fixture::wheel_event(dy)
}

/// A trackpad scroll of `dy` points at the pointer: fingers on the pad, as macOS reports them.
pub(in crate) fn trackpad(dy: f32) -> Event {
    Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: Vec2::new(0.0, dy),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
        source: egui::MouseWheelSource::Trackpad,
    }
}

/// The secondary button going down or up at `pos`.
pub(in crate) fn secondary(pos: Pos2, pressed: bool) -> Event {
    fixture::secondary_button(pos, pressed)
}

/// The middle button going down or up at `pos`.
pub(in crate) fn middle(pos: Pos2, pressed: bool) -> Event {
    fixture::middle_button(pos, pressed)
}

/// Hover in one frame, press in the next, release in the next, then one idle frame.
pub(in crate) fn click(frames: &mut Frames, at: Pos2, show: &mut impl FnMut(&mut Ui)) {
    frames.frame(vec![moved(at)], &mut *show);
    frames.frame(vec![press(at)], &mut *show);
    frames.frame(vec![release(at)], &mut *show);
    frames.frame(vec![], &mut *show);
}

/// A touchpad tap: hover in one frame, then press and release inside the next. `gone` adds the pointer
/// leaving, as a touch screen reports a lift.
pub(in crate) fn tap(frames: &mut Frames, at: Pos2, gone_after: bool, show: &mut impl FnMut(&mut Ui)) {
    frames.frame(vec![moved(at)], &mut *show);
    let mut events = vec![press(at), release(at)];
    if gone_after {
        events.push(gone());
    }
    frames.frame(events, &mut *show);
    frames.frame(vec![], &mut *show);
}

/// Press at `from`, move to `from + by` in four steps over four frames, release.
pub(in crate) fn drag(frames: &mut Frames, from: Pos2, by: Vec2, show: &mut impl FnMut(&mut Ui)) {
    frames.frame(vec![moved(from)], &mut *show);
    frames.frame(vec![press(from)], &mut *show);
    for step in 1..=4 {
        frames.frame(vec![moved(from + by * (step as f32 / 4.0))], &mut *show);
    }
    frames.frame(vec![release(from + by)], &mut *show);
    frames.frame(vec![], &mut *show);
}

/// Whether an open press holds the pointer in the running viewport, as Escape reads it.
pub(in crate) fn press_captured(ctx: &egui::Context) -> bool {
    crate::runtime::pointer::press_captured(ctx)
}

/// How many times the running viewport's latest pass resolved what lies under a point: once for the hover, and again
/// only for a press at another point or with other egui targets. For count trials.
pub(in crate) fn resolutions(ctx: &egui::Context) -> u32 {
    crate::runtime::pointer::resolutions(ctx)
}
