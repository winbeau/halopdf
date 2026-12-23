//! halopdf-cutout — takes the paper away from a scanned or photographed seal or signature (L0).
//!
//! [`Prepared::new`] finds the mark in the picture and puts it on even white, which takes most of the time;
//! [`Prepared::cut`] then lifts it off at a given strength, quickly enough to follow a slider. [`strips`] cuts a seal into
//! the parts that go on the edges of several pages. Everything is worked out here, from the pixels alone.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod field;
mod ink;
mod paper;

use field::{Colours, Field, areas};
use ink::Inks;

/// The most pixels a picture may have.
pub const MAX_PIXELS: u64 = 64 << 20;
/// The longest side of a lifted mark. A 42 mm seal has over 800 dots an inch at this size.
pub const MAX_SIDE: u32 = 1400;
/// The strength to start from.
pub const DEFAULT_STRENGTH: u8 = 50;
/// The longest side of the small copy the mark is looked for in.
const LOOK_SIDE: usize = 560;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CutoutError {
    #[error("the picture is empty or too large")]
    Size,
    #[error("no seal or signature was found in the picture")]
    Nothing,
}

/// A picture: 4 bytes a pixel (red, green, blue, opacity, not multiplied), row by row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl Picture {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, CutoutError> {
        let pixels = u64::from(width) * u64::from(height);
        if pixels == 0 || pixels > MAX_PIXELS || usize::try_from(pixels * 4) != Ok(rgba.len()) {
            return Err(CutoutError::Size);
        }
        Ok(Self { width, height, rgba })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    pub fn into_rgba(self) -> Vec<u8> {
        self.rgba
    }

    fn pixels(&self) -> &[[u8; 4]] {
        self.rgba.as_chunks::<4>().0
    }

    /// Whether part of it is see-through already.
    pub fn has_clear_parts(&self) -> bool {
        self.pixels().iter().filter(|p| p[3] < 250).count() as u64 * 200 > u64::from(self.width) * u64::from(self.height)
    }

    /// The columns and rows that show anything, as (left, top, width, height).
    fn shown(&self) -> Option<(usize, usize, usize, usize)> {
        let w = self.width as usize;
        let mut bounds: Option<(usize, usize, usize, usize)> = None;
        for (i, _) in self.pixels().iter().enumerate().filter(|(_, p)| p[3] >= 12) {
            let (x, y) = (i % w, i / w);
            let (x0, y0, x1, y1) = bounds.unwrap_or((x, y, x, y));
            bounds = Some((x0.min(x), y0.min(y), x1.max(x), y1.max(y)));
        }
        bounds.map(|(x0, y0, x1, y1)| (x0, y0, x1 - x0 + 1, y1 - y0 + 1))
    }

    fn part(&self, x: usize, y: usize, width: usize, height: usize) -> Self {
        let row = self.width as usize * 4;
        let rgba = self.rgba.chunks_exact(row).skip(y).take(height).flat_map(|r| r[x * 4..(x + width) * 4].iter().copied()).collect();
        Self { width: width as u32, height: height as u32, rgba }
    }

    /// The picture without the empty rows and columns around it, so that its size is the mark's size.
    pub fn trimmed(&self) -> Option<Self> {
        self.shown().map(|(x, y, width, height)| self.part(x, y, width, height))
    }

    /// The picture with its longer side at most `side` pixels.
    pub fn fitted(&self, side: u32) -> Self {
        let longest = self.width.max(self.height);
        if longest <= side || side == 0 {
            return self.clone();
        }
        let to = |v: u32| ((u64::from(v) * u64::from(side) / u64::from(longest)) as usize).max(1);
        let pixels = self.pixels().iter().map(|p| {
            let a = f32::from(p[3]);
            [f32::from(p[0]) * a, f32::from(p[1]) * a, f32::from(p[2]) * a, a]
        });
        let small = Field::new(self.width as usize, self.height as usize, pixels.collect()).shrunk(to(self.width), to(self.height));
        let byte = |v: f32| v.round().clamp(0.0, 255.0) as u8;
        let rgba = small.v.iter().flat_map(|[r, g, b, a]| {
            let own = if *a > 0.0 { 1.0 / a } else { 0.0 };
            [byte(r * own), byte(g * own), byte(b * own), byte(*a)]
        });
        Self { width: small.w as u32, height: small.h as u32, rgba: rgba.collect() }
    }

    /// The colours over white, from 0 to 1.
    fn colours(&self) -> Colours {
        let over_white = |p: &[u8; 4]| {
            let a = f32::from(p[3]) / 255.0;
            [0, 1, 2].map(|k| f32::from(p[k]) / 255.0 * a + 1.0 - a)
        };
        Field::new(self.width as usize, self.height as usize, self.pixels().iter().map(over_white).collect())
    }
}

