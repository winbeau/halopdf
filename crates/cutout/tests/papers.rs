//! A seal drawn here, put on papers as they come out of scanners and phones, lifted off again and measured against the
//! seal it was drawn as: its colour, its coverage, and the edges of its strokes on white and on a dark ground.

use halopdf_cutout::{Kind, Outline, Picture, Prepared, Settings, outline, strips};
use halopdf_image_codecs::{ChannelLayout, EncodeOptions, Format, Image};

const SIDE: usize = 640;
const RED: [f64; 3] = [0.86, 0.10, 0.13];
const BLACK: [f64; 3] = [0.09, 0.09, 0.11];

/// Whether the seal's ink is at (`x`, `y`): a ring, a star, and strokes as thin as those of its letters.
fn seal(x: f64, y: f64) -> bool {
    let (dx, dy) = (x - 320.0, y - 320.0);
    let far = dx.hypot(dy);
    if (262.0..=278.0).contains(&far) {
        return true;
    }
    let turn = dy.atan2(dx);
    if (175.0..=230.0).contains(&far) {
        // Letters: bars across and along the ring, 3 to 6 pixels wide.
        let part = (turn.to_degrees().rem_euclid(30.0) - 15.0).to_radians() * far;
        return (part.abs() < 3.0) || (part.abs() < 24.0 && [180.0, 200.0, 222.0].iter().any(|r| (far - r).abs() < 1.6));
    }
    let around = (turn + std::f64::consts::FRAC_PI_2).rem_euclid(std::f64::consts::TAU / 5.0) - std::f64::consts::PI / 5.0;
    // A five-pointed star of radius 90: the line from a point to the notch beside it.
    let (px, py) = (far * around.abs().cos(), far * around.abs().sin());
    let ((ax, ay), (bx, by)) = ((90.0 * 0.382, 0.0), (90.0 * 36f64.to_radians().cos(), 90.0 * 36f64.to_radians().sin()));
    (bx - ax) * (py - ay) - (by - ay) * (px - ax) >= 0.0
}

fn pen(x: f64, y: f64) -> bool {
    let line = 320.0 + 90.0 * (x / 60.0).sin() * (x / 170.0).cos();
    (60.0..580.0).contains(&x) && (y - line).abs() < 4.0 + 2.5 * (x / 90.0).cos()
}

/// How much of each pixel `mark` covers, softened as a lens softens it.
fn coverage(mark: impl Fn(f64, f64) -> bool) -> Vec<f64> {
    let share = |i: usize| {
        let (x, y) = ((i % SIDE) as f64, (i / SIDE) as f64);
        (0..16).filter(|k| mark(x + f64::from(k % 4) / 4.0 + 0.125, y + f64::from(k / 4) / 4.0 + 0.125)).count() as f64 / 16.0
    };
    let sharp: Vec<f64> = (0..SIDE * SIDE).map(share).collect();
    let pass = |v: &[f64], step: usize| -> Vec<f64> {
        (0..v.len()).map(|i| 0.5 * v[i] + 0.25 * (v[i.saturating_sub(step)] + v[(i + step).min(v.len() - 1)])).collect()
    };
    pass(&pass(&sharp, 1), SIDE)
}

/// The paper: its colour, the light on it, the noise of the sensor, and the JPEG it was kept as.
struct Paper {
    colour: [f64; 3],
    light: fn(f64, f64) -> [f64; 3],
    noise: f64,
    jpeg: Option<u8>,
}

const fn even(_: f64, _: f64) -> [f64; 3] {
    [1.0; 3]
}

