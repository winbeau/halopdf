//! [`PreviewMap`]: where a transform preview's source goes, and the mesh it is drawn with (task
//! TR-T10).

use halopdf_behavior::geometry::Homography;
use halopdf_behavior::kurbo::{Point, Rect};

use super::PreviewQuality;

/// Where the preview's source goes, in document units. The texture covers the source frame; each
/// map says where every point of it lands.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum PreviewMap {
    /// Free Transform: the source frame's corners onto a box's corners (clockwise from the top
    /// left), through the homography; a `QUAD_CELLS` × `QUAD_CELLS` mesh keeps perspective
    /// straight, cells with a corner past the horizon left out.
    Quad([Point; 4]),
}

impl PreviewMap {
    /// A box: the source frame's corners onto `quad`.
    pub fn quad(quad: [Point; 4]) -> Self {
        PreviewMap::Quad(quad)
    }

    /// How much the map enlarges a source pixel, for the texture level: the quad's largest side
    /// ratio to the source frame (PhotoCraft `quad_scale`).
    pub fn source_scale(&self, source: [usize; 2]) -> f32 {
        // pc: crates/ui-egui/src/tools/transform_tool/options_bar.rs:9 (`quad_scale`).
        let PreviewMap::Quad(q) = self;
        let (w0, h0) = ((source[0] as f64).max(1e-9), (source[1] as f64).max(1e-9));
        let len = |a: Point, b: Point| (b - a).hypot();
        let s = (len(q[0], q[1]) / w0).max(len(q[3], q[2]) / w0).max(len(q[0], q[3]) / h0).max(len(q[1], q[2]) / h0);
        if s.is_finite() { s as f32 } else { 1.0 }
    }

    /// The mesh to draw: positions, rest positions, texture coordinates within `uv` (the level's extent covering the source) and triangles in
    /// drawing order.
    pub fn build(&self, uv: [f32; 2]) -> PreviewMesh {
        // pc: crates/ui-egui/src/tools/transform_tool/draw.rs:113 (quad), :83 (`front_vertices`).
        let PreviewMap::Quad(quad) = self;
        quad_mesh(quad, uv)
    }
}

/// A preview mesh in document units, before it is clipped and mapped to the screen.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct PreviewMesh {
    /// Where each vertex is drawn.
    pub points: Vec<Point>,
    /// Where each vertex sits with no transform (the displacement order reads it).
    pub rest: Vec<Point>,
    /// The texture coordinate of each vertex.
    pub uv: Vec<[f32; 2]>,
    /// Triangles, three indices each, in drawing order.
    pub indices: Vec<u32>,
}

impl PreviewMesh {
    /// Clips to a quadrilateral in normalized source texture coordinates.
    #[must_use]
    pub fn clipped_to_source(self, quad: [Point; 4], extent: [f32; 2]) -> PreviewMesh {
        if !extent.iter().all(|v| v.is_finite() && *v > 0.0) {
            return PreviewMesh::default();
        }
        let quad = quad.map(|p| Point::new(p.x * f64::from(extent[0]), p.y * f64::from(extent[1])));
        clip_quad(self, quad, true)
    }

    /// Clips the preview to a convex quadrilateral in document space.
    #[must_use]
    pub fn clipped_to_quad(self, quad: [Point; 4]) -> PreviewMesh {
        clip_to_quad(self, quad)
    }
}

/// Two triangles per cell of a `row`-wide grid of vertices, in row order, for the cells whose four
/// corners `keep`.
fn grid_triangles(row: usize, rows: usize, keep: impl Fn(usize) -> bool) -> Vec<u32> {
    let mut out = Vec::new();
    for j in 0..rows.saturating_sub(1) {
        for i in 0..row.saturating_sub(1) {
            let a = j * row + i;
            if ![a, a + 1, a + row, a + row + 1].into_iter().all(&keep) {
                continue;
            }
            out.extend([a, a + 1, a + row + 1, a, a + row + 1, a + row].map(|k| k as u32));
        }
    }
    out
}

fn quad_mesh(quad: &[Point; 4], uv: [f32; 2]) -> PreviewMesh {
    let Some(h) = Homography::unit_to_quad(*quad) else { return PreviewMesh::default() };
    let n = PreviewQuality::QUAD_CELLS;
    let ahead = front_vertices(&h, n);
    let mut mesh = PreviewMesh::default();
    for j in 0..=n {
        for i in 0..=n {
            let unit = Point::new(i as f64 / n as f64, j as f64 / n as f64);
            mesh.points.push(h.apply(unit));
            mesh.rest.push(unit);
            mesh.uv.push([unit.x as f32 * uv[0], unit.y as f32 * uv[1]]);
        }
    }
    // A cell with a corner past the horizon would stretch across the canvas.
    mesh.indices = grid_triangles(n + 1, n + 1, |k| ahead.get(k).copied().unwrap_or(false));
    mesh
}