/// What is looked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A seal: its coloured ink stands out from the print around and under it.
    Seal,
    /// A signature in any ink.
    Signature,
}

/// How a mark is lifted off its paper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// From 0, which keeps the faintest strokes, to 100, which keeps only the full ones.
    pub strength: u8,
    /// Keeps the one coloured ink there is most of and leaves others out, such as the print a seal lies on.
    pub one_ink: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { strength: DEFAULT_STRENGTH, one_ink: true }
    }
}

/// A picture made ready to lift its mark off.
#[derive(Clone, Debug, PartialEq)]
pub struct Prepared {
    source: Source,
}

#[derive(Clone, Debug, PartialEq)]
enum Source {
    /// See-through already: only the empty space around it goes.
    Clear(Picture),
    /// On paper, as it would look on even white.
    Paper { even: Colours, inks: Inks },
}

impl Prepared {
    /// Finds the mark in `picture` and evens out its paper.
    pub fn new(picture: &Picture, kind: Kind) -> Result<Self, CutoutError> {
        if picture.has_clear_parts() {
            let mark = picture.trimmed().ok_or(CutoutError::Nothing)?;
            return Ok(Self { source: Source::Clear(mark.fitted(MAX_SIDE)) });
        }
        let whole = picture.colours();
        let (x, y, w, h) = find(&whole, kind).ok_or(CutoutError::Nothing)?;
        let mut mark = whole.part(x, y, w, h);
        let longest = mark.longest();
        if longest > MAX_SIDE as usize {
            let to = |v: usize| (v * MAX_SIDE as usize / longest).max(1);
            mark = mark.shrunk(to(w), to(h));
        }
        let even = paper::evened(&mark);
        let inks = Inks::of(&even, kind);
        Ok(Self { source: Source::Paper { even, inks } })
    }

    /// Whether the picture was see-through already, so there is no paper to take away.
    pub fn was_clear(&self) -> bool {
        matches!(self.source, Source::Clear(_))
    }

    /// Whether there is a second ink that [`Settings::one_ink`] leaves out.
    pub fn has_other_ink(&self) -> bool {
        matches!(&self.source, Source::Paper { inks, .. } if inks.mixed())
    }

    /// The mark alone, trimmed.
    pub fn cut(&self, settings: Settings) -> Result<Picture, CutoutError> {
        let (even, inks) = match &self.source {
            Source::Clear(mark) => return Ok(mark.clone()),
            Source::Paper { even, inks } => (even, inks),
        };
        let mark = ink::lifted(even, inks, settings).ok_or(CutoutError::Nothing)?;
        let rgba = mark.v.iter().flat_map(|p| p.map(|v| (v * 255.0).round() as u8)).collect();
        Picture { width: mark.w as u32, height: mark.h as u32, rgba }.trimmed().ok_or(CutoutError::Nothing)
    }
}

