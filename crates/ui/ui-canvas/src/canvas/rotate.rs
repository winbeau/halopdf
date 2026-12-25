//! [`ViewTurn`], the maths of a Rotate View drag.

use egui::Pos2;
use halopdf_behavior::CanvasView;
use halopdf_behavior::geometry::crop::{normalized_angle, snap_angle};

/// Degrees Shift snaps to.
const SNAP_DEG: f64 = 15.0;

/// The Rotate View drag: the image turns about the view's centre following the pointer (clockwise increases the angle;
/// mirrored in a flipped view so it stays under the pointer). Shift snaps to [`SNAP_DEG`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewTurn {
    pivot: Pos2,
    start_pointer: f64,
    start_rotation: f64,
}

impl ViewTurn {
    /// A drag pressed at `screen` on `view`.
    pub fn begin(view: &CanvasView, screen: Pos2) -> Self {
        let pivot = view.rect.center();
        let d = screen - pivot;
        let start_pointer = if d.length_sq() < 1e-8 { 0.0 } else { f64::from(d.y).atan2(f64::from(d.x)).to_degrees() };
        Self { pivot, start_pointer, start_rotation: view.rotation }
    }

    /// The rotation for the pointer at `pointer` (Shift: `snap`), in `(-180, 180]`.
    pub fn drag(&self, pointer: Pos2, snap: bool, flip_x: bool) -> f64 {
        let d = pointer - self.pivot;
        let now = if d.length_sq() < 1e-8 { 0.0 } else { f64::from(d.y).atan2(f64::from(d.x)).to_degrees() };
        let mut angle = self.start_rotation + Self::screen_delta(now - self.start_pointer, flip_x);
        if !angle.is_finite() {
            angle = self.start_rotation;
        }
        if snap { snap_angle(angle, SNAP_DEG) } else { normalized_angle(angle) }
    }

    /// The change of the view's rotation for a pointer turn of `delta` screen degrees (clockwise positive). A
    /// mirrored view turns the other way on screen for the same angle, so the sign flips to keep the image under the
    /// pointer.
    pub fn screen_delta(delta: f64, flip_x: bool) -> f64 {
        let d = normalized_angle(delta);
        if flip_x { normalized_angle(-d) } else { d }
    }
}
