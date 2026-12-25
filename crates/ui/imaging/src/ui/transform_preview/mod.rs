//! The moving pixels of a transform drawn through a quad ([`TransformPreview`]).
//!
//! The app reads its layer's pixels once per session into [`PreviewPixels`] and uploads them as
//! [`PreviewTextures`] (a mip chain built on demand). Every pass, [`TransformPreview`] draws them
//! through the session's [quad](PreviewMap::quad) under the guides and the box. The preview never changes the document.
//!
//! ```no_run
//! use halopdf_imaging::ui::transform_preview::{PreviewMap, PreviewPixels, PreviewTextures, TransformPreview};
//! use halopdf_ui::contract::Show as _;
//! use halopdf_ui::primitives::Serials;
//! # fn demo(ui: &mut egui::Ui, canvas_rect: egui::Rect, image: egui::ColorImage, quad: [halopdf_behavior::kurbo::Point; 4]) {
//! // Once per session, with the `Serials` the owner of the previews holds:
//! let mut serials = Serials::default();
//! let textures = PreviewTextures::new(&mut serials, "ft-preview", PreviewPixels::new(image, [1.0, 1.0]));
//! // Every pass, in the canvas body under the guides and the box:
//! TransformPreview::new("Moving layer", &textures).map(PreviewMap::quad(quad)).opacity(0.8).clip([800, 600]).show_at(ui, canvas_rect);
//! # }
//! ```

mod maps;
#[cfg(feature = "suite")]
pub(crate) mod stories;
mod textures;

use egui::epaint::Vertex;
use egui::{Color32, Mesh, Response, Shape, TextureId};
use halopdf_behavior::kurbo::Point;
use halopdf_behavior::{CanvasView, Input, Metrics};
use halopdf_ui::canvas::canvas_space;
use halopdf_ui::contract::{Access, Common, Component, Cx, MeasureCx, PaintUi, Props as _, Role};
use halopdf_ui::primitives::{ContentPainterCx, PaintSlot};
use halopdf_ui::runtime::env::Label;
use halopdf_ui::style::{ComponentStyle, StyleCx};

use maps::clip_to_canvas;
pub use maps::{PreviewMap, PreviewMesh};
pub use textures::{PreviewDisplay, PreviewPixels, PreviewTextures, TextureChoice};

/// The preview's algorithm constants (LC23, LC24): choices of how finely to sample, not look, so
/// not tokens. Values are PhotoCraft's.
#[non_exhaustive]
pub struct PreviewQuality;

impl PreviewQuality {
    /// Cells per side of a quad's preview mesh: keeps perspective previews straight
    /// (PhotoCraft `transform_tool/draw.rs:114`).
    pub const QUAD_CELLS: usize = 24;
    /// Deepest mip level: 4096 times smaller (PhotoCraft `transform_tex.rs:75`).
    pub const MIP_LEVELS: u32 = 12;
    /// A source pixel shown at this many screen pixels or more counts as zoomed in.
    pub const CRISP_ZOOM: f32 = 2.0;
    /// At most this enlargement by the transform keeps the zoomed-in pixels crisp.
    pub const CRISP_SCALE: f32 = 1.05;
    /// Below this many screen pixels per source pixel a mip level is used.
    pub const MIP_BELOW: f32 = 0.5;
}

/// The style of the transform preview: it has no look of its own.
#[derive(Clone, Debug, PartialEq, ComponentStyle)]
#[non_exhaustive]
pub struct PreviewStyle {
    #[style(metrics)]
    metrics: Metrics,
}

/// The moving pixels of a transform drawn through a map, as image content under the guides and
/// the box (PhotoCraft draws them before the guides so a guide stays visible across the layer).
/// Show it at the canvas's rect in the canvas body; the host shows a `RasterDisplay` of the layers
/// above the moving one right after it (show order is paint order).
///
/// - The texture level and filter follow the on-screen size of a source pixel
///   ([`PreviewTextures::choose`]): a mip level when shrinking below ½, level 0 bilinear around
///   1:1, level 0 nearest at zoom ≥ 2 with the transform enlarging by at most 1.05, and always
///   level 0 nearest with [`nearest`](Self::nearest).
/// - The mesh is clipped to the canvas in document space ([`clip`](Self::clip)), also under a
///   turned view; quad cells with a corner past the horizon (a Distort dragged behind the eye)
///   are left out.
/// - [`opacity`](Self::opacity) tints every vertex white with that alpha (layer opacity × fill).
/// - No pointer, key or accessibility node: image content.
#[derive(halopdf_ui::contract::Component, halopdf_ui::contract::Props)]
#[component(canvas_control, content_painter)]
pub struct TransformPreview<'a> {
    #[common]
    common: Common,
    textures: &'a PreviewTextures,
    /// Where the source goes; nothing is drawn without a map.
    #[prop]
    map: Option<PreviewMap>,
    /// The layer's opacity times its fill, 0 to 1; 1 by default.
    #[prop(quantity = "fraction")]
    opacity: f32,
    /// Nearest Neighbor interpolation: level 0 with nearest filtering at every zoom. The app passes the draw
    /// session's `Interpolation::NearestNeighbor` as a bool: the imaging library cannot name the drawing library's
    /// type.
    #[prop]
    nearest: bool,
    /// The document's size in pixels: nothing is drawn past its edges.
    #[prop]
    clip: Option<[u32; 2]>,
    /// A convex quadrilateral in document space limiting the visible preview.
    #[prop]
    clip_quad: Option<[Point; 4]>,
    /// A convex quadrilateral in normalized source coordinates, clipped before transformation.
    #[prop]
    source_clip: Option<[Point; 4]>,
    /// The monitor conversion of the displayed upload; the mip levels stay raw.
    #[prop]
    display: Option<&'a PreviewDisplay>,
    /// The preview paints in the canvas's picture slot, under every canvas control of the body (the grid and guides
    /// draw over the moving pixels), when the canvas space carries a slot; otherwise it paints in place.
    #[prop(flag, name = "picture")]
    under_controls: bool,
}