/// Where the mark lies in `picture`, with a little room around it: the marks close together that have the most ink.
fn find(picture: &Colours, kind: Kind) -> Option<(usize, usize, usize, usize)> {
    let (w, h) = (picture.w, picture.h);
    let shrink = (picture.longest() as f64 / LOOK_SIDE as f64).max(1.0);
    let to = |v: usize| ((v as f64 / shrink) as usize).max(1);
    let small = if shrink > 1.0 { picture.shrunk(to(w), to(h)) } else { picture.clone() };
    let even = paper::evened(&small);
    let mark = ink::lifted(&even, &Inks::of(&even, kind), Settings { strength: 45, one_ink: true })?;
    let (sw, sh) = (mark.w, mark.h);
    let inked = |i: usize| mark.v[i][3] > 0.3;
    let close = Field::new(sw, sh, (0..mark.v.len()).map(|i| [f32::from(u8::from(inked(i)))]).collect()).widened((sw.max(sh) / 45).max(2));
    let (found, count) = areas(sw, sh, |i| close.v[i][0] > 0.0);
    let mut mass = vec![0.0f64; count + 1];
    found.iter().zip(&mark.v).filter(|(a, _)| **a != 0).for_each(|(a, p)| mass[*a as usize] += f64::from(p[3]));
    let main = (1..=count).max_by(|a, b| mass[*a].total_cmp(&mass[*b]))?;
    let inside = (0..mark.v.len()).filter(|i| found[*i] as usize == main && inked(*i)).map(|i| (i % sw, i / sw));
    let (x0, y0, x1, y1) =
        inside.fold((usize::MAX, usize::MAX, 0, 0), |(x0, y0, x1, y1), (x, y)| (x0.min(x), y0.min(y), x1.max(x), y1.max(y)));
    if x0 > x1 {
        return None;
    }
    let room = ((x1 - x0).max(y1 - y0) * 6 / 100).max(3);
    let back = |v: usize, whole: usize, small: usize| (v as f64 * whole as f64 / small as f64) as usize;
    let (left, top) = (back(x0.saturating_sub(room), w, sw), back(y0.saturating_sub(room), h, sh));
    let (right, bottom) = (back((x1 + 1 + room).min(sw), w, sw).min(w), back((y1 + 1 + room).min(sh), h, sh).min(h));
    (right > left && bottom > top).then_some((left, top, right - left, bottom - top))
}

/// What a mark's outline looks like, which tells how large such a seal is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outline {
    /// As a company's seal: 42 mm across.
    Round,
    /// An oval, as an invoice seal: 40 by 30 mm.
    Oval,
    /// As a person's seal.
    Square,
    Other,
}

/// The outline of `mark`, trimmed.
pub fn outline(mark: &Picture) -> Outline {
    let (w, h) = (mark.width as f64, mark.height as f64);
    let ratio = w / h;
    // How much of the ink lies in the corners the inscribed oval leaves free, and along its rim.
    let (mut corner, mut rim, mut all) = (0.0f64, 0.0f64, 0.0f64);
    for (i, p) in mark.pixels().iter().enumerate() {
        let (x, y) = ((i % mark.width as usize) as f64 + 0.5, (i / mark.width as usize) as f64 + 0.5);
        let far = ((x / w * 2.0 - 1.0).powi(2) + (y / h * 2.0 - 1.0).powi(2)).sqrt();
        let ink = f64::from(p[3]);
        all += ink;
        if far > 1.06 {
            corner += ink;
        } else if far > 0.85 {
            rim += ink;
        }
    }
    let (corner, rim) = (corner / all.max(1.0), rim / all.max(1.0));
    match ratio {
        r if corner < 0.01 && rim > 0.15 && (0.9..=1.11).contains(&r) => Outline::Round,
        r if corner < 0.01 && rim > 0.15 && (0.5..=2.0).contains(&r) => Outline::Oval,
        r if corner > 0.04 && (0.85..=1.18).contains(&r) => Outline::Square,
        _ => Outline::Other,
    }
}

/// `mark` cut from left to right into `count` strips, each at most a pixel wider than another. Side by side they are the
/// mark again, pixel for pixel. `None` when there are more strips than columns, or none.
pub fn strips(mark: &Picture, count: usize) -> Option<Vec<Picture>> {
    let (w, h) = (mark.width as usize, mark.height as usize);
    if count == 0 || count > w {
        return None;
    }
    let at = |i: usize| (i as u64 * w as u64 / count as u64) as usize;
    Some((0..count).map(|i| mark.part(at(i), 0, at(i + 1) - at(i), h)).collect())
}