fn photograph(cover: &[f64], ink: [f64; 3], paper: &Paper, print: impl Fn(usize, usize) -> bool) -> Picture {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut noise = || {
        // The sum of three even draws, near enough to a bell.
        let mut draw = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 40) as f64 / (1u64 << 24) as f64 - 0.5
        };
        2.0 * (draw() + draw() + draw())
    };
    let mut rgb = Vec::with_capacity(SIDE * SIDE * 3);
    for (i, a) in cover.iter().enumerate() {
        let (x, y) = (i % SIDE, i / SIDE);
        let light = (paper.light)(x as f64 / SIDE as f64, y as f64 / SIDE as f64);
        for k in 0..3 {
            let under = if print(x, y) { 0.08 } else { paper.colour[k] };
            // An ink over print lets the print through.
            let inked = ink[k].min(under);
            let c = (under * (1.0 - a) + inked * a) * light[k];
            rgb.push((c * 255.0 + noise() * paper.noise).round().clamp(0.0, 255.0) as u8);
        }
    }
    let mut image = Image::from_u8(SIDE as u32, SIDE as u32, ChannelLayout::Rgb, rgb).unwrap();
    if let Some(quality) = paper.jpeg {
        let jpeg = halopdf_image_codecs::encode(&image, Format::Jpeg, &EncodeOptions { jpeg_quality: quality, ..EncodeOptions::default() }).unwrap();
        image = halopdf_image_codecs::decode(&jpeg).unwrap();
    }
    Picture::new(SIDE as u32, SIDE as u32, image.to_rgba8()).unwrap()
}

#[derive(Debug)]
struct Measured {
    /// The mean difference in colour inside the strokes, of 255, on white.
    ink: f64,
    /// The mean difference at the edges, of 255, on white.
    edge: f64,
    /// How much lighter the edges are than they should be on dark blue, of 255: a pale rim shows here.
    rim: f64,
    /// The mean opacity inside the strokes, and on the bare paper.
    full: f64,
    bare: f64,
    /// The area of the ink against what was drawn.
    area: f64,
}

/// `cut` against the mark it should be, laid over each other where they agree best.
fn measure(cut: &Picture, cover: &[f64], ink: [f64; 3]) -> Measured {
    let (w, h) = (cut.width() as usize, cut.height() as usize);
    let shown = |i: &usize| cover[*i] >= 0.05;
    let left = (0..cover.len()).filter(shown).map(|i| i % SIDE).min().unwrap() as i64;
    let top = (0..cover.len()).filter(shown).map(|i| i / SIDE).min().unwrap() as i64;
    let at = |x: i64, y: i64| -> [f64; 4] {
        if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 {
            return [0.0; 4];
        }
        let i = (y as usize * w + x as usize) * 4;
        [0, 1, 2, 3].map(|k| f64::from(cut.rgba()[i + k]) / 255.0)
    };
    let off = |dx: i64, dy: i64| -> f64 {
        (0..cover.len()).step_by(7).map(|i| (at((i % SIDE) as i64 - left - dx, (i / SIDE) as i64 - top - dy)[3] - cover[i]).abs()).sum()
    };
    let moves = (-4..=4).flat_map(|x| (-4..=4).map(move |y| (x, y)));
    let (dx, dy) = moves.min_by(|a, b| off(a.0, a.1).total_cmp(&off(b.0, b.1))).unwrap();
    let mut sums = [[0.0f64; 2]; 5];
    let (mut drawn, mut found) = (0.0, 0.0);
    for (i, a) in cover.iter().enumerate() {
        let p = at((i % SIDE) as i64 - left - dx, (i / SIDE) as i64 - top - dy);
        let over = |c: [f64; 3], a: f64, ground: [f64; 3]| [0, 1, 2].map(|k| c[k] * a + ground[k] * (1.0 - a));
        let differs = |ground: [f64; 3]| {
            let (got, right) = (over([p[0], p[1], p[2]], p[3], ground), over(ink, *a, ground));
            [0, 1, 2].map(|k| (got[k] - right[k]) * 255.0)
        };
        let on_white = differs([1.0; 3]).iter().map(|d| d.abs()).sum::<f64>() / 3.0;
        let mut note = |k: usize, v: f64| sums[k] = [sums[k][0] + v, sums[k][1] + 1.0];
        if *a > 0.98 {
            note(0, on_white);
            note(3, p[3]);
        } else if *a > 0.02 {
            note(1, on_white);
            note(2, differs([0.0, 0.0, 0.4]).iter().sum::<f64>() / 3.0);
        } else {
            note(4, p[3]);
        }
        drawn += a;
        found += p[3];
    }
    let [ink, edge, rim, full, bare] = sums.map(|[s, n]| s / n.max(1.0));
    Measured { ink, edge, rim, full, bare, area: found / drawn }
}

