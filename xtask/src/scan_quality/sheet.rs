//! Draws whole pages for the watermark samples: rows of text in any direction, in layers of ink, on a sheet that was
//! photographed or scanned. It also tells where every letter of them is, which is what the samples are measured against.

use anyhow::{Result, anyhow};
use halopdf_fonts::GlyphOutline;

use super::print::{Page, Type, grown};

/// The way a row of text runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    /// Along a line that falls by so many degrees.
    Straight(f64),
    /// Upright characters, one under the other.
    Stacked,
    /// Round a circle of this radius (to the baseline), the middle of the row at its top.
    Round(f64),
}

/// The layer of ink a row or a shape belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Body,
    /// The watermark.
    Mark,
    /// A seal, pressed over what is printed.
    Seal,
}

#[derive(Clone)]
pub struct Row {
    pub text: String,
    pub set: Type,
    pub kind: Kind,
    pub ink: [u8; 3],
    /// How much of what is under it the ink hides.
    pub strength: f64,
    pub way: Way,
    /// Where its baseline starts, or the middle of its circle.
    pub at: [f64; 2],
    /// How much further apart than the face says the letters are (ems).
    pub tracking: f64,
    /// Only the letters' outlines are drawn, so wide (pixels).
    pub hollow: Option<f64>,
}

/// What is drawn besides text.
#[derive(Clone, Copy)]
pub enum Shape {
    Line { from: [f64; 2], to: [f64; 2], width: f64 },
    Ring { centre: [f64; 2], radius: f64, width: f64 },
    Star { centre: [f64; 2], radius: f64 },
}

#[derive(Clone, Copy)]
pub struct Paper {
    pub colour: [f64; 3],
    /// How much darker it is in the corner that is furthest from the light.
    pub shade: f64,
    /// How strong the fine pattern printed on it is.
    pub web: f64,
    /// How far a pixel is off, usually (levels).
    pub grain: f64,
}

/// A page before it is scanned.
#[derive(Clone)]
pub struct Sheet {
    pub size: (usize, usize),
    pub paper: Paper,
    pub shapes: Vec<(Shape, Kind, [u8; 3])>,
    pub rows: Vec<Row>,
    /// The watermark lies over the text, not under it.
    pub over: bool,
    /// How far the sheet lay turned: degrees, clockwise.
    pub turned: f64,
    pub blur: f64,
    pub quality: u8,
    /// How much larger the picture was made after it was compressed.
    pub grown: Option<f64>,
    /// Which of the ways the grain of the paper may fall it has.
    pub grain: u64,
    /// How much of its ink a watermark has lost in places, as a faint print does (0 to 1).
    pub worn: f64,
    /// How much the camera sharpened the picture, which leaves a pale rim around dark ink.
    pub sharp: f64,
}

/// A letter on the page: its corners, from its top left clockwise as it is read.
#[derive(Clone, Copy, Debug)]
pub struct Letter {
    pub c: char,
    pub corners: [[f64; 2]; 4],
}

impl Letter {
    pub fn middle(&self) -> [f64; 2] {
        [0, 1].map(|k: usize| self.corners.iter().map(|c| c[k]).sum::<f64>() / 4.0)
    }

    pub fn holds(&self, p: [f64; 2]) -> bool {
        let sides = self.corners.iter().zip(self.corners.iter().cycle().skip(1));
        let turns: Vec<f64> = sides.map(|(a, b)| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])).collect();
        turns.iter().all(|t| *t >= 0.0) || turns.iter().all(|t| *t <= 0.0)
    }
}

/// Where a letter is set: its origin, the way it reads and the way down.
#[derive(Clone, Copy)]
struct Spot {
    origin: [f64; 2],
    along: [f64; 2],
    down: [f64; 2],
}

impl Spot {
    /// The point `x` along and `up` from the origin.
    fn at(&self, x: f64, up: f64) -> [f64; 2] {
        [0, 1].map(|k: usize| self.origin[k] + x * self.along[k] - up * self.down[k])
    }
}

