//! Which ink a mark is drawn with, and how much of it covers each pixel.
//!
//! On even white a pixel half covered by an ink lies half way between white and the ink's colour, so the coverage is how
//! far along that line it is. The colour written is the ink's own, taken from the full strokes near the pixel, never the
//! pixel's: at the edge of a stroke that has the paper in it, and would show as a pale rim on anything but white.

use crate::field::{Colours, Field, Plane, areas, dot, greatest, least, quantile, ramp};
use crate::{Kind, Settings};

/// The inks of a mark on even white.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Inks {
    /// The picture with single-pixel noise smoothed away.
    soft: Colours,
    /// The coloured ink there is most of, as the pixels it covers; `None` when what there is is black or of many colours.
    coloured: Option<Vec<bool>>,
    /// The share of all marks that have a colour.
    share: f32,
}

/// Darker than this is a mark for certain.
const STRONG: f32 = 0.3;

fn darkness(c: [f32; 3]) -> f32 {
    1.0 - least(c)
}

fn colourfulness(c: [f32; 3]) -> f32 {
    greatest(c) - least(c)
}

/// The hue in degrees.
fn hue([r, g, b]: [f32; 3]) -> f32 {
    (3f32.sqrt() * (g - b)).atan2(2.0 * r - g - b).to_degrees().rem_euclid(360.0)
}

impl Inks {
    pub(crate) fn of(even: &Colours, kind: Kind) -> Self {
        let soft = even.blurred(1);
        let coloured = |c: [f32; 3]| darkness(c) > STRONG && colourfulness(c) > 0.2;
        let mut hues = [0.0f64; 36];
        let (mut all, mut with_colour) = (0.0f64, 0.0f64);
        for c in soft.v.iter().filter(|c| darkness(**c) > STRONG) {
            all += f64::from(darkness(*c));
            if coloured(*c) {
                with_colour += f64::from(darkness(*c));
                hues[(hue(*c) / 10.0) as usize % 36] += f64::from(colourfulness(*c));
            }
        }
        let around = |i: usize| hues[(i + 35) % 36] + hues[i] + hues[(i + 1) % 36];
        let main = (0..36).max_by(|a, b| around(*a).total_cmp(&around(*b))).unwrap_or(0) as f32 * 10.0 + 5.0;
        let is_main = |c: [f32; 3]| coloured(c) && ((hue(c) - main + 180.0).rem_euclid(360.0) - 180.0).abs() < 30.0;
        let mass: f64 = soft.v.iter().filter(|c| is_main(**c)).map(|c| f64::from(darkness(*c))).sum();
        let share = (with_colour / all.max(1e-9)) as f32;
        // A seal stands out by its colour however much is printed around it. A signature is what there is most of.
        let least_share = if kind == Kind::Seal { 0.02 } else { 0.5 };
        let one = share > least_share && mass / with_colour.max(1e-9) > 0.6;
        let coloured = one.then(|| soft.v.iter().map(|c| is_main(*c)).collect());
        Self { soft, coloured, share }
    }

    /// Whether there is another ink besides the coloured one there is most of.
    pub(crate) fn mixed(&self) -> bool {
        self.coloured.is_some() && self.share < 0.93
    }
}