/// The colour `ink` has where the paper is white. A picture does not tell the colour of the paper from that of the light, so
/// the paper is what is white, and the ink is as much of it as it was.
fn on_white(ink: [f64; 3], paper: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|k| ink[k] / paper[k])
}

fn lifted(picture: &Picture, kind: Kind) -> Picture {
    Prepared::new(picture, kind).unwrap().cut(Settings::default()).unwrap()
}

#[track_caller]
fn check(name: &str, cut: &Picture, cover: &[f64], ink: [f64; 3], most: [f64; 3]) {
    let m = measure(cut, cover, ink);
    println!("{name}: {m:?}");
    let [colour, edge, rim] = most;
    assert!(m.ink < colour, "{name}: the ink keeps its colour: {m:?}");
    assert!(m.edge < edge, "{name}: the edges stay where they were: {m:?}");
    assert!(m.rim.abs() < rim, "{name}: no pale rim on a dark ground: {m:?}");
    assert!(m.full > 0.985, "{name}: the strokes are solid: {m:?}");
    assert!(m.bare < 0.001, "{name}: the paper is gone: {m:?}");
    assert!((0.95..1.06).contains(&m.area), "{name}: the strokes are as wide as they were: {m:?}");
}

#[test]
fn a_seal_comes_off_white_paper() {
    let cover = coverage(seal);
    let paper = Paper { colour: [0.985; 3], light: even, noise: 1.5, jpeg: None };
    let cut = lifted(&photograph(&cover, RED, &paper, |_, _| false), Kind::Seal);
    check("white", &cut, &cover, on_white(RED, paper.colour), [2.0, 16.0, 8.0]);
    assert_eq!(outline(&cut), Outline::Round);
    // Trimmed to the ring, which is 556 pixels across.
    assert!(cut.width().abs_diff(558) <= 3 && cut.height().abs_diff(558) <= 3, "{} by {}", cut.width(), cut.height());
}

#[test]
fn a_seal_comes_off_yellowed_paper_in_warm_light() {
    let cover = coverage(seal);
    let paper = Paper {
        colour: [0.95, 0.90, 0.76],
        light: |x, y| [0.96 - 0.05 * x, 0.94 - 0.10 * x - 0.05 * y, 0.90 - 0.20 * x - 0.10 * y],
        noise: 3.0,
        jpeg: Some(85),
    };
    let cut = lifted(&photograph(&cover, RED, &paper, |_, _| false), Kind::Seal);
    check("yellow", &cut, &cover, on_white(RED, paper.colour), [5.0, 16.0, 10.0]);
}

/// The shadow of a hand across the seal, darker towards one corner.
fn shadow(x: f64, y: f64) -> [f64; 3] {
    let inside = 1.0 / (1.0 + (-(x * 0.8 + y * 0.6 - 0.62) * 80.0).exp());
    [(1.0 - 0.45 * inside) * (1.0 - 0.3 * ((x - 0.3).powi(2) + (y - 0.3).powi(2))); 3]
}

#[test]
fn a_shadow_across_the_seal_goes_with_the_paper() {
    let cover = coverage(seal);
    let paper = Paper { colour: [0.93, 0.92, 0.88], light: shadow, noise: 4.0, jpeg: Some(75) };
    let cut = lifted(&photograph(&cover, RED, &paper, |_, _| false), Kind::Seal);
    check("shadow", &cut, &cover, on_white(RED, paper.colour), [6.0, 16.0, 10.0]);
}

