//! `GuideReading`: the guide a drag is moving or creating, read from the running gesture.

use craft_behavior::Axis;

/// The position and orientation of the guide a drag is moving or creating.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct GuideReading {
    /// The axis the guide runs along.
    pub along: Axis,
    /// The guide's position across that axis, in document units.
    pub position: f64,
}