/// Whether `c` fills a square.
fn is_square(c: char) -> bool {
    matches!(c, '\u{2e80}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ffef}')
}

impl Row {
    fn glyphs(&self) -> Result<Vec<(char, GlyphOutline)>> {
        let weight = self.set.weight.map(|v| (*b"wght", v));
        let glyph =
            |c| halopdf_fonts::glyph_at(&self.set.font, self.set.index, weight.as_slice(), c).map_err(|e| anyhow!("{c:?} in a sample font: {e:?}"));
        self.text.chars().map(|c| Ok((c, glyph(c)?))).collect()
    }

    /// The row's letters and where each is set on the sheet as it lies straight.
    fn set(&self) -> Result<Vec<(char, GlyphOutline, Spot)>> {
        let glyphs = self.glyphs()?;
        let size = self.set.size;
        let wide = |g: &GlyphOutline| (g.width + self.tracking) * size;
        let mut pen = 0.0;
        let all: f64 = glyphs.iter().map(|(_, g)| wide(g)).sum();
        let mut out = Vec::with_capacity(glyphs.len());
        for (c, g) in glyphs {
            let spot = match self.way {
                Way::Straight(falls) => {
                    let (sin, cos) = falls.to_radians().sin_cos();
                    Spot { origin: [self.at[0] + pen * cos, self.at[1] + pen * sin], along: [cos, sin], down: [-sin, cos] }
                }
                Way::Stacked => Spot { origin: [self.at[0], self.at[1] + pen], along: [1.0, 0.0], down: [0.0, 1.0] },
                Way::Round(radius) => {
                    let (sin, cos) = ((pen + 0.5 * g.width * size - 0.5 * (all - self.tracking * size)) / radius).sin_cos();
                    let half = 0.5 * g.width * size;
                    let origin = [self.at[0] + radius * sin - half * cos, self.at[1] - radius * cos - half * sin];
                    Spot { origin, along: [cos, sin], down: [-sin, cos] }
                }
            };
            pen += wide(&g);
            out.push((c, g, spot));
        }
        Ok(out)
    }

    /// How much the row's letters are turned: degrees, clockwise. `None` for one that runs round.
    pub fn falls(&self) -> Option<f64> {
        match self.way {
            Way::Straight(falls) => Some(falls),
            Way::Stacked => Some(0.0),
            Way::Round(_) => None,
        }
    }
}

/// How much of each pixel of a part of the page some ink covers.
#[derive(Clone, Default)]
pub struct Cover {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    v: Vec<f32>,
}

/// Rows of points looked at in a pixel.
const FINE: usize = 5;