impl<'a> TransformPreview<'a> {
    /// The preview of `textures`, named `label`; nothing is drawn until a [`map`](Self::map) is set.
    pub fn new(label: impl Into<Label>, textures: &'a PreviewTextures) -> Self {
        TransformPreview {
            common: Common::new(),
            textures,
            map: None,
            opacity: 1.0,
            nearest: false,
            clip: None,
            clip_quad: None,
            source_clip: None,
            display: None,
            under_controls: false,
        }
        .label(label)
    }
}

impl Component for TransformPreview<'_> {
    const ROLE: Role = Role::GRAPHICS_OBJECT;
    const ALT_ROLES: &'static [Role] = &[Role::None];
    const INPUT: Input = Input::Display;
    const PARTS: bool = false;
    const STOPS: bool = false;
    const OVERLAYS: bool = false;
    type Style = PreviewStyle;
    type Output = Response;

    fn style(_: &StyleCx<'_>, _: TransformPreviewStyleKey) -> PreviewStyle {
        PreviewStyle { metrics: Metrics::new() }
    }

    fn measure(&mut self, _: &MeasureCx<'_, Self>) -> egui::Vec2 {
        egui::Vec2::ZERO
    }

    fn paint(&mut self, ui: &mut PaintUi<'_>, cx: &Cx<'_, Self>) {
        // pc: crates/ui-egui/src/tools/transform_tool/draw.rs:113 (the quad mesh), :118 (texture
        // pick), :83 (`front_vertices`), :395 (`clip_to_canvas`).
        let (Some(map), Some(space)) = (self.map, canvas_space(&cx.env)) else { return };
        let view = space.view;
        let painter = ui.content_painter(cx);
        let ctx = painter.painter.ctx().clone();
        let first = (self.under_controls && space.picture_slot().is_some()).then(|| PaintSlot::reserve(&painter.painter));
        let device = space.pixels_per_point;
        let zoom = view.zoom as f32 * device;
        let scale = map.source_scale(self.textures.size());
        let tint = Color32::from_white_alpha((self.opacity.clamp(0.0, 1.0) * 255.0).round() as u8);

        let choice = PreviewTextures::choose(zoom, scale, self.nearest);
        let Some((texture, uv)) = self.textures.pick(&ctx, choice, self.display) else { return };
        let mesh = map.build(uv);
        let mesh = match self.source_clip {
            Some(clip) => mesh.clipped_to_source(clip, uv),
            None => mesh,
        };
        add_mesh(&painter, mesh, texture, tint, self.clip, self.clip_quad, &view);
        if let Some(first) = first {
            space.paint_picture(&ctx, first.take_after(&ctx));
        }
    }

    fn access(&self, access: &mut Access, _: &Cx<'_, Self>) {
        access.role(Role::None);
    }

    fn finish(self, cx: Cx<'_, Self>) -> Response {
        cx.response.clone()
    }
}

/// `mesh` clipped to the canvas in document space, mapped through `view` and added to the painter.
fn add_mesh(
    painter: &ContentPainterCx<'_>,
    mesh: PreviewMesh,
    texture: TextureId,
    tint: Color32,
    canvas: Option<[u32; 2]>,
    quad: Option<[Point; 4]>,
    view: &CanvasView,
) {
    let mesh = match canvas {
        Some(canvas) => clip_to_canvas(mesh, canvas),
        None => mesh,
    };
    let mesh = match quad {
        Some(quad) => mesh.clipped_to_quad(quad),
        None => mesh,
    };
    let mut out = Mesh::with_texture(texture);
    out.vertices =
        mesh.points.iter().zip(&mesh.uv).map(|(p, uv)| Vertex { pos: view.to_screen(*p), uv: egui::pos2(uv[0], uv[1]), color: tint }).collect();
    out.indices = mesh.indices;
    painter.painter.add(Shape::mesh(out));
}
