//! Prints lines of text in a real typeface and makes the page look scanned or taken from a screen.

use anyhow::{Context, Result, anyhow, bail};
use halopdf_image_codecs::{ChannelLayout, EncodeOptions, Format, Image};

/// Where a sample's text starts, in pixels from the page's left edge.
const LEFT: f64 = 40.0;

/// A picture of 8-bit RGB pixels.
#[derive(Clone, PartialEq)]
pub struct Page {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[u8; 3]>,
}

impl Page {
    fn image(&self) -> Result<Image> {
        Ok(Image::from_u8(self.w as u32, self.h as u32, ChannelLayout::Rgb, self.px.concat())?)
    }

    pub fn png(&self) -> Result<Vec<u8>> {
        Ok(halopdf_image_codecs::encode(&self.image()?, Format::Png, &EncodeOptions::default())?)
    }

    /// The page as it is after it was saved as a JPEG file.
    pub fn compressed(&self, quality: u8, whole_colour: bool) -> Result<Page> {
        let options = EncodeOptions { jpeg_quality: quality, jpeg_chroma_subsampling: !whole_colour, ..EncodeOptions::default() };
        let file = halopdf_image_codecs::encode(&self.image()?, Format::Jpeg, &options)?;
        let image = halopdf_image_codecs::decode(&file)?;
        if image.layout() != ChannelLayout::Rgb || image.dimensions() != (self.w as u32, self.h as u32) {
            bail!("the sample came back from JPEG as something else");
        }
        Ok(Page { px: image.data().as_chunks::<3>().0.to_vec(), ..*self })
    }

    pub fn of(w: usize, h: usize, values: impl Iterator<Item = [f64; 3]>) -> Page {
        Page { w, h, px: values.map(|p| p.map(|v| v.round().clamp(0.0, 255.0) as u8)).collect() }
    }
}

/// A typeface, and how it is set.
#[derive(Clone)]
pub struct Type {
    pub font: std::sync::Arc<Vec<u8>>,
    /// The face of the file, and its weight when the file has many.
    pub index: u32,
    pub weight: Option<f32>,
    /// Pixels to the em.
    pub size: f64,
    /// How far the ink spreads past the outlines (pixels).
    pub spread: f64,
}

/// A line of text and where its baseline is (pixels from the top).
pub struct Line<'a> {
    pub text: &'a str,
    pub set: &'a Type,
    pub base: f64,
}

/// Which points of a page are inked.
struct Ink {
    w: usize,
    h: usize,
    on: Vec<bool>,
}

impl Ink {
    /// `n` points to the pixel each way. `grid`: letters start on whole parts of a pixel this fine. The
    /// page is turned about its middle by `askew` degrees, clockwise.
    fn new((w, h): (usize, usize), n: usize, grid: f64, left: f64, lines: &[Line], askew: f64) -> Result<Ink> {
        let mut ink = Ink { w: w * n, h: h * n, on: vec![false; w * h * n * n] };
        let (sin, cos) = askew.to_radians().sin_cos();
        let middle = [0.5 * w as f64, 0.5 * h as f64];
        let turned = |[x, y]: [f64; 2]| {
            let (x, y) = (x - middle[0], y - middle[1]);
            [middle[0] + x * cos - y * sin, middle[1] + x * sin + y * cos]
        };
        for line in lines {
            let mut pen = left;
            let weight = line.set.weight.map(|v| (*b"wght", v));
            for c in line.text.chars() {
                let glyph = halopdf_fonts::glyph_at(&line.set.font, line.set.index, weight.as_slice(), c)
                    .map_err(|e| anyhow!("{c:?} in the sample font: {e:?}"))?;
                let place = |[x, y]: [f64; 2]| turned([pen + x * line.set.size, line.base - y * line.set.size]).map(|v| v * n as f64);
                let contours: Vec<Vec<[f64; 2]>> = glyph.contours.iter().map(|c| c.iter().map(|p| place(*p)).collect()).collect();
                ink.fill(&contours, line.set.spread * n as f64);
                pen += (glyph.width * line.set.size * grid).round() / grid;
            }
        }
        Ok(ink)
    }

    /// Ink the inside of `contours` (the nonzero winding rule) and all within `spread` points of it.
    fn fill(&mut self, contours: &[Vec<[f64; 2]>], spread: f64) {
        let mut crossings: Vec<Vec<(f64, i32)>> = vec![Vec::new(); self.h];
        for contour in contours {
            for (a, b) in contour.iter().zip(contour.iter().cycle().skip(1)) {
                let (turn, top, bottom) = if a[1] < b[1] { (1, a, b) } else { (-1, b, a) };
                let rows = (top[1] - 0.5).ceil().max(0.0) as usize..((bottom[1] - 0.5).ceil().max(0.0) as usize).min(self.h);
                for row in rows {
                    let y = row as f64 + 0.5;
                    crossings[row].push((top[0] + (y - top[1]) * (bottom[0] - top[0]) / (bottom[1] - top[1]), turn));
                }
            }
        }
        for (row, crossed) in crossings.iter_mut().enumerate() {
            crossed.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut winding = 0;
            for pair in crossed.windows(2) {
                winding += pair[0].1;
                if winding != 0 {
                    self.span(row, pair[0].0, pair[1].0, spread);
                }
            }
        }
    }