impl Cover {
    /// Nothing yet, with room for `points` and `more` pixels around them, on a page of `size`.
    fn around<'a>(points: impl Iterator<Item = &'a [f64; 2]>, more: f64, (w, h): (usize, usize)) -> Cover {
        let b = points.fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]);
        let within = |v: f64, max: usize| v.clamp(0.0, max as f64) as usize;
        let (x0, y0) = (within((b[0] - more).floor(), w), within((b[1] - more).floor(), h));
        let (x1, y1) = (within((b[2] + more).ceil(), w), within((b[3] + more).ceil(), h));
        let (w, h) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
        Cover { x: x0, y: y0, w, h, v: vec![0.0; w * h] }
    }

    pub fn at(&self, x: usize, y: usize) -> f32 {
        let (Some(x), Some(y)) = (x.checked_sub(self.x), y.checked_sub(self.y)) else { return 0.0 };
        if x < self.w && y < self.h { self.v[y * self.w + x] } else { 0.0 }
    }

    /// The most of it within `reach` pixels of `x`, `y`.
    pub fn most(&self, x: usize, y: usize, reach: usize) -> f32 {
        self.near(x, y, reach).fold(0.0, f32::max)
    }

    /// The least of it within `reach` pixels of `x`, `y`.
    pub fn least(&self, x: usize, y: usize, reach: usize) -> f32 {
        self.near(x, y, reach).fold(1.0, f32::min)
    }

    fn near(&self, x: usize, y: usize, reach: usize) -> impl Iterator<Item = f32> {
        // Far from the ink there is nothing to look at.
        let far = x + reach < self.x || y + reach < self.y || x > self.x + self.w + reach || y > self.y + self.h + reach;
        let rows = if far { 0..1 } else { y.saturating_sub(reach)..y + reach + 1 };
        let columns = if far { 0..1 } else { x.saturating_sub(reach)..x + reach + 1 };
        rows.flat_map(move |y| columns.clone().map(move |x| if far { 0.0 } else { self.at(x, y) }))
    }

    /// It blurred by a normal curve of deviation `sigma` pixels, with room for that around it.
    pub fn soft(&self, sigma: f64) -> Cover {
        let room = (3.0 * sigma).ceil() as usize;
        let (left, top) = (room.min(self.x), room.min(self.y));
        let (w, h) = (self.w + left + room, self.h + top + room);
        let mut px = vec![[0.0; 3]; w * h];
        for (y, row) in self.v.chunks(self.w.max(1)).enumerate() {
            row.iter().enumerate().for_each(|(x, v)| px[(y + top) * w + x + left] = [*v; 3]);
        }
        let v = blurred(px, (w, h), sigma as f32).into_iter().map(|p| p[0]).collect();
        Cover { x: self.x - left, y: self.y - top, w, h, v }
    }

    /// Cover the inside of `contours` (the nonzero winding rule).
    /// Take up to `worn` of the ink away, more in some places than in others that lie a few pixels off.
    fn wear(&mut self, worn: f32) {
        const CELL: usize = 5;
        // A number from 0 to 1 for each corner of a grid, and what lies between them.
        let corner = |x: usize, y: usize| {
            let mut v = (x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (y as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f);
            v = (v ^ v >> 29).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            ((v ^ v >> 32) & 0xffff) as f32 / 65535.0
        };
        let left = |x: usize, y: usize| {
            let (i, j) = (x / CELL, y / CELL);
            let (u, v) = ((x % CELL) as f32 / CELL as f32, (y % CELL) as f32 / CELL as f32);
            let between = |j: usize| corner(i, j) * (1.0 - u) + corner(i + 1, j) * u;
            between(j) * (1.0 - v) + between(j + 1) * v
        };
        for i in 0..self.v.len() {
            let (x, y) = (self.x + i % self.w, self.y + i / self.w);
            self.v[i] *= 1.0 - worn * ((left(x, y) - 0.25) / 0.5).clamp(0.0, 1.0);
        }
    }

    fn fill(&mut self, contours: &[Vec<[f64; 2]>]) {
        let rows = self.h * FINE;
        let mut crossings: Vec<(usize, f64, i32)> = Vec::new();
        for contour in contours {
            for (a, b) in contour.iter().zip(contour.iter().cycle().skip(1)) {
                let (turn, top, bottom) = if a[1] < b[1] { (1, a, b) } else { (-1, b, a) };
                let row = |y: f64| ((y - self.y as f64) * FINE as f64 - 0.5).ceil().clamp(0.0, rows as f64) as usize;
                for row in row(top[1])..row(bottom[1]) {
                    let y = self.y as f64 + (row as f64 + 0.5) / FINE as f64;
                    crossings.push((row, top[0] + (y - top[1]) * (bottom[0] - top[0]) / (bottom[1] - top[1]), turn));
                }
            }
        }
        crossings.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        for row in crossings.chunk_by(|a, b| a.0 == b.0) {
            let mut winding = 0;
            for pair in row.windows(2) {
                winding += pair[0].2;
                if winding != 0 {
                    self.span(pair[0].0 / FINE, pair[0].1 - self.x as f64, pair[1].1 - self.x as f64);
                }
            }
        }
    }

    /// Cover a stretch of one of the fine rows of pixel row `y`.
    fn span(&mut self, y: usize, from: f64, to: f64) {
        let (from, to) = (from.clamp(0.0, self.w as f64), to.clamp(0.0, self.w as f64));
        for x in from as usize..(to.ceil() as usize).min(self.w) {
            let share = (to.min(x as f64 + 1.0) - from.max(x as f64)).max(0.0);
            let v = &mut self.v[y * self.w + x];
            *v = (*v + share as f32 / FINE as f32).min(1.0);
        }
    }

    /// Cover what is within `reach` of the line from `a` to `b`.
    fn stroke(&mut self, a: [f64; 2], b: [f64; 2], reach: f64) {
        let within = |v: f64, from: usize, len: usize| (v - from as f64).clamp(0.0, len as f64) as usize;
        let more = reach + 1.0;
        let columns = within(a[0].min(b[0]) - more, self.x, self.w)..within((a[0].max(b[0]) + more).ceil(), self.x, self.w);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let long = (dx * dx + dy * dy).max(1e-12);
        for y in within(a[1].min(b[1]) - more, self.y, self.h)..within((a[1].max(b[1]) + more).ceil(), self.y, self.h) {
            for x in columns.clone() {
                let p = [(self.x + x) as f64 + 0.5 - a[0], (self.y + y) as f64 + 0.5 - a[1]];
                let t = ((p[0] * dx + p[1] * dy) / long).clamp(0.0, 1.0);
                let away = (p[0] - t * dx).hypot(p[1] - t * dy);
                let v = &mut self.v[y * self.w + x];
                *v = v.max((reach + 0.5 - away).clamp(0.0, 1.0) as f32);
            }
        }
    }

    fn outline(&mut self, contours: &[Vec<[f64; 2]>], reach: f64) {
        for contour in contours {
            contour.iter().zip(contour.iter().cycle().skip(1)).for_each(|(a, b)| self.stroke(*a, *b, reach));
        }
    }
}

