//! `StrokeTrail`: the footprint of the stroke being painted, over a coverage raster with partial uploads.

use crate::canvas::canvas_space;
use crate::contract::{Access, Common, Component, Cx, MeasureCx, PaintUi, Props as _, Role};
use crate::primitives::{Revision, Serials, TextureState, TextureStore, TextureStoreOptions};
use crate::runtime::env::Label;
use crate::style::{ComponentStyle, StyleColor, StyleCx};
use craft_behavior::kurbo::Rect;
use craft_behavior::{Input, Metrics};
use egui::epaint::{Mesh, Vertex};
use egui::{Color32, ColorImage, Response, Shape, pos2};

/// The share of the tone's colour a full-coverage texel shows; the texture holds coverage only.
const LIGHT_SHARE: f32 = 0.25;
const SHADE_SHARE: f32 = 0.5;
const DANGER_SHARE: f32 = 0.45;

/// The texture store's salt: one store for every trail of the context, keyed by the trail's component id and the
/// mask's serial (serials are unique per owner, not per context).
const STORE_SALT: &str = "canvas_controls.stroke_trail";

/// A coverage raster over a document rect: one byte per texel, `scale` document units wide, stamped by the tool as the
/// stroke grows and uploaded by [`StrokeTrail`] by its changed rows.
#[derive(Debug)]
pub(in crate) struct CoverageMask {
    /// The document rect the mask covers, normalised and finite.
    bounds: Rect,
    scale: f64,
    size: (u32, u32),
    texels: Vec<u8>,
    /// The coverage when the stroke began; `restamp` never writes less.
    base: Vec<u8>,
    /// The texels written since the last upload, as `[x0, y0, x1, y1]`.
    dirty: Option<[u32; 4]>,
    /// Bumped by every write; the texture's revision.
    revision: u64,
    /// The texture's key.
    id: u64,
}

impl CoverageMask {
    /// A mask over `bounds` with no side longer than `max_side` texels. Its texture's key comes from `serials`, which
    /// the masks of one owner share.
    pub fn new(serials: &mut Serials, bounds: Rect, max_side: u32) -> Self {
        let bounds = bounds.abs();
        let finite = [bounds.x0, bounds.y0, bounds.x1, bounds.y1].iter().all(|v| v.is_finite());
        let bounds = if finite { bounds } else { Rect::ZERO };
        let long = bounds.width().max(bounds.height());
        let scale = (long / f64::from(max_side.max(1))).ceil().max(1.0);
        let extent = |side: f64| (side / scale).ceil().max(1.0) as u32;
        let size = (extent(bounds.width()), extent(bounds.height()));
        let len = size.0 as usize * size.1 as usize;
        CoverageMask { bounds, scale, size, texels: vec![0; len], base: vec![0; len], dirty: None, revision: 0, id: serials.mint() }
    }

    /// Document units per texel.
    pub(in crate) fn scale(&self) -> f64 {
        self.scale
    }

    /// The mask's size in texels, width then height.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// The texels of `area` as a coverage image: white with alpha as coverage, so the quad's vertex colour tints it.
    fn image(&self, area: [u32; 4]) -> ColorImage {
        let width = self.size.0 as usize;
        let [x0, y0, x1, y1] = area.map(|v| v as usize);
        let mut pixels = Vec::with_capacity((x1 - x0) * (y1 - y0));
        for y in y0..y1 {
            pixels.extend(self.texels[y * width + x0..y * width + x1].iter().map(|&coverage| Color32::from_white_alpha(coverage)));
        }
        ColorImage::new([x1 - x0, y1 - y0], pixels)
    }

    /// The whole mask as an image.
    fn full_image(&self) -> ColorImage {
        self.image([0, 0, self.size.0, self.size.1])
    }

    /// The written rows' origin and image, clearing the dirty rect.
    fn take_dirty(&mut self) -> Option<([u32; 2], ColorImage)> {
        let area = self.dirty.take()?;
        Some(([area[0], area[1]], self.image(area)))
    }
}

/// What the trail shows its footprint as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub(in crate) enum TrailTone {
    /// The marquee's colour.
    #[default]
    Light,
    /// The halo's colour.
    Shade,
    /// The bad status colour.
    Danger,
}

/// The style of the stroke trail: the colour of each tone. The texture holds coverage only; the quad's vertex colour
/// carries the tone.
#[derive(Clone, Debug, PartialEq, ComponentStyle)]
#[non_exhaustive]
pub struct StrokeTrailStyle {
    #[style(metrics)]
    metrics: Metrics,
    /// The colour of a [`TrailTone::Light`] footprint.
    light: StyleColor,
    /// The colour of a [`TrailTone::Shade`] footprint.
    shade: StyleColor,
    /// The colour of a [`TrailTone::Danger`] footprint.
    danger: StyleColor,
}