/// The marks of `even`: for each pixel the ink's colour and its coverage. `None` when there are none.
pub(crate) fn lifted(even: &Colours, inks: &Inks, settings: Settings) -> Option<Field<4>> {
    let (w, h) = (even.w, even.h);
    let coloured = inks.coloured.as_ref().filter(|_| settings.one_ink);
    let is_ink = |i: usize| match coloured {
        Some(main) => main[i],
        None => darkness(inks.soft.v[i]) > STRONG,
    };
    let strength = |c: [f32; 3]| if coloured.is_some() { colourfulness(c) } else { darkness(c) };
    let found = (0..even.v.len()).filter(|i| is_ink(*i)).count();
    if found < 8 {
        return None;
    }
    let full = quantile((0..even.v.len()).filter(|i| is_ink(*i)).map(|i| strength(inks.soft.v[i])), 0.6);
    let core = |i: usize| is_ink(i) && strength(inks.soft.v[i]) >= full;
    let usual: [f32; 3] = std::array::from_fn(|k| quantile((0..even.v.len()).filter(|i| core(*i)).map(|i| even.v[i][k]), 0.5));
    let depth = usual.map(|c| 1.0 - c);
    let cover = |c: [f32; 3], depth: [f32; 3]| dot(c.map(|v| 1.0 - v), depth) / dot(depth, depth).max(0.02);
    let raw = Plane::new(w, h, even.v.iter().map(|c| [cover(*c, depth)]).collect());
    let gate = coloured.map(|_| own_colour(even, &raw, depth, inks.mixed()));

    let colours = nearby_colours(even, inks, gate.as_ref(), full, usual);
    let noise = 1.48 * quantile(raw.v.iter().map(|c| c[0].abs()).filter(|c| *c < 0.2), 0.5);
    let strength = f32::from(settings.strength.min(100)) / 100.0;
    let from = (0.05 + 0.34 * strength).max((4.0 * noise).min(0.35));
    let to = (0.60 + 0.32 * strength).max(from + 0.3);
    let v = even.v.iter().enumerate().map(|(i, c)| {
        let near = colours.v[i];
        let covered = cover(*c, near.map(|v| 1.0 - v)) * gate.as_ref().map_or(1.0, |g| g.v[i][0]);
        [near[0], near[1], near[2], ramp(covered, from, to)]
    });
    let mut out = Field::new(w, h, v.collect());
    drop_specks(&mut out);
    // Inside a stroke the pixel has the colour itself. One ink over another's print does not.
    let own = if coloured.is_none() {
        0.9
    } else if inks.mixed() {
        0.0
    } else {
        0.5
    };
    for (pixel, c) in out.v.iter_mut().zip(&even.v) {
        let share = own * ramp(pixel[3], 0.9, 1.0);
        for k in 0..3 {
            pixel[k] = (pixel[k] * (1.0 - share) + c[k] * share).clamp(0.0, 1.0);
        }
    }
    out.v.iter().any(|p| p[3] > 0.0).then_some(out)
}

/// How far each pixel belongs to the coloured ink of `depth` below white rather than to black print or a shadow, which are
/// dark without its colour. `raw` is how dark they are.
fn own_colour(even: &Colours, raw: &Plane, depth: [f32; 3], mixed: bool) -> Plane {
    let grey = (depth[0] + depth[1] + depth[2]) / 3.0;
    let tint = depth.map(|d| d - grey);
    let scale = dot(tint, depth).max(1e-3);
    let tinted = even.map(|c| [dot(c.map(|v| 1.0 - v), tint) / scale]).blurred(1);
    // JPEG keeps colour at half the size of brightness, so the edge of a stroke has less colour than coverage: the gate
    // reaches a little past the colour and the edge is the brightness's.
    let wide = tinted.widened(2).map(|[c]| [ramp(c, 0.18, 0.43)]);
    if !mixed {
        return wide;
    }
    let dark = raw.blurred(1);
    let (w, h) = (even.w, even.h);
    let pick =
        |f: &dyn Fn(f32, f32) -> bool| Plane::new(w, h, tinted.v.iter().zip(&dark.v).map(|(c, d)| [f32::from(u8::from(f(c[0], d[0])))]).collect());
    // In a small photo a stroke is as thin as the print over it, and each pixel of it has something of both: a third of its
    // darkness in the ink's colour is more than the colour that runs over into print beside a stroke.
    let mine = pick(&|c, d| c > 0.2 && c > 0.35 * d);
    // Print under a stroke hides its colour: a gap no wider than a letter's line is the stroke's.
    let r = (even.longest() / 190).max(2);
    let closed = mine.widened(r).thinned(r);
    let other = pick(&|c, d| d > 0.25 && c < 0.33 * d);
    let under = under_print(&mine, &other, &dark);
    let mine = Plane::new(w, h, mine.v.iter().zip(&closed.v).zip(&under).map(|((a, b), u)| [a[0].max(b[0]).max(f32::from(u8::from(*u)))]).collect());
    let other = Plane::new(w, h, other.v.iter().zip(&mine.v).map(|(o, m)| [o[0] * (1.0 - m[0])]).collect());
    let (near, soft) = (other.widened(1), mine.blurred(1));
    let v = (0..wide.v.len()).map(|i| {
        [if other.v[i][0] > 0.0 {
            0.0
        } else if near.v[i][0] > 0.0 {
            wide.v[i][0].min(ramp(soft.v[i][0], 0.35, 0.8))
        } else {
            wide.v[i][0]
        }]
    });
    Plane::new(w, h, v.collect())
}