impl Sheet {
    /// Where a point of the sheet is on the page, which may lie turned.
    fn lies(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let (sin, cos) = self.turned.to_radians().sin_cos();
        let middle = [0.5 * self.size.0 as f64, 0.5 * self.size.1 as f64];
        let (x, y) = (x - middle[0], y - middle[1]);
        [middle[0] + x * cos - y * sin, middle[1] + x * sin + y * cos]
    }

    /// Every character of `row` with its place in the picture's pixels, and whether all of it is on the page.
    pub fn placed(&self, row: &Row) -> Result<Vec<(Letter, bool)>> {
        let times = self.grown.unwrap_or(1.0);
        let (w, h) = (self.size.0 as f64, self.size.1 as f64);
        let place = |(c, g, spot): (char, GlyphOutline, Spot)| {
            let (high, low) = if is_square(c) { (0.88, -0.12) } else { (0.75, -0.21) };
            let (wide, high, low) = (g.width * row.set.size, high * row.set.size, low * row.set.size);
            let corners = [(0.0, high), (wide, high), (wide, low), (0.0, low)].map(|(x, up)| self.lies(spot.at(x, up)));
            let whole = corners.iter().all(|[x, y]| (0.0..w).contains(x) && (0.0..h).contains(y));
            (Letter { c, corners: corners.map(|p| p.map(|v| v * times)) }, whole)
        };
        Ok(row.set()?.into_iter().map(place).collect())
    }

    /// The letters of `row` that are whole on the page.
    pub fn letters(&self, row: &Row) -> Result<Vec<Letter>> {
        Ok(self.placed(row)?.into_iter().filter(|(l, whole)| *whole && !l.c.is_whitespace()).map(|(l, _)| l).collect())
    }

