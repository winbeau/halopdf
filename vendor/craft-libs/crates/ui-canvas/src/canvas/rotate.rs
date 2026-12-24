//! `RotateView`: the compass of a turned view (a canvas control), and [`ViewTurn`], the maths of a Rotate View drag.
//!
//! The compass shows the document's up as the view draws it. Dragging it, or moving it with the arrow keys, turns the
//! view; Shift snaps to [`RotateView::SNAP_DEG`]; a double click resets the angle to 0.

use craft_behavior::geometry::crop::normalized_angle;
use egui::Pos2;

/// The Rotate View drag: the image turns about the view's centre following the pointer (clockwise increases the angle;
/// mirrored in a flipped view so it stays under the pointer). Shift snaps to [`RotateView::SNAP_DEG`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewTurn {
    pivot: Pos2,
    start_pointer: f64,
    start_rotation: f64,
}

impl ViewTurn {
    /// The change of the view's rotation for a pointer turn of `delta` screen degrees (clockwise positive). A
    /// mirrored view turns the other way on screen for the same angle, so the sign flips to keep the image under the
    /// pointer.
    pub fn screen_delta(delta: f64, flip_x: bool) -> f64 {
        let d = normalized_angle(delta);
        if flip_x { normalized_angle(-d) } else { d }
    }
}