#[test]
fn the_noise_of_a_small_jpeg_leaves_nothing_behind() {
    let cover = coverage(seal);
    let paper = Paper { colour: [0.97; 3], light: even, noise: 2.0, jpeg: Some(35) };
    let cut = lifted(&photograph(&cover, RED, &paper, |_, _| false), Kind::Seal);
    check("jpeg", &cut, &cover, on_white(RED, paper.colour), [7.0, 16.0, 10.0]);
}

#[test]
fn print_around_and_under_a_seal_is_left_out_unless_asked_for() {
    let cover = coverage(seal);
    let paper = Paper { colour: [0.98; 3], light: even, noise: 2.0, jpeg: Some(85) };
    // Lines of print: upright strokes 3 pixels wide in rows 40 apart.
    let print = |x: usize, y: usize| y % 40 < 18 && x % 13 < 3 && x > 20 && x < 620;
    let picture = photograph(&cover, RED, &paper, print);
    let ready = Prepared::new(&picture, Kind::Seal).unwrap();
    assert!(ready.has_other_ink());
    let cut = ready.cut(Settings::default()).unwrap();
    let m = measure(&cut, &cover, RED);
    println!("print: {m:?}");
    assert!(m.ink < 5.0 && m.edge < 24.0 && m.bare < 0.001, "the seal alone: {m:?}");
    assert!(m.full > 0.997, "whole where print hides its ink: {m:?}");
    let dark = |p: &Picture| p.rgba().as_chunks::<4>().0.iter().filter(|p| p[3] > 128 && p[0] < 90).count();
    let all = ready.cut(Settings { one_ink: false, ..Settings::default() }).unwrap();
    assert!(dark(&cut) == 0 && dark(&all) > 2000, "{} dark pixels alone, {} with the print", dark(&cut), dark(&all));
}

#[test]
fn a_pen_signature_keeps_its_ink_in_a_shadow() {
    let cover = coverage(pen);
    let paper = Paper { colour: [0.93, 0.91, 0.84], light: shadow, noise: 3.0, jpeg: Some(80) };
    for ink in [BLACK, [0.10, 0.18, 0.62]] {
        let cut = lifted(&photograph(&cover, ink, &paper, |_, _| false), Kind::Signature);
        check("pen", &cut, &cover, on_white(ink, paper.colour), [7.0, 22.0, 14.0]);
        assert_eq!(outline(&cut), Outline::Other);
    }
}

#[test]
fn a_stronger_setting_keeps_less() {
    let cover = coverage(seal);
    let paper = Paper { colour: [0.96; 3], light: even, noise: 2.0, jpeg: None };
    let ready = Prepared::new(&photograph(&cover, RED, &paper, |_, _| false), Kind::Seal).unwrap();
    let area = |strength| {
        let cut = ready.cut(Settings { strength, ..Settings::default() }).unwrap();
        cut.rgba().as_chunks::<4>().0.iter().map(|p| u64::from(p[3])).sum::<u64>()
    };
    let areas = [0, 25, 50, 75, 100].map(area);
    assert!(areas.windows(2).all(|w| w[0] > w[1]), "{areas:?}");
    assert!(areas[4] * 100 > areas[0] * 70, "even the strongest keeps the strokes: {areas:?}");
}

#[test]
fn a_clear_picture_is_only_trimmed() {
    let cover = coverage(seal);
    let rgba = cover.iter().flat_map(|a| [200, 30, 40, (a * 255.0).round() as u8]).collect();
    let picture = Picture::new(SIDE as u32, SIDE as u32, rgba).unwrap();
    let ready = Prepared::new(&picture, Kind::Seal).unwrap();
    assert!(ready.was_clear());
    let cut = ready.cut(Settings { strength: 100, one_ink: true }).unwrap();
    assert_eq!(Some(cut), picture.trimmed(), "the pixels are the ones it came with");
}

