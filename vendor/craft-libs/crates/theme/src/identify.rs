//! Contrast helpers for state indicators. Selected and on states must be identifiable (WCAG 1.4.11)
//! in high contrast: a fill, an edge or a mark reaches the non-text minimum on what the state sits
//! on. Where a fill carries the state alone, its derived colour moves in OKLCH lightness to the
//! nearest step that does, with its text still readable on it. Standard contrast keeps the theme's
//! own fills.


use crate::color::Rgba;
use crate::contrast::{contrast_ratio, ensure_contrast};
use crate::derive::over;
use crate::values;


/// An outline of a box that is identifiable by its fill or its outline: `outline` unchanged where
/// `fill` or `outline` reaches the non-text minimum on every fill in `on`; otherwise `outline`
/// moved in lightness, keeping hue and chroma, just far enough to reach it.
pub fn identifiable_outline(outline: Rgba, fill: Rgba, on: &[Rgba], high: bool) -> Rgba {
    let min = if high { values::NON_TEXT_MIN.1 } else { values::NON_TEXT_MIN.0 };
    let shows = |c: Rgba| on.iter().all(|&bg| contrast_ratio(over(c, bg), bg) >= min);
    if shows(fill) || shows(outline) {
        return outline;
    }
    // Moving away from one surface can move toward the other only when they sit either side of
    // the outline; a second round settles that case.
    (0..2).fold(outline, |c, _| on.iter().fold(c, |c, &bg| ensure_contrast(c, bg, min)))
}