    /// Where the ink of `row` is on the sheet.
    pub fn cover(&self, row: &Row) -> Result<Cover> {
        let mut letters: Vec<Vec<Vec<[f64; 2]>>> = Vec::new();
        for (_, g, spot) in row.set()? {
            let place = |p: &[f64; 2]| self.lies(spot.at(p[0] * row.set.size, p[1] * row.set.size));
            letters.push(g.contours.iter().map(|c| c.iter().map(place).collect()).collect());
        }
        let reach = row.hollow.map_or(row.set.spread, |wide| 0.5 * wide);
        let mut cover = Cover::around(letters.iter().flatten().flatten(), reach + 1.0, self.size);
        for contours in &letters {
            if row.hollow.is_none() {
                cover.fill(contours);
            }
            if reach > 0.0 {
                cover.outline(contours, reach);
            }
        }
        Ok(cover)
    }

    /// Where the ink of `shape` is on the sheet.
    pub fn shape(&self, shape: Shape) -> Cover {
        const SIDES: usize = 180;
        let round = |centre: [f64; 2], radius: f64, k: usize, of: usize| {
            let (sin, cos) = (std::f64::consts::TAU * k as f64 / of as f64).sin_cos();
            self.lies([centre[0] + radius * sin, centre[1] - radius * cos])
        };
        match shape {
            Shape::Line { from, to, width } => {
                let ends = [self.lies(from), self.lies(to)];
                let mut cover = Cover::around(ends.iter(), width, self.size);
                cover.stroke(ends[0], ends[1], 0.5 * width);
                cover
            }
            Shape::Ring { centre, radius, width } => {
                let points: Vec<[f64; 2]> = (0..SIDES).map(|k| round(centre, radius, k, SIDES)).collect();
                let mut cover = Cover::around(points.iter(), width, self.size);
                cover.outline(&[points], 0.5 * width);
                cover
            }
            Shape::Star { centre, radius } => {
                let points: Vec<[f64; 2]> = (0..10).map(|k| round(centre, if k % 2 == 0 { radius } else { 0.4 * radius }, k, 10)).collect();
                let mut cover = Cover::around(points.iter(), 1.0, self.size);
                cover.fill(&[points]);
                cover
            }
        }
    }