    /// Ink a stretch of a row, and round every end of it by `spread`.
    fn span(&mut self, row: usize, from: f64, to: f64, spread: f64) {
        let reach = spread.floor() as i64;
        for dy in -reach..=reach {
            let Some(y) = row.checked_add_signed(dy as isize).filter(|y| *y < self.h) else { continue };
            let more = (spread * spread - (dy * dy) as f64).max(0.0).sqrt();
            let at = |v: f64| (v.ceil().max(0.0) as usize).min(self.w);
            let (from, to) = (at(from - more - 0.5), at(to + more - 0.5));
            if from < to {
                self.on[y * self.w + from..y * self.w + to].fill(true);
            }
        }
    }

    /// The share of ink in each cell of `wide` × `high` points; of a row of cells only the points from
    /// `band` on are looked at, `deep` of them.
    fn shares(&self, wide: usize, high: usize, (band, deep): (usize, usize)) -> Vec<f64> {
        let (w, h) = (self.w / wide, self.h / high);
        let mut out = vec![0.0; w * h];
        for (y, row) in self.on.chunks(self.w).enumerate().filter(|(y, _)| (band..band + deep).contains(&(y % high))) {
            for (x, _) in row.iter().enumerate().filter(|(_, on)| **on) {
                out[y / high * w + x / wide] += 1.0;
            }
        }
        out.iter_mut().for_each(|v| *v /= (wide * deep) as f64);
        out
    }
}

/// Blur each channel by a normal curve of deviation `sigma` pixels.
fn blurred(page: &Page, sigma: f64) -> Page {
    let reach = (4.0 * sigma).ceil() as i64;
    let weights: Vec<f64> = (-reach..=reach).map(|d| (-0.5 * (d as f64 / sigma).powi(2)).exp()).collect();
    let whole: f64 = weights.iter().sum();
    let pass = |px: &[[f64; 3]], across: bool| -> Vec<[f64; 3]> {
        let at = |x: i64, y: i64| px[y.clamp(0, page.h as i64 - 1) as usize * page.w + x.clamp(0, page.w as i64 - 1) as usize];
        let points = (0..page.h as i64).flat_map(|y| (0..page.w as i64).map(move |x| (x, y)));
        points
            .map(|(x, y)| {
                let near = weights.iter().zip(-reach..).map(|(w, d)| (w, if across { at(x + d, y) } else { at(x, y + d) }));
                near.fold([0.0; 3], |sum, (w, p)| [0, 1, 2].map(|c| sum[c] + w * p[c])).map(|v| v / whole)
            })
            .collect()
    };
    let px: Vec<[f64; 3]> = page.px.iter().map(|p| p.map(f64::from)).collect();
    Page::of(page.w, page.h, pass(&pass(&px, true), false).into_iter())
}

/// Make `page` larger by `times`, with cubic interpolation.
pub fn grown(page: &Page, times: f64) -> Page {
    let cubic = |d: f64| match d.abs() {
        d if d < 1.0 => (1.5 * d - 2.5) * d * d + 1.0,
        d if d < 2.0 => ((-0.5 * d + 2.5) * d - 4.0) * d + 2.0,
        _ => 0.0,
    };
    let (w, h) = ((page.w as f64 * times) as usize, (page.h as f64 * times) as usize);
    let weights = |i: usize, scale: f64, len: usize| -> Vec<(usize, f64)> {
        let centre = (i as f64 + 0.5) * scale - 0.5;
        let near = (centre.floor() as i64 - 1..=centre.floor() as i64 + 2).filter(|k| (0..len as i64).contains(k));
        let near: Vec<(usize, f64)> = near.map(|k| (k as usize, cubic(k as f64 - centre))).collect();
        let sum: f64 = near.iter().map(|(_, v)| v).sum();
        near.into_iter().map(|(k, v)| (k, v / sum)).collect()
    };
    let columns: Vec<_> = (0..w).map(|x| weights(x, page.w as f64 / w as f64, page.w)).collect();
    let rows: Vec<_> = (0..h).map(|y| weights(y, page.h as f64 / h as f64, page.h)).collect();
    let mut px = Vec::with_capacity(w * h);
    for row in &rows {
        for column in &columns {
            let mut sum = [0.0; 3];
            for (y, a) in row {
                for (x, b) in column {
                    let p = page.px[y * page.w + x];
                    sum = [0, 1, 2].map(|c| sum[c] + a * b * f64::from(p[c]));
                }
            }
            px.push(sum);
        }
    }
    Page::of(w, h, px.into_iter())
}

/// How a printed page was scanned.
#[derive(Clone, Copy)]
pub struct Scan {
    pub ink: [u8; 3],
    pub blur: f64,
    /// The ink is fainter towards the right.
    pub fades: bool,
    /// Letters start on whole parts of a pixel this fine.
    pub grid: f64,
    /// How far the page lay turned on the scanner: degrees, clockwise.
    pub askew: f64,
}

