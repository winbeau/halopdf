//! Stories rendered to images offscreen: egui's wgpu test renderer over what [`Frames`](super::Frames) recorded with
//! `record_paint`. The renderer prefers a software adapter, so it runs without a display or a GPU.

use crate::runtime::overlay;
use egui::{Context, Rect, TextureId};
use egui_kittest::TestRenderer as _;
use egui_kittest::wgpu::WgpuTestRenderer;
use std::collections::HashSet;

/// A wgpu device and egui renderer that renders one context's frames after another's.
pub struct Renderer {
    inner: WgpuTestRenderer,
    /// The textures the current context has set, which [`Renderer::finish`] frees.
    textures: HashSet<TextureId>,
}

impl Default for Renderer {
    fn default() -> Self {
        Self::new()
    }
}

impl Renderer {
    /// A renderer on the preferred adapter.
    ///
    /// # Panics
    /// When wgpu finds no adapter.
    pub fn new() -> Self {
        Renderer { inner: WgpuTestRenderer::new(), textures: HashSet::new() }
    }
}

/// The screen rects the layers shown last frame and not fading out paint in: popups, dialogs, windows shown as layers,
/// each within the region it is contained in. A layer's cover (a scrim) is not among them.
pub fn layer_rects(ctx: &Context) -> Vec<Rect> {
    overlay::open_entries(ctx).into_iter().map(|entry| entry.region.map_or(entry.rect, |region| entry.rect.intersect(region))).collect()
}

/// Whether a layer shown last frame and not fading out is modal (a dialog over the window).
pub fn modal_open(ctx: &Context) -> bool {
    overlay::open_entries(ctx).into_iter().any(|entry| entry.rank.is_modal())
}
