//! What the overlays shown last frame cover.

use crate::runtime::overlay;
use egui::{Context, Rect};

/// The screen rects the layers shown last frame and not fading out paint in: popups, dialogs, windows shown as layers,
/// each within the region it is contained in. A layer's cover (a scrim) is not among them.
pub fn layer_rects(ctx: &Context) -> Vec<Rect> {
    overlay::open_entries(ctx).into_iter().map(|entry| entry.region.map_or(entry.rect, |region| entry.rect.intersect(region))).collect()
}

/// Whether a layer shown last frame and not fading out is modal (a dialog over the window).
pub fn modal_open(ctx: &Context) -> bool {
    overlay::open_entries(ctx).into_iter().any(|entry| entry.rank.is_modal())
}