#[test]
fn a_seal_is_found_on_a_page_on_a_table() {
    let cover = coverage(seal);
    let (w, h) = (1500usize, 2000usize);
    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let table = x > 1400 || y > 1880;
            let print = y > 200 && y < 1000 && y % 50 < 22 && x % 17 < 4 && x > 120 && x < 1280;
            let mut c = if table {
                [0.36, 0.24, 0.15]
            } else if print {
                [0.1; 3]
            } else {
                [0.93, 0.92, 0.88]
            };
            if (700..1340).contains(&x) && (1100..1740).contains(&y) {
                let a = cover[(y - 1100) * SIDE + x - 700];
                c = [0, 1, 2].map(|k| c[k] * (1.0 - a) + RED[k] * a);
            }
            let light = 1.0 - 0.35 * ((x as f64 / 2000.0 - 0.3).powi(2) + (y as f64 / 2000.0 - 0.4).powi(2));
            rgba.extend(c.map(|v| (v * light * 255.0).round() as u8));
            rgba.push(255);
        }
    }
    let cut = lifted(&Picture::new(w as u32, h as u32, rgba).unwrap(), Kind::Seal);
    check("page", &cut, &cover, on_white(RED, [0.93, 0.92, 0.88]), [3.0, 18.0, 10.0]);
}

#[test]
fn bare_paper_has_no_mark() {
    let cover = vec![0.0; SIDE * SIDE];
    let paper = Paper { colour: [0.95, 0.93, 0.88], light: shadow, noise: 4.0, jpeg: Some(70) };
    let picture = photograph(&cover, RED, &paper, |_, _| false);
    assert!(Prepared::new(&picture, Kind::Seal).and_then(|p| p.cut(Settings::default())).is_err());
}

#[test]
fn strips_side_by_side_are_the_seal() {
    let cover = coverage(seal);
    let paper = Paper { colour: [0.985; 3], light: even, noise: 1.5, jpeg: None };
    let cut = lifted(&photograph(&cover, RED, &paper, |_, _| false), Kind::Seal);
    for count in [1, 2, 3, 7, 30, cut.width() as usize] {
        let parts = strips(&cut, count).unwrap();
        assert_eq!(parts.len(), count);
        let widths = parts.iter().map(|p| p.width());
        assert!(widths.clone().max().unwrap() - widths.min().unwrap() <= 1, "even strips");
        let row = |p: &Picture, y: usize| p.rgba()[y * p.width() as usize * 4..(y + 1) * p.width() as usize * 4].to_vec();
        let joined: Vec<u8> = (0..cut.height() as usize).flat_map(|y| parts.iter().flat_map(move |p| row(p, y)).collect::<Vec<_>>()).collect();
        assert!(joined == cut.rgba(), "{count} strips join without a gap or a repeat");
    }
    assert!(strips(&cut, 0).is_none() && strips(&cut, cut.width() as usize + 1).is_none());
}

#[test]
fn damaged_sizes_are_refused() {
    assert!(Picture::new(0, 4, Vec::new()).is_err());
    assert!(Picture::new(4, 4, vec![0; 60]).is_err());
    assert!(Picture::new(u32::MAX, u32::MAX, Vec::new()).is_err());
    for (w, h) in [(1, 1), (1, 40), (3, 2)] {
        let picture = Picture::new(w, h, [200, 20, 30, 255].repeat((w * h) as usize)).unwrap();
        // Whatever it makes of so little, it says so and goes on.
        let _ = Prepared::new(&picture, Kind::Seal).and_then(|p| p.cut(Settings::default()));
    }
}

/// The strokes of characters, a few to each cell of 27 pixels: print as dense as a contract's.
fn characters(x: usize, y: usize) -> bool {
    let (cx, cy, x, y) = (x / 27, y / 34, x % 27, y % 34);
    if y >= 24 || x >= 24 {
        return false;
    }
    let of = (cx * 7 + cy * 13) % 5;
    let across = [[3, 12, 21], [2, 9, 20], [6, 14, 22], [1, 11, 17], [4, 10, 21]][of].iter().any(|row| y.abs_diff(*row) <= 1);
    let down = [[4, 12], [11, 20], [6, 17], [3, 21], [12, 19]][of].iter().any(|column| x.abs_diff(*column) <= 1);
    across && (1..23).contains(&x) || down
}

