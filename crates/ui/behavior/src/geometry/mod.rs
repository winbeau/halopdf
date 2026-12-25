//! Pure canvas geometry in document units: the transform box ([`quad`]), snapping ([`snap`]), the
//! marquee's style ([`marquee`]), direction locking ([`lock`]), the move gesture ([`move_gesture`]),
//! the crop frame ([`crop`]), and the area outside a crop frame as convex pieces
//! ([`outside`]). Nothing here reads a `Ui`; modifier keys arrive as
//! [`halopdf_keymap::Mods`].

pub mod crop;
pub mod lock;
pub mod marquee;
pub mod move_gesture;
pub mod outside;
pub mod quad;
pub mod snap;

pub use crop::{AspectHold, CropBox, CropGuide, GuideShow, crop_view, crop_view_about, screen_step, turn_grid};
pub use lock::{Directions, axis_or_diagonal, lock_direction, turn_to_45};
pub use marquee::Constraint;
pub use move_gesture::{ConstrainStyle, MoveGesture};
pub use outside::outside_pieces;
pub use quad::{BoxAllow, BoxHandles, BoxPart, BoxRules, BoxState, Homography, ScaleRule, TransformMode, drag};
pub use snap::{
    SNAP_PX, SnapKind, SnapKinds, SnapLine, SnapOptions, SnapSuspend, SnapTarget, SnapTargets, across_axis, coordinate_across, motion_across,
};
