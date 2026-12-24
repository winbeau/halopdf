//! `range_bands` and `rect_around`: the outline and fill of a range selection (GridCraft). Pure screen geometry.

use egui::{Rect, pos2};

/// The four sides of a `width` wide outline centred on `rect`, as filled rectangles cut to `clip` (expanded by
/// `2 × width`), all in screen points: left, right, top, bottom in that order, the ones wholly outside the clip left
/// out. A stroked rectangle that spans a 20-million-point column loses its precision in the tessellator and its sides
/// vanish; sides filled from rectangles that stay near the viewport do not. A `rect` or `clip` that is not finite
/// gives none.
pub(in crate) fn range_bands(rect: Rect, width: f32, clip: Rect) -> Vec<Rect> {
    if !rect.is_finite() || !clip.is_finite() {
        return Vec::new();
    }
    let half = width / 2.0;
    let clip = clip.expand(width * 2.0);
    let sides = [
        Rect::from_min_max(pos2(rect.left() - half, rect.top() - half), pos2(rect.left() + half, rect.bottom() + half)),
        Rect::from_min_max(pos2(rect.right() - half, rect.top() - half), pos2(rect.right() + half, rect.bottom() + half)),
        Rect::from_min_max(pos2(rect.left() - half, rect.top() - half), pos2(rect.right() + half, rect.top() + half)),
        Rect::from_min_max(pos2(rect.left() - half, rect.bottom() - half), pos2(rect.right() + half, rect.bottom() + half)),
    ];
    sides.into_iter().map(|side| side.intersect(clip)).filter(|side| side.is_finite() && side.width() > 0.0 && side.height() > 0.0).collect()
}
