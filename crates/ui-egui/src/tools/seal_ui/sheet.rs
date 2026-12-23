//! Small pictures of pages with seals on them, drawn here for the previews of the seal dialogs: what is shown is laid out by
//! the same rules that place the seals.

use egui::Color32;
use halopdf_engine::cutout::Picture;
use halopdf_render::RenderedPage;

/// The paper of a page that is not rendered yet or lies under another.
const PAPER: Color32 = Color32::WHITE;
const EDGE: Color32 = Color32::from_rgb(168, 172, 178);
/// The room around the pages.
const GROUND: Color32 = Color32::from_rgb(226, 229, 233);

pub(super) struct Sheet {
    image: egui::ColorImage,
}

/// A box in pixels: left, top, right, bottom.
pub(super) type Area = [f64; 4];

impl Sheet {
    pub(super) fn new(width: usize, height: usize) -> Self {
        Self { image: egui::ColorImage::filled([width.max(1), height.max(1)], GROUND) }
    }

    pub(super) fn into_image(self) -> egui::ColorImage {
        self.image
    }

    /// The pixels of `area` that are on the sheet, as columns and rows.
    fn pixels(&self, area: Area) -> (std::ops::Range<usize>, std::ops::Range<usize>) {
        let [w, h] = self.image.size;
        let within = |a: f64, b: f64, side: usize| {
            let clamp = |v: f64| v.round().clamp(0.0, side as f64) as usize;
            clamp(a)..clamp(b).max(clamp(a))
        };
        (within(area[0], area[2], w), within(area[1], area[3], h))
    }

    fn fill(&mut self, area: Area, color: Color32) {
        let (columns, rows) = self.pixels(area);
        let w = self.image.size[0];
        for y in rows {
            self.image.pixels[y * w + columns.start..y * w + columns.end].fill(color);
        }
    }

    /// A page at `area`: its raster when there is one, white paper else, with an edge around it.
    pub(super) fn page(&mut self, area: Area, raster: Option<&RenderedPage>) {
        self.fill([area[0] - 1.0, area[1] - 1.0, area[2] + 1.0, area[3] + 1.0], EDGE);
        self.fill(area, PAPER);
        let Some(raster) = raster.filter(|r| r.width > 0 && r.height > 0) else { return };
        let (columns, rows) = self.pixels(area);
        let (w, wide, high) = (self.image.size[0], area[2] - area[0], area[3] - area[1]);
        let source = raster.rgba.as_chunks::<4>().0;
        for y in rows {
            let v = (((y as f64 + 0.5 - area[1]) / high * f64::from(raster.height)) as usize).min(raster.height as usize - 1);
            for x in columns.clone() {
                let u = (((x as f64 + 0.5 - area[0]) / wide * f64::from(raster.width)) as usize).min(raster.width as usize - 1);
                if let Some([r, g, b, _]) = source.get(v * raster.width as usize + u) {
                    self.image.pixels[y * w + x] = Color32::from_rgb(*r, *g, *b);
                }
            }
        }
    }

    /// The columns `from..to` of `mark` over `area`; what is under it shows through `ink`.
    pub(super) fn mark(&mut self, area: Area, mark: &Picture, (from, to): (u32, u32), ink: bool) {
        const TIMES: usize = 3;
        let (columns, rows) = self.pixels(area);
        let (w, wide, high) = (self.image.size[0], area[2] - area[0], area[3] - area[1]);
        let (mark_w, mark_h) = (mark.width() as usize, mark.height() as usize);
        let source = mark.rgba().as_chunks::<4>().0;
        for y in rows {
            for x in columns.clone() {
                // The mean of the marks' pixels under this one.
                let mut sum = [0.0f32; 4];
                for k in 0..TIMES * TIMES {
                    let part = |i: usize| (i as f64 + 0.5) / TIMES as f64;
                    let across = (x as f64 + part(k % TIMES) - area[0]) / wide;
                    let down = (y as f64 + part(k / TIMES) - area[1]) / high;
                    let u = (f64::from(from) + across * f64::from(to - from)).clamp(0.0, (mark_w - 1) as f64) as usize;
                    let v = ((down * mark_h as f64).max(0.0) as usize).min(mark_h - 1);
                    let [r, g, b, a] = source[v * mark_w + u].map(f32::from);
                    let a = a / 255.0;
                    sum = [sum[0] + r * a, sum[1] + g * a, sum[2] + b * a, sum[3] + a];
                }
                let share = 1.0 / (TIMES * TIMES) as f32;
                let under = self.image.pixels[y * w + x];
                let over = |mark: f32, under: u8| {
                    let under = f32::from(under);
                    let mark = if ink { mark * under / 255.0 } else { mark };
                    (mark * share + under * (1.0 - sum[3] * share)).round().clamp(0.0, 255.0) as u8
                };
                self.image.pixels[y * w + x] = Color32::from_rgb(over(sum[0], under.r()), over(sum[1], under.g()), over(sum[2], under.b()));
            }
        }
    }

    /// Light squares on a lighter ground, which show through what is clear.
    pub(super) fn squares(&mut self, side: usize) {
        let w = self.image.size[0];
        for (i, pixel) in self.image.pixels.iter_mut().enumerate() {
            let odd = (i % w / side + i / w / side) % 2 == 1;
            *pixel = if odd { Color32::from_gray(222) } else { Color32::WHITE };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_is_laid_over_the_page_in_its_own_shape() {
        // Red on the left, clear on the right.
        let mark = Picture::new(2, 1, vec![200, 0, 0, 255, 0, 0, 0, 0]).unwrap();
        let mut sheet = Sheet::new(40, 20);
        sheet.page([2.0, 2.0, 38.0, 18.0], None);
        sheet.mark([10.0, 5.0, 30.0, 15.0], &mark, (0, 2), false);
        let image = sheet.into_image();
        let at = |x: usize, y: usize| image.pixels[y * 40 + x];
        assert_eq!((at(12, 10), at(28, 10), at(12, 3)), (Color32::from_rgb(200, 0, 0), PAPER, PAPER));
        assert_eq!((at(1, 1), at(0, 0)), (EDGE, GROUND));
        // Ink darkens what is under it and hides nothing.
        for (ink, under) in [(false, 200), (true, 0)] {
            let mut sheet = Sheet::new(40, 20);
            sheet.fill([0.0, 0.0, 40.0, 20.0], Color32::BLACK);
            sheet.mark([10.0, 5.0, 30.0, 15.0], &mark, (0, 2), ink);
            assert_eq!(sheet.into_image().pixels[10 * 40 + 12].r(), under);
        }
        // Off the sheet nothing is drawn, and nothing breaks.
        let mut sheet = Sheet::new(4, 4);
        sheet.mark([-10.0, -10.0, 50.0, 50.0], &mark, (0, 2), false);
        sheet.page([100.0, 100.0, 90.0, 90.0], None);
    }
}