/// For an `n` × `n` grid of cells over the unit square mapped by `h` (`(n + 1)²` vertices, row by
/// row): whether each vertex lands in front of the horizon (`Homography::apply_in_front`). A
/// Distort dragged past the horizon sends the rest of the image to the far side, where its cells
/// would wrap round infinity.
pub(super) fn front_vertices(h: &Homography, n: usize) -> Vec<bool> {
    let unit = Rect::new(0.0, 0.0, 1.0, 1.0);
    (0..=n)
        .flat_map(|j| (0..=n).map(move |i| Point::new(i as f64 / n as f64, j as f64 / n as f64)))
        .map(|p| h.apply_in_front(p, unit).is_some())
        .collect()
}

/// `mesh` with every triangle cut to the document `canvas` (0, 0)–(width, height) in document
/// space, so the cut follows a turned view.
pub(super) fn clip_to_canvas(mesh: PreviewMesh, canvas: [u32; 2]) -> PreviewMesh {
    let (w, h) = (f64::from(canvas[0]), f64::from(canvas[1]));
    clip_to_quad(mesh, [Point::new(0.0, 0.0), Point::new(w, 0.0), Point::new(w, h), Point::new(0.0, h)])
}

fn clip_to_quad(mesh: PreviewMesh, quad: [Point; 4]) -> PreviewMesh {
    clip_quad(mesh, quad, false)
}

fn clip_quad(mesh: PreviewMesh, quad: [Point; 4], source: bool) -> PreviewMesh {
    let cross = |a: Point, b: Point, p: Point| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
    let area: f64 = (0..4).map(|i| quad[i].x * quad[(i + 1) % 4].y - quad[(i + 1) % 4].x * quad[i].y).sum();
    if !area.is_finite() || area.abs() < 1e-12 || (0..4).any(|i| cross(quad[i], quad[(i + 1) % 4], quad[(i + 2) % 4]) * area < 0.0) {
        return PreviewMesh::default();
    }
    let distance = |edge: usize, p: Point| cross(quad[edge], quad[(edge + 1) % 4], p) * area.signum();
    let inside = |p: &Point| (0..4).all(|edge| distance(edge, *p) >= 0.0);
    let entirely_inside =
        if source { mesh.uv.iter().all(|uv| inside(&Point::new(f64::from(uv[0]), f64::from(uv[1])))) } else { mesh.points.iter().all(inside) };
    if entirely_inside {
        return mesh;
    }
    #[derive(Clone, Copy)]
    struct Vertex {
        point: Point,
        rest: Point,
        uv: [f32; 2],
    }
    let vertex = |k: u32| {
        let k = k as usize;
        Some(Vertex { point: *mesh.points.get(k)?, rest: *mesh.rest.get(k)?, uv: *mesh.uv.get(k)? })
    };
    let mut out = PreviewMesh::default();
    for tri in mesh.indices.as_chunks::<3>().0 {
        let Some(mut poly) = tri.iter().map(|&k| vertex(k)).collect::<Option<Vec<_>>>() else { continue };
        // Clip each triangle against the four edges, interpolating its texture coordinates.
        for edge in 0..4 {
            let dist = |v: &Vertex| distance(edge, if source { Point::new(f64::from(v.uv[0]), f64::from(v.uv[1])) } else { v.point });
            let mut next = Vec::with_capacity(poly.len() + 2);
            for (k, a) in poly.iter().enumerate() {
                let Some(b) = poly.get((k + 1) % poly.len()) else { continue };
                let (da, db) = (dist(a), dist(b));
                if da >= 0.0 {
                    next.push(*a);
                }
                if (da >= 0.0) != (db >= 0.0) && da != db {
                    let f = da / (da - db);
                    let f32f = f as f32;
                    next.push(Vertex {
                        point: a.point.lerp(b.point, f),
                        rest: a.rest.lerp(b.rest, f),
                        uv: [a.uv[0] + (b.uv[0] - a.uv[0]) * f32f, a.uv[1] + (b.uv[1] - a.uv[1]) * f32f],
                    });
                }
            }
            poly = next;
        }
        if poly.len() < 3 {
            continue;
        }
        let base = out.points.len() as u32;
        for v in &poly {
            out.points.push(v.point);
            out.rest.push(v.rest);
            out.uv.push(v.uv);
        }
        for k in 1..poly.len() as u32 - 1 {
            out.indices.extend([base, base + k, base + k + 1]);
        }
    }
    out
}