    /// The sheet with `rows` on it, scanned.
    pub fn scanned(&self, rows: &[Row]) -> Result<Page> {
        let mut px = self.bare();
        let ink = |rgb: [u8; 3]| rgb.map(|v| f32::from(v) / 255.0);
        let print = |px: &mut Vec<[f32; 3]>, kind: Kind| -> Result<()> {
            let under = kind == Kind::Seal;
            for (shape, _, colour) in self.shapes.iter().filter(|(_, own, _)| *own == kind) {
                self.lay(px, &self.shape(*shape), ink(*colour), 1.0, under);
            }
            for row in rows.iter().filter(|r| r.kind == kind) {
                let mut cover = self.cover(row)?;
                if kind == Kind::Mark && self.worn > 0.0 {
                    cover.wear(self.worn as f32);
                }
                self.lay(px, &cover, ink(row.ink), row.strength as f32, under);
            }
            Ok(())
        };
        let order = if self.over { [Kind::Body, Kind::Seal, Kind::Mark] } else { [Kind::Mark, Kind::Body, Kind::Seal] };
        order.into_iter().try_for_each(|kind| print(&mut px, kind))?;
        let mut state = 0x9e37_79b9_7f4a_7c15u64 ^ self.grain.wrapping_mul(0x2545_f491_4f6c_dd1d);
        let mut speck = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            // Three even throws make nearly a normal one.
            [0, 21, 42].map(|by| (state >> by & 0xffff) as f64 / 65535.0 - 0.5).iter().sum::<f64>() * 2.0
        };
        let grain = self.paper.grain;
        let mut px = blurred(px, self.size, self.blur as f32);
        if self.sharp > 0.0 {
            let soft = blurred(px.clone(), self.size, 1.8);
            let more =
                |(p, soft): (&mut [f32; 3], [f32; 3])| (0..3).for_each(|c| p[c] = (p[c] + self.sharp as f32 * (p[c] - soft[c])).clamp(0.0, 1.0));
            px.iter_mut().zip(soft).for_each(more);
        }
        let values = px.into_iter().map(|p| {
            let off = grain * speck();
            p.map(|v| 255.0 * f64::from(v) + off)
        });
        let page = Page::of(self.size.0, self.size.1, values).compressed(self.quality, self.quality > 90)?;
        Ok(match self.grown {
            Some(times) => grown(&page, times),
            None => page,
        })
    }

    /// The paper alone.
    fn bare(&self) -> Vec<[f32; 3]> {
        let Paper { colour, shade, web, .. } = self.paper;
        let (w, h) = (self.size.0 as f64, self.size.1 as f64);
        let point = |i: usize| {
            let (x, y) = ((i % self.size.0) as f64, (i / self.size.0) as f64);
            let away = ((x / w - 0.35).powi(2) + (y / h - 0.25).powi(2)) / (0.65f64.powi(2) + 0.75f64.powi(2));
            let wave = |x: f64, y: f64| (0.5 + 0.5 * (std::f64::consts::TAU * (y / 11.0 + 1.3 * (x / 43.0).sin())).sin()).powi(6);
            let less = (1.0 - shade * away) * (1.0 - web * (wave(x, y) + wave(y, x)));
            colour.map(|v| (v / 255.0 * less) as f32)
        };
        (0..self.size.0 * self.size.1).map(point).collect()
    }

    /// Lay ink over the page: it hides what is under it, or with `through` is seen through, as a seal's.
    fn lay(&self, px: &mut [[f32; 3]], cover: &Cover, ink: [f32; 3], strength: f32, through: bool) {
        for (y, row) in cover.v.chunks(cover.w.max(1)).enumerate() {
            for (x, share) in row.iter().enumerate().filter(|(_, v)| **v > 0.0) {
                let p = &mut px[(cover.y + y) * self.size.0 + cover.x + x];
                let share = share * strength;
                *p = [0, 1, 2].map(|c| p[c] * (1.0 - share) + share * if through { p[c] * ink[c] } else { ink[c] });
            }
        }
    }
}