/// Where print lies on the mark and hides its ink: going from the pixel, over nothing but print, the ink is reached on opposite
/// sides close by, as across a thin stroke, or on most sides, as inside a star or a ring.
fn under_print(mine: &Plane, other: &Plane, dark: &Plane) -> Vec<bool> {
    const WAYS: usize = 16;
    let (w, h) = (mine.w as i64, mine.h as i64);
    let longest = mine.longest();
    let (far, close) = ((longest / 24).max(6), (longest / 60).max(3));
    let ways: Vec<(f32, f32)> = (0..WAYS).map(|i| (i as f32 / WAYS as f32 * std::f32::consts::TAU).sin_cos()).collect();
    // How far the ink is on one way, before any bare paper.
    let reached = |x: i64, y: i64, (sin, cos): (f32, f32)| -> Option<usize> {
        for step in 1..=far {
            let (px, py) = (x + (cos * step as f32).round() as i64, y + (sin * step as f32).round() as i64);
            if px < 0 || py < 0 || px >= w || py >= h {
                return None;
            }
            let i = (py * w + px) as usize;
            if mine.v[i][0] > 0.0 {
                return Some(step);
            }
            if other.v[i][0] == 0.0 && dark.v[i][0] < 0.25 {
                return None;
            }
        }
        None
    };
    let covered = |i: usize| {
        let (x, y) = (i as i64 % w, i as i64 / w);
        let found: [Option<usize>; WAYS] = std::array::from_fn(|k| reached(x, y, ways[k]));
        let across = (0..WAYS / 2).any(|k| matches!((found[k], found[k + WAYS / 2]), (Some(a), Some(b)) if a + b <= close));
        across || found.iter().flatten().count() * 2 > WAYS
    };
    (0..mine.v.len()).map(|i| other.v[i][0] > 0.0 && covered(i)).collect()
}

/// The colour of the full strokes near each pixel, `usual` where there are none.
fn nearby_colours(even: &Colours, inks: &Inks, gate: Option<&Plane>, full: f32, usual: [f32; 3]) -> Colours {
    let r = (even.longest() / 110).max(3);
    let weights: Vec<f32> = match gate {
        Some(gate) => {
            // Darker than the ink is, print lies under it.
            let light = usual.iter().sum::<f32>() - 0.12;
            let clean = |i: usize| !inks.mixed() || even.v[i].iter().sum::<f32>() > light;
            let share = |i: usize| if gate.v[i][0] > 0.5 && clean(i) { colourfulness(inks.soft.v[i]) / full.max(1e-3) } else { 0.0 };
            (0..even.v.len()).map(|i| ramp(share(i), 0.7, 1.0)).collect()
        }
        None => {
            let dark = inks.soft.map(|c| [darkness(c)]);
            let around = dark.widened(r);
            let share = |i: usize| if dark.v[i][0] > STRONG { dark.v[i][0] / around.v[i][0].max(0.2) } else { 0.0 };
            (0..even.v.len()).map(|i| ramp(share(i), 0.75, 0.95)).collect()
        }
    };
    let weighted = Field::new(even.w, even.h, even.v.iter().zip(&weights).map(|(c, k)| [c[0] * k, c[1] * k, c[2] * k, *k]).collect());
    weighted.blurred(r).blurred(r).map(|[red, green, blue, k]| if k > 2e-3 { [red / k, green / k, blue / k] } else { usual })
}

/// Clears marks too small or too faint to be part of the mark: dust, and the noise of a JPEG.
fn drop_specks(out: &mut Field<4>) {
    let (found, count) = areas(out.w, out.h, |i| out.v[i][3] > 0.04);
    let (mut most, mut mass) = (vec![0.0f32; count + 1], vec![0.0f64; count + 1]);
    for (area, pixel) in found.iter().zip(&out.v) {
        let area = *area as usize;
        most[area] = most[area].max(pixel[3]);
        mass[area] += f64::from(pixel[3]);
    }
    let largest = mass.iter().skip(1).copied().fold(0.0, f64::max);
    let keep = |area: usize| area != 0 && most[area] >= 0.6 && mass[area] >= (largest * 4e-4).max(5.0);
    for (area, pixel) in found.iter().zip(&mut out.v) {
        if !keep(*area as usize) {
            pixel[3] = 0.0;
        }
    }
}