/// The footprint of the stroke being painted, drawn from a [`CoverageMask`] as one textured quad over the mask's
/// document rect. Display only.
#[derive(crate::contract::Component, crate::contract::Props)]
#[component(canvas_control, content_painter)]
pub struct StrokeTrail<'a> {
    #[common]
    common: Common,
    mask: &'a mut CoverageMask,
    /// What the footprint shows as.
    #[prop]
    tone: TrailTone,
}

impl<'a> StrokeTrail<'a> {
    /// A trail named `label` over `mask`.
    pub(in crate) fn new(label: impl Into<Label>, mask: &'a mut CoverageMask) -> Self {
        StrokeTrail { common: Common::new(), mask, tone: TrailTone::Light }.label(label)
    }
}

impl Component for StrokeTrail<'_> {
    const ROLE: Role = Role::GROUP;
    const ALT_ROLES: &'static [Role] = &[Role::None];
    const INPUT: Input = Input::Display;
    const PARTS: bool = false;
    const STOPS: bool = false;
    const OVERLAYS: bool = false;
    type Style = StrokeTrailStyle;
    type Output = Response;

    fn style(cx: &StyleCx<'_>, _: StrokeTrailStyleKey) -> StrokeTrailStyle {
        let color = &cx.tokens.color;
        StrokeTrailStyle {
            metrics: Metrics::new(),
            light: cx.color(color.overlay.marquee),
            shade: cx.color(color.overlay.halo),
            danger: cx.color(color.status.bad.solid),
        }
    }

    fn measure(&mut self, _: &MeasureCx<'_, Self>) -> egui::Vec2 {
        egui::Vec2::ZERO
    }

    fn paint(&mut self, ui: &mut PaintUi<'_>, cx: &Cx<'_, Self>) {
        let Some(space) = canvas_space(&cx.env) else { return };
        let bounds = self.mask.bounds;
        if bounds.width() <= 0.0 || bounds.height() <= 0.0 {
            return;
        }
        let painter = ui.content_painter(cx);
        let ctx = painter.painter.ctx();
        let store = TextureStore::<(egui::Id, u64)>::in_context(ctx, STORE_SALT, TextureStoreOptions::frames());
        let (key, revision) = ((cx.id, self.mask.id), Revision::new(self.mask.revision));
        // A second paint of the pass finds the entry at this revision and nothing dirty.
        let texture = match store.state(ctx, &key, revision) {
            TextureState::Ready(texture) => texture,
            state => {
                let partial = state
                    .shown()
                    .and_then(|_| self.mask.take_dirty())
                    .and_then(|(origin, image)| store.put_region(ctx, &key, revision, origin, image));
                match partial {
                    Some(texture) => texture,
                    None => {
                        self.mask.dirty = None;
                        store.put(ctx, key, revision, self.mask.full_image())
                    }
                }
            }
        };
        let (color, share) = match self.tone {
            TrailTone::Shade => (cx.style.shade, SHADE_SHARE),
            TrailTone::Danger => (cx.style.danger, DANGER_SHARE),
            _ => (cx.style.light, LIGHT_SHARE),
        };
        let tint = color.egui().gamma_multiply(share);
        // The mask's texels may reach past the bounds by less than one texel: the quad shows the used part.
        let (u, v) = (
            (bounds.width() / (f64::from(self.mask.size.0) * self.mask.scale)) as f32,
            (bounds.height() / (f64::from(self.mask.size.1) * self.mask.scale)) as f32,
        );
        let corners = space.view.quad(bounds);
        if !corners.iter().all(|p| p.x.is_finite() && p.y.is_finite()) {
            return;
        }
        let uv = [pos2(0.0, 0.0), pos2(u, 0.0), pos2(u, v), pos2(0.0, v)];
        let mut mesh = Mesh::with_texture(texture.id);
        mesh.vertices.extend(corners.iter().zip(uv).map(|(pos, uv)| Vertex { pos: *pos, uv, color: tint }));
        mesh.indices.extend([0, 1, 2, 0, 2, 3]);
        painter.painter.add(Shape::mesh(mesh));
    }

    fn access(&self, access: &mut Access, _: &Cx<'_, Self>) {
        access.role(Role::None);
    }

    fn finish(self, cx: Cx<'_, Self>) -> Response {
        cx.response.clone()
    }
}
