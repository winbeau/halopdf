//! The tolerance rule of layout memory: when a measured size asks for a discard pass.

use emath::Vec2;

/// The tolerance in points under which a measured size equals the one placement used: half a physical pixel.
pub fn measure_tolerance(pixels_per_point: f32) -> f32 {
    0.5 / pixels_per_point
}

/// Whether a measured size asks for a discard pass. `recorded` is the size placement used this frame
/// (`None` on a block's first appearance), `real` the size the block measured, `changed_last_frame` whether
/// the block's size also changed in the previous frame, `tolerance` the size under which two sizes are equal
/// ([`measure_tolerance`]). A first appearance, or a change after a settled
/// frame, asks for a discard pass. A change that follows a change is placed from last frame's value and
/// asks for none, so a size that changes every frame runs one pass.
pub fn measured_change_asks_for_discard(recorded: Option<Vec2>, real: Vec2, changed_last_frame: bool, tolerance: f32) -> bool {
    match recorded {
        None => true,
        Some(placed) => (placed - real).abs().max_elem() > tolerance && !changed_last_frame,
    }
}
