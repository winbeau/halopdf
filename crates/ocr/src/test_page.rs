//! Draws the pages the tests read.

use crate::{OcrImage, Tilted};

/// A page text is set on, in any colour and direction.
pub struct Page {
    pub w: usize,
    pub h: usize,
    px: Vec<[f32; 3]>,
}

impl Page {
    pub fn new(w: usize, h: usize) -> Page {
        Page { w, h, px: vec![[250.0; 3]; w * h] }
    }

    /// Set `text` in Inter, `size` pixels to the em, from the start of its baseline `at` along a line that falls by
    /// `degrees`. The ink hides `strength` of what is under it. Gives the box from the capitals' top to the baseline.
    pub fn set(&mut self, text: &str, at: [f64; 2], degrees: f64, size: f64, ink: [u8; 3], strength: f32) -> Tilted {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let line = Tilted { origin: at, along: [cos, sin], down: [-sin, cos], size: [0.0; 2] };
        let mut pen = 0.0;
        for c in text.chars() {
            let glyph = halopdf_fonts::glyph_at(halopdf_fonts::INTER_REGULAR, 0, &[], c).unwrap();
            let contours: Vec<Vec<[f64; 2]>> =
                glyph.contours.iter().map(|c| c.iter().map(|p| line.point([pen + size * p[0], -size * p[1]])).collect()).collect();
            self.fill(&contours, ink, strength);
            pen += size * glyph.width;
        }
        line.part([0.0, -0.727 * size, pen, 0.0])
    }

    /// A ring around `centre`.
    pub fn ring(&mut self, centre: [f64; 2], radius: f64, width: f64, ink: [u8; 3]) {
        let round = |radius: f64, way: f64| {
            (0..120)
                .map(|k| (way * f64::from(k) * 3.0).to_radians().sin_cos())
                .map(|(s, c)| [centre[0] + radius * c, centre[1] + radius * s])
                .collect()
        };
        self.fill(&[round(radius + 0.5 * width, 1.0), round(radius - 0.5 * width, -1.0)], ink, 1.0);
    }

    /// Lay ink on the inside of `contours`, which darkens what is under it (the nonzero winding rule).
    fn fill(&mut self, contours: &[Vec<[f64; 2]>], ink: [u8; 3], strength: f32) {
        const FINE: usize = 4;
        let points = || contours.iter().flatten();
        let (top, bottom) = points().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[1]), b.max(p[1])));
        let mut row = vec![0.0f32; self.w];
        for y in top.max(0.0) as usize..bottom.ceil().clamp(0.0, self.h as f64) as usize {
            row.fill(0.0);
            for fine in 0..FINE {
                let v = y as f64 + (fine as f64 + 0.5) / FINE as f64;
                let sides = contours.iter().flat_map(|c| c.iter().zip(c.iter().cycle().skip(1))).filter(|(a, b)| (a[1] <= v) != (b[1] <= v));
                let mut cuts: Vec<(f64, i32)> =
                    sides.map(|(a, b)| (a[0] + (v - a[1]) * (b[0] - a[0]) / (b[1] - a[1]), if a[1] < b[1] { 1 } else { -1 })).collect();
                cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut winding = 0;
                for pair in cuts.windows(2) {
                    winding += pair[0].1;
                    let (from, to) = (pair[0].0.clamp(0.0, self.w as f64), pair[1].0.clamp(0.0, self.w as f64));
                    for x in (from as usize..to.ceil() as usize).filter(|_| winding != 0) {
                        row[x] += ((to.min(x as f64 + 1.0) - from.max(x as f64)) / FINE as f64) as f32;
                    }
                }
            }
            for (p, share) in self.px[y * self.w..(y + 1) * self.w].iter_mut().zip(&row).filter(|(_, share)| **share > 0.0) {
                (0..3).for_each(|c| p[c] *= 1.0 - share.min(1.0) * strength * (1.0 - f32::from(ink[c]) / 255.0));
            }
        }
    }

    pub fn image(&self) -> OcrImage {
        let rgba = self.px.iter().flat_map(|p| [p[0] as u8, p[1] as u8, p[2] as u8, 255]).collect();
        OcrImage::new(self.w as u32, self.h as u32, rgba).unwrap()
    }
}
