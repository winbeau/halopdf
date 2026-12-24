//! Save for Web's values: formats, palettes, dither, metadata, views, options, presets, variants, the result and animations.

#[cfg(doc)]
use super::{SaveForWebDialog, four_up_variants};

/// An animation: the panes show one frame, and Play steps through them.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub(in crate) struct Animation {
    /// The number of frames; fewer than two shows no play row.
    pub(in crate) frames: u32,
    /// Frames per second; 30 when it is not positive.
    pub(in crate) fps: f32,
}

impl Animation {
    /// An animation of `frames` frames at `fps`.
    pub(in crate) fn new(frames: u32, fps: f32) -> Self {
        Animation { frames, fps }
    }
}