const PAPER: [f64; 3] = [252.0, 252.0, 250.0];

/// `lines` printed and scanned.
pub fn scanned(size: (usize, usize), lines: &[Line], scan: Scan) -> Result<Page> {
    const N: usize = 16;
    let shares = Ink::new(size, N, scan.grid, LEFT, lines, scan.askew)?.shares(N, N, (0, N));
    let faded = |x: usize| if scan.fades { 0.45 * (x as f64 + 0.5) / size.0 as f64 } else { 0.0 };
    let px = shares.iter().enumerate().map(|(i, share)| {
        let printed = [0, 1, 2].map(|c| PAPER[c] + share * (f64::from(scan.ink[c]) - PAPER[c]));
        printed.map(|v| v + (252.0 - v) * faded(i % size.0))
    });
    blurred(&Page::of(size.0, size.1, px), scan.blur).compressed(88, false)
}

/// How a screen draws text.
#[derive(Clone, Copy, PartialEq)]
pub enum Edges {
    /// Smoothed across only.
    Sharp,
    /// Smoothed both ways.
    Smooth,
    /// Not a screen's: a scanner whose colours don't meet.
    Shifted,
}

/// A page taken from a screen.
#[derive(Clone, Copy)]
pub struct Screen {
    pub edges: Edges,
    pub gamma: f64,
    /// How much larger the picture was made afterwards.
    pub grown: Option<f64>,
    pub quality: u8,
}

/// `lines` as a screen shows them, each colour from its own third of a pixel.
pub fn on_screen(size: (usize, usize), lines: &[Line], screen: Screen) -> Result<Page> {
    const N: usize = 12;
    let (w, h) = size;
    let ink = Ink::new(size, N, 6.0, LEFT + 1.0 / 3.0, lines, 0.0)?;
    let covered: Vec<[f64; 3]> = if screen.edges == Edges::Shifted {
        let whole = Page::of(w, h, ink.shares(N, N, (0, N)).into_iter().map(|v| [255.0 * v; 3]));
        let soft: Vec<f64> = blurred(&whole, 0.6).px.iter().map(|p| f64::from(p[0]) / 255.0).collect();
        // Red a little above the others, blue below them.
        let at = |i: usize| soft[i % (w * h)];
        (0..w * h).map(|i| [0.5 * (at(i + w * h - w) + at(i)), at(i), 0.6 * at(i + w) + 0.4 * at(i)]).collect()
    } else {
        let thirds = ink.shares(N / 3, N, if screen.edges == Edges::Smooth { (0, N) } else { (N / 2, N / 6) });
        let spread = [8.0, 77.0, 86.0, 77.0, 8.0].map(|v| v / 256.0);
        let row = |i: usize| i / (3 * w) * 3 * w;
        let filtered =
            |i: usize| -> f64 { spread.iter().enumerate().map(|(k, v)| v * thirds[row(i) + (i - row(i) + 3 * w + 2 - k) % (3 * w)]).sum() };
        (0..w * h).map(|i| [0, 1, 2].map(|c| filtered(3 * i + c))).collect()
    };
    let (paper, ink) = ([253.0; 3], [4.0, 4.0, 6.0]);
    let page = covered.iter().map(|share| [0, 1, 2].map(|c| paper[c] + share[c].clamp(0.0, 1.0).powf(1.0 / screen.gamma) * (ink[c] - paper[c])));
    let page = Page::of(w, h, page);
    let page = screen.grown.map_or_else(|| page.clone(), |times| grown(&page, times));
    page.compressed(screen.quality, screen.quality > 90).context("compressing a sample")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(spread: f64) -> f64 {
        let mut ink = Ink { w: 100, h: 100, on: vec![false; 10_000] };
        // Its hole turns the other way.
        ink.fill(
            &[vec![[20.0, 20.0], [80.0, 20.0], [80.0, 80.0], [20.0, 80.0]], vec![[40.0, 40.0], [40.0, 60.0], [60.0, 60.0], [60.0, 40.0]]],
            spread,
        );
        ink.on.iter().filter(|on| **on).count() as f64
    }

    #[test]
    fn ink_fills_a_shape_but_not_its_hole_and_spreads_evenly() {
        assert_eq!(square(0.0), 60.0 * 60.0 - 20.0 * 20.0);
        let round = std::f64::consts::PI * 25.0;
        let want = 60.0 * 60.0 + 4.0 * 60.0 * 5.0 + round - 10.0 * 10.0;
        assert!((square(5.0) - want).abs() < 0.01 * want, "{} for {want}", square(5.0));
    }

    #[test]
    fn an_even_page_stays_even() {
        let page = Page { w: 40, h: 30, px: vec![[200, 100, 50]; 1200] };
        assert!(blurred(&page, 0.8) == page);
        let large = grown(&page, 1.6);
        assert_eq!((large.w, large.h), (64, 48));
        assert!(large.px.iter().all(|p| *p == page.px[0]));
    }
}