/// `picture` as a phone takes it from further away: `side` pixels wide, kept as a JPEG of `quality`.
fn from_afar(picture: &Picture, side: u32, quality: u8) -> Picture {
    let small = picture.fitted(side);
    let rgb = small.rgba().as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let image = Image::from_u8(small.width(), small.height(), ChannelLayout::Rgb, rgb).unwrap();
    let jpeg = halopdf_image_codecs::encode(&image, Format::Jpeg, &EncodeOptions { jpeg_quality: quality, ..EncodeOptions::default() }).unwrap();
    Picture::new(small.width(), small.height(), halopdf_image_codecs::decode(&jpeg).unwrap().to_rgba8()).unwrap()
}

/// How much of the strokes is missing where print lies on them, how much where none does, and how much print is taken for ink,
/// each as a share of the strokes there, or of the print beside them.
fn gaps(side: u32, quality: u8) -> [f64; 3] {
    let cover = coverage(seal);
    let paper = Paper { colour: [0.93, 0.92, 0.89], light: |x, y| [0.98 - 0.12 * x - 0.06 * y; 3], noise: 3.0, jpeg: None };
    let picture = photograph(&cover, RED, &paper, characters);
    let cut = lifted(&from_afar(&picture, side, quality), Kind::Seal);
    let mark = |v: &dyn Fn(usize) -> f64| {
        let rgba = (0..SIDE * SIDE).flat_map(|i| [0, 0, 0, (v(i) * 255.0).round() as u8]).collect();
        Picture::new(SIDE as u32, SIDE as u32, rgba).unwrap().fitted(side)
    };
    let (ink, print) = (mark(&|i| cover[i]), mark(&|i| f64::from(u8::from(characters(i % SIDE, i / SIDE)))));
    let alpha = |p: &Picture, i: usize| f64::from(p.rgba()[i * 4 + 3]) / 255.0;
    // The mark is trimmed: it lies where it agrees best.
    let (w, h) = (cut.width() as i64, cut.height() as i64);
    let at = |i: usize, dx: i64, dy: i64| {
        let (x, y) = ((i % side as usize) as i64 - dx, (i / side as usize) as i64 - dy);
        if x < 0 || y < 0 || x >= w || y >= h { 0.0 } else { alpha(&cut, (y * w + x) as usize) }
    };
    let all = (side * side) as usize;
    let off = |dx: i64, dy: i64| (0..all).map(|i| (at(i, dx, dy) - alpha(&ink, i)).abs()).sum::<f64>();
    let middle = i64::from(side) / 16;
    let (dx, dy) = (0..2 * middle).flat_map(|x| (0..2 * middle).map(move |y| (x, y))).min_by(|a, b| off(a.0, a.1).total_cmp(&off(b.0, b.1))).unwrap();
    let mut sums = [[0.0f64; 2]; 3];
    for i in 0..all {
        let (ink, print, got) = (alpha(&ink, i), alpha(&print, i), at(i, dx, dy));
        if ink > 0.6 {
            let k = usize::from(print < 0.3);
            sums[k] = [sums[k][0] + (ink - got).max(0.0), sums[k][1] + ink];
        } else if ink < 0.02 && print > 0.3 {
            sums[2] = [sums[2][0] + got, sums[2][1] + print];
        }
    }
    sums.map(|[missing, all]| missing / all.max(1.0))
}

/// A seal that is small in the photo has strokes as thin as the print over them, whose rows run on past the edge of the photo.
#[test]
fn a_small_seal_over_print_has_few_gaps() {
    for (side, quality, most) in
        [(400, 85, [0.07, 0.03, 0.02]), (300, 85, [0.08, 0.03, 0.03]), (220, 85, [0.10, 0.06, 0.06]), (220, 60, [0.15, 0.11, 0.08])]
    {
        let found = gaps(side, quality);
        println!("{side} pixels at {quality}: {found:.3?}");
        assert!(found.iter().zip(most).all(|(found, most)| *found < most), "{side} pixels at {quality}: {found:.3?}, not {most:?}");
    }
}