/// Blur by a normal curve of deviation `sigma` pixels.
fn blurred(px: Vec<[f32; 3]>, (w, h): (usize, usize), sigma: f32) -> Vec<[f32; 3]> {
    if sigma < 0.05 {
        return px;
    }
    let reach = (3.0 * sigma).ceil() as usize;
    let weights: Vec<f32> = (0..=2 * reach).map(|i| (-0.5 * ((i as f32 - reach as f32) / sigma).powi(2)).exp()).collect();
    let whole: f32 = weights.iter().sum();
    let pass = |px: &[[f32; 3]], at: &dyn Fn(usize, usize) -> usize| -> Vec<[f32; 3]> {
        (0..w * h)
            .map(|i| {
                let near = weights.iter().enumerate().map(|(k, v)| (v / whole, px[at(i, k)]));
                near.fold([0.0; 3], |sum: [f32; 3], (v, p)| [sum[0] + v * p[0], sum[1] + v * p[1], sum[2] + v * p[2]])
            })
            .collect()
    };
    let across = pass(&px, &|i, k| i / w * w + (i % w + k).saturating_sub(reach).min(w - 1));
    pass(&across, &|i, k| (i / w + k).saturating_sub(reach).min(h - 1) * w + i % w)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet() -> Sheet {
        let paper = Paper { colour: [240.0; 3], shade: 0.0, web: 0.0, grain: 0.0 };
        Sheet {
            size: (400, 300),
            paper,
            shapes: Vec::new(),
            rows: Vec::new(),
            over: false,
            turned: 0.0,
            blur: 0.0,
            quality: 100,
            grown: None,
            grain: 0,
            worn: 0.0,
            sharp: 0.0,
        }
    }

    fn row(way: Way, at: [f64; 2]) -> Row {
        let font = std::sync::Arc::new(halopdf_fonts::INTER_REGULAR.to_vec());
        let set = Type { font, index: 0, weight: None, size: 40.0, spread: 0.0 };
        Row { text: "HEH".into(), set, kind: Kind::Body, ink: [0; 3], strength: 1.0, way, at, tracking: 0.0, hollow: None }
    }

    /// Every letter's ink is within the corners given for it, whichever way the row and the sheet lie.
    #[test]
    fn the_corners_of_a_letter_are_around_its_ink() {
        for (turned, way) in
            [(0.0, Way::Straight(0.0)), (3.0, Way::Straight(-35.0)), (0.0, Way::Straight(90.0)), (-2.0, Way::Stacked), (0.0, Way::Round(90.0))]
        {
            let sheet = Sheet { turned, ..sheet() };
            let row = row(way, [160.0, 140.0]);
            let (letters, cover) = (sheet.letters(&row).unwrap(), sheet.cover(&row).unwrap());
            assert_eq!(letters.iter().map(|l| l.c).collect::<String>(), "HEH", "{way:?}");
            let inked = (0..300).flat_map(|y| (0..400).map(move |x| (x, y))).filter(|(x, y)| cover.at(*x, *y) > 0.6);
            let mut seen = [0; 3];
            for (x, y) in inked {
                let on = letters.iter().position(|l| l.holds([x as f64 + 0.5, y as f64 + 0.5]));
                seen[on.unwrap_or_else(|| panic!("ink at {x}, {y} is in no letter: {way:?}"))] += 1;
            }
            assert!(seen.iter().all(|n| *n > 100), "{seen:?} {way:?}");
        }
    }

    #[test]
    fn a_seal_is_seen_through_and_other_ink_hides() {
        let sheet = sheet();
        let whole = |kind| {
            let line = Shape::Line { from: [100.0, 100.0], to: [300.0, 100.0], width: 40.0 };
            let over = Shape::Line { from: [200.0, 40.0], to: [200.0, 160.0], width: 40.0 };
            Sheet { shapes: vec![(line, Kind::Body, [40, 40, 40]), (over, kind, [220, 40, 40])], over: true, ..sheet.clone() }
                .scanned(&[])
                .unwrap()
                .px
        };
        let at = |px: &[[u8; 3]]| px[100 * 400 + 200];
        assert!(at(&whole(Kind::Seal))[0] < 60, "black shows through a seal");
        assert!(at(&whole(Kind::Mark))[0] > 200, "a mark laid over hides it");
    }

    /// A worn mark is fainter in places and nowhere darker, and the text beside it is as it was.
    #[test]
    fn only_a_watermark_wears() {
        let mark = Row { kind: Kind::Mark, ..row(Way::Straight(0.0), [40.0, 90.0]) };
        let text = row(Way::Straight(0.0), [40.0, 220.0]);
        let whole = Sheet { rows: vec![mark, text], ..sheet() };
        let worn = Sheet { worn: 0.9, ..whole.clone() };
        let [a, b] = [&whole, &worn].map(|sheet| sheet.scanned(&sheet.rows).unwrap());
        // How much ink there is beside the paper, which is 240.
        let paler = |rows: std::ops::Range<usize>| {
            let of = |page: &Page| page.px[rows.start * 400..rows.end * 400].iter().map(|p| usize::from(240u8.saturating_sub(p[0]))).sum::<usize>();
            of(&b) as f64 / of(&a) as f64
        };
        assert!((0.3..0.8).contains(&paler(0..130)), "{}", paler(0..130));
        assert!((paler(150..300) - 1.0).abs() < 0.02, "{}", paler(150..300));
    }
}
