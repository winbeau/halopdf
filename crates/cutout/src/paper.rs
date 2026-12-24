//! What the paper looks like at every pixel, light and shadow included, so that a picture can be put on even white.

use crate::field::{Colours, Field, Plane, areas, filled, greatest, least, luma, quantile};

/// The least the paper is taken to be, so that a black corner does not make noise bright.
const DARKEST: f32 = 0.02;

/// `picture` as it would look on pure white in even light: each colour is a share of the paper's there. What the paper
/// lies on (a table) is white too.
pub(crate) fn evened(picture: &Colours) -> Colours {
    let mut even = divided(picture, &first_paper(picture));
    for _ in 0..2 {
        let marks = marks(&even);
        even = divided(picture, &paper_around(picture, &marks));
    }
    without_surroundings(even)
}

fn divided(picture: &Colours, paper: &Colours) -> Colours {
    let v = picture.v.iter().zip(&paper.v).map(|(c, p)| std::array::from_fn(|k| (c[k] / p[k].max(DARKEST)).min(1.15))).collect();
    Field::new(picture.w, picture.h, v)
}

/// The paper from the lighter pixels of a coarse grid. Cells of another colour than most light ones, or darker than those
/// near them, are ink and take what surrounds them.
fn first_paper(picture: &Colours) -> Colours {
    let side = (picture.longest() / 40).max(4);
    let grid = cells(picture, side, |pixels| {
        let bright = quantile(pixels.iter().map(|c| luma(*c)), 0.6);
        let (sum, n) = pixels.iter().filter(|c| luma(**c) >= bright).fold(([0.0f32; 3], 0.0f32), |(s, n), c| (add(s, *c), n + 1.0));
        (sum.map(|s| s / n.max(1.0)), 1.0)
    });
    let light = grid.0.map(|c| [luma(c)]);
    let tint = |c: [f32; 3]| c.map(|v| v / (c[0] + c[1] + c[2]).max(1e-3));
    let bright = quantile(light.v.iter().map(|l| l[0]), 0.6);
    let brightest = quantile(light.v.iter().map(|l| l[0]), 0.9);
    let usual: [f32; 3] =
        std::array::from_fn(|k| quantile(grid.0.v.iter().zip(&light.v).filter(|(_, l)| l[0] >= bright).map(|(c, _)| tint(*c)[k]), 0.5));
    let near = light.widened(4);
    let is_paper = |i: usize| {
        let (own, l) = (tint(grid.0.v[i]), light.v[i][0]);
        let off = (0..3).map(|k| (own[k] - usual[k]).abs()).fold(0.0, f32::max);
        off < 0.045 && l > 0.6 * near.v[i][0] && l > 0.3 * brightest
    };
    let mut known: Plane = Field::new(grid.0.w, grid.0.h, (0..grid.0.v.len()).map(|i| [f32::from(u8::from(is_paper(i)))]).collect());
    if known.v.iter().map(|k| k[0]).sum::<f32>() < 0.03 * known.v.len() as f32 {
        known = light.map(|[l]| [f32::from(u8::from(l >= bright))]);
    }
    filled(&grid.0, &known).resized(picture.w, picture.h)
}

/// Where a picture on nearly even paper is marked: coloured pixels, and those darker than what is close to them, so that
/// the edge of a shadow the paper does not follow yet is not taken for ink.
fn marks(even: &Colours) -> Plane {
    let soft = even.blurred(1);
    let light = soft.map(|c| [luma(c)]);
    let r = (even.longest() / 60).max(6);
    let around = light.blurred(1).widened(r).blurred(r);
    let v = soft.v.iter().zip(&light.v).zip(&around.v).map(|((c, l), a)| {
        let coloured = greatest(*c) - least(*c) > 0.16;
        let dark = 1.0 - l[0] / a[0].max(0.05) > 0.22;
        [f32::from(u8::from(coloured || dark))]
    });
    Plane::new(even.w, even.h, v.collect()).widened((even.longest() / 250).max(2))
}

/// The paper from the unmarked pixels of a fine grid.
fn paper_around(picture: &Colours, marks: &Plane) -> Colours {
    let side = (picture.longest() / 150).max(4);
    let both = Field::new(picture.w, picture.h, picture.v.iter().zip(&marks.v).map(|(c, m)| [c[0], c[1], c[2], m[0]]).collect());
    let (values, known) = cells(&both, side, |pixels| {
        let bare = pixels.iter().filter(|p| p[3] < 0.5);
        let (sum, n) = bare.fold(([0.0f32; 3], 0.0f32), |(s, n), p| (add(s, [p[0], p[1], p[2]]), n + 1.0));
        let share = n / pixels.len().max(1) as f32;
        (sum.map(|s| s / n.max(1.0)), if share < 0.08 { 0.0 } else { (share * 2.0).min(1.0) })
    });
    filled(&values, &known).resized(picture.w, picture.h)
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// What `of` makes of the pixels of each cell of `side` pixels: a colour and how well it is known.
fn cells<const N: usize>(picture: &Field<N>, side: usize, of: impl Fn(&[[f32; N]]) -> ([f32; 3], f32)) -> (Colours, Plane) {
    let (w, h) = (picture.w.div_ceil(side), picture.h.div_ceil(side));
    let (mut values, mut known) = (Vec::with_capacity(w * h), Vec::with_capacity(w * h));
    let mut pixels = Vec::with_capacity(side * side);
    for y in 0..h {
        for x in 0..w {
            pixels.clear();
            let across = x * side..((x + 1) * side).min(picture.w);
            for row in y * side..((y + 1) * side).min(picture.h) {
                pixels.extend_from_slice(&picture.v[row * picture.w..][across.clone()]);
            }
            let (value, share) = of(&pixels);
            values.push(value);
            known.push([share]);
        }
    }
    (Field::new(w, h, values), Field::new(w, h, known))
}

/// `even` with what the paper lies on made white: large dark or dull areas that reach the edge of the picture. A vivid one
/// is a seal cut close.
fn without_surroundings(mut even: Colours) -> Colours {
    let (w, h) = (even.w, even.h);
    let soft = even.blurred(1);
    let dull = |c: [f32; 3]| {
        let (most, least) = (greatest(c), least(c));
        let vivid = most > 0.45 && (most - least) / most > 0.72;
        luma(c) < 0.72 && !vivid
    };
    // Rows of print that run on past the edge of a small picture are dull too, and as wide, but not solid as a table is.
    let solid = (even.longest() / 60).max(3);
    let solid = Plane::new(w, h, soft.v.iter().map(|c| [f32::from(u8::from(dull(*c)))]).collect()).thinned(solid).widened(solid);
    let (found, count) = areas(w, h, |i| solid.v[i][0] > 0.0);
    let (mut size, mut edge) = (vec![0usize; count + 1], vec![false; count + 1]);
    for (i, area) in found.iter().enumerate() {
        let area = *area as usize;
        size[area] += 1;
        let (x, y) = (i % w, i / w);
        edge[area] |= x == 0 || y == 0 || x + 1 == w || y + 1 == h;
    }
    let around = |area: u32| area != 0 && edge[area as usize] && size[area as usize] as f64 > 0.015 * (w * h) as f64;
    let off = Plane::new(w, h, found.iter().map(|a| [f32::from(u8::from(around(*a)))]).collect());
    if off.v.iter().any(|v| v[0] > 0.0) {
        for (pixel, off) in even.v.iter_mut().zip(off.widened((w.max(h) / 120).max(3)).v) {
            if off[0] > 0.0 {
                *pixel = [1.0; 3];
            }
        }
    }
    even
}
