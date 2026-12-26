//! The inks of a page, one from the other: the text, a watermark under it, a seal pressed over it. Where they cross, the detector
//! sees one tangle and finds no line in it. With each ink on paper of its own, every line is by itself.
//!
//! An ink is a colour, and of one colour light print is apart from dark. What an ink hides of another is filled in from around it.

use crate::OcrImage;

/// One ink of a page.
pub(crate) struct Layer {
    /// The page with this ink alone, as strong as black on white.
    pub(crate) image: OcrImage,
    /// Whether it is the darkest there is, as text mostly is.
    pub(crate) darkest: bool,
}

/// The inks of a page that cross one another.
pub(crate) struct Layers {
    pub(crate) layers: Vec<Layer>,
    /// Of each pixel, which of `layers` its ink is; [`NONE`] for paper, [`OTHER`] for ink that crosses none.
    pub(crate) whose: Vec<u8>,
    pub(crate) width: usize,
}

pub(crate) const NONE: u8 = u8::MAX;
pub(crate) const OTHER: u8 = u8::MAX - 1;

/// How much darker than its paper a pixel is, of 255, in red, green and blue.
type Dark = [u8; 3];

/// The most inks that are told apart.
const MOST: usize = 6;
/// An ink is at least this share of all there is.
const LEAST: f32 = 0.01;
/// Light print is at most this dark, of the dark print's.
const LIGHTER: f32 = 0.74;
/// Print fades out within so many pixels.
const EDGE: usize = 2;

/// The inks of `image`, when some of them cross.
pub(crate) fn layers(image: &OcrImage) -> Option<Layers> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    if w < 32 || h < 32 {
        return None;
    }
    let dark = against_paper(image);
    let most: Vec<u8> = dark.iter().map(|d| d[0].max(d[1]).max(d[2])).collect();
    let faint = faintest(&most);
    let core = cores(&most, w, faint);
    if core.len() < 200 {
        return None;
    }
    let hues = hues(&dark, &core, w);
    let depth = {
        let levels = core.iter().filter(|i| hue_of(around(&dark, **i, w), &hues).is_none()).map(|i| dark[*i as usize]);
        share_from_top(levels.map(|d| d[0].min(d[1]).min(d[2])), 0.05)
    };
    // The colour of each pixel's ink, 0 for grey and black, and how much there is of it.
    let ink: Vec<(u8, u8)> = dark
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let (least, most) = (d[0].min(d[1]).min(d[2]), most[i]);
            if most <= faint {
                return (NONE, 0);
            }
            // Black stays black under any ink that is seen through.
            if f32::from(least) > 0.55 * depth {
                return (0, least);
            }
            match hue_of(d.map(f32::from), &hues) {
                Some(hue) => (hue as u8 + 1, most),
                None => (0, least.max(faint)),
            }
        })
        .collect();
    let pieces = Pieces::of(&most, w, faint);
    let families = hues.len() + 1;
    let mut splits = Vec::with_capacity(families);
    for family in 0..families as u8 {
        splits.push(split(&ink, &core, &pieces, &most, w, family));
    }
    // Which ink each pixel is: of each colour the dark print first, then the light.
    let mut index = vec![[OTHER; 2]; families];
    let mut inks: Vec<(u8, Option<bool>, f32)> = Vec::new();
    for (family, split) in splits.iter().enumerate() {
        for (light, level) in [(false, split.level), (true, split.light)] {
            if let Some(level) = level.filter(|_| inks.len() < MOST) {
                index[family][usize::from(light)] = inks.len() as u8;
                inks.push((family as u8, split.light.map(|_| light), level));
            }
        }
    }
    if inks.len() < 2 {
        return None;
    }
    let near = near_dark(&ink, &splits, w);
    let whose: Vec<u8> = ink
        .iter()
        .zip(&near)
        .map(|((family, much), near)| match splits.get(*family as usize) {
            None => NONE,
            Some(split) if split.light.is_some() && *much <= split.cut => match *near {
                // The edge of dark print, not light print.
                NONE => index[*family as usize][1],
                near => index[near as usize][0],
            },
            Some(_) => index[*family as usize][0],
        })
        .collect();
    let crossed = crossing(&whose, &core, &pieces, inks.len());
    let kept: Vec<usize> = (0..inks.len()).filter(|i| crossed[*i]).collect();
    if kept.len() < 2 {
        return None;
    }
    let darkest = kept.iter().copied().filter(|i| inks[*i].0 == 0).max_by(|a, b| inks[*a].2.total_cmp(&inks[*b].2)).unwrap_or(kept[0]);
    let layers = kept.iter().map(|own| alone(&ink, &whose, &inks, *own, image)).collect::<Option<Vec<_>>>()?;
    let layers = layers.into_iter().zip(&kept).map(|(image, own)| Layer { image, darkest: *own == darkest }).collect();
    let renamed = |v: u8| match v {
        NONE => NONE,
        v => kept.iter().position(|k| *k == v as usize).map_or(OTHER, |at| at as u8),
    };
    Some(Layers { layers, whose: whose.into_iter().map(renamed).collect(), width: w })
}

/// How dark each pixel of `image` is against the paper around it.
fn against_paper(image: &OcrImage) -> Vec<Dark> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let side = (((w * h) as f64).sqrt() / 45.0).round().clamp(16.0, 96.0) as usize;
    let (columns, rows) = (w.div_ceil(side), h.div_ceil(side));
    let pixels = image.rgba().as_chunks::<4>().0;
    let mut paper = vec![[255u8; 3]; columns * rows];
    for (i, colour) in paper.iter_mut().enumerate() {
        let (x0, y0) = (i % columns * side, i / columns * side);
        let mut counts = [[0u32; 256]; 3];
        let mut all = 0;
        for y in (y0..(y0 + side).min(h)).step_by(2) {
            for p in pixels.get(y * w + x0..y * w + (x0 + side).min(w)).unwrap_or_default().iter().step_by(2) {
                all += 1;
                (0..3).for_each(|c| counts[c][p[c] as usize] += 1);
            }
        }
        for (c, counts) in counts.iter().enumerate() {
            let mut above = 0;
            colour[c] = (0..256).rev().find(|v| {
                above += counts[*v];
                above * 10 > all
            }).unwrap_or(255) as u8;
        }
    }
    // Large print fills whole squares: what is dark among lighter ones isn't paper.
    for lighten in [true, false] {
        let from = paper.clone();
        for (i, colour) in paper.iter_mut().enumerate() {
            let (x, y) = (i % columns, i / columns);
            for ny in y.saturating_sub(2)..(y + 3).min(rows) {
                for near in &from[ny * columns + x.saturating_sub(2)..ny * columns + (x + 3).min(columns)] {
                    (0..3).for_each(|c| colour[c] = if lighten { colour[c].max(near[c]) } else { colour[c].min(near[c]) });
                }
            }
        }
    }
    let place = |v: usize, count: usize| {
        let at = ((v as f32 + 0.5) / side as f32 - 0.5).clamp(0.0, (count - 1) as f32);
        (at as usize, (at as usize + 1).min(count - 1), at.fract())
    };
    let across: Vec<_> = (0..w).map(|x| place(x, columns)).collect();
    let mut out = Vec::with_capacity(w * h);
    for (y, row) in pixels.chunks_exact(w).enumerate() {
        let (top, bottom, down) = place(y, rows);
        let light: Vec<[f32; 3]> = (0..columns)
            .map(|x| [0, 1, 2].map(|c| f32::from(paper[top * columns + x][c]) * (1.0 - down) + f32::from(paper[bottom * columns + x][c]) * down))
            .collect();
        out.extend(row.iter().zip(&across).map(|(p, (left, right, share))| {
            [0, 1, 2].map(|c| {
                let paper = light[*left][c] * (1.0 - share) + light[*right][c] * share;
                (255.0 - 255.0 * f32::from(p[c]) / paper.max(1.0)).max(0.0) as u8
            })
        }));
    }
    out
}

/// How dark the paper's own pattern and grain get.
fn faintest(most: &[u8]) -> u8 {
    let mut counts = [0usize; 256];
    most.iter().step_by(3).for_each(|v| counts[*v as usize] += 1);
    let all: usize = counts.iter().sum();
    let share = |of: f32| {
        let mut below = 0;
        counts.iter().position(|n| {
            below += n;
            below as f32 >= of * all as f32
        })
    };
    let (middle, low) = (share(0.5).unwrap_or(0) as f32, share(0.16).unwrap_or(0) as f32);
    (middle + 3.0 * (middle - low)).clamp(15.0, 40.0) as u8
}

/// The pixels in the middle of print: none beside them is clearly darker.
fn cores(most: &[u8], w: usize, faint: u8) -> Vec<u32> {
    let mut out = Vec::new();
    for y in 1..(most.len() / w).saturating_sub(1) {
        let rows = [&most[(y - 1) * w..y * w], &most[y * w..(y + 1) * w], &most[(y + 1) * w..(y + 2) * w]];
        for x in 1..w - 1 {
            let own = rows[1][x];
            if own > faint.saturating_add(8) && rows.iter().all(|row| row[x - 1..x + 2].iter().all(|v| *v <= own.saturating_add(6))) {
                out.push((y * w + x) as u32);
            }
        }
    }
    out
}

/// The mean of the nine pixels at core `i`.
fn around(dark: &[Dark], i: u32, w: usize) -> [f32; 3] {
    let mut sum = [0.0f32; 3];
    for start in [i as usize - w - 1, i as usize - 1, i as usize + w - 1] {
        for d in &dark[start..start + 3] {
            (0..3).for_each(|c| sum[c] += f32::from(d[c]) / 9.0);
        }
    }
    sum
}

/// How far a colour is from grey, and in which direction round it (degrees). `None` when it is as good as grey.
fn hue([r, g, b]: [f32; 3]) -> Option<f32> {
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    if most - least <= 15.0 + 0.25 * most {
        return None;
    }
    Some((3f32.sqrt() * (g - b)).atan2(2.0 * r - g - b).to_degrees())
}

fn turned(a: f32, b: f32) -> f32 {
    ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs()
}

/// The colours of the ink, but for grey and black.
fn hues(dark: &[Dark], core: &[u32], w: usize) -> Vec<f32> {
    let mut counts = [0u32; 36];
    let mut coloured: Vec<f32> = Vec::new();
    for hue in core.iter().filter_map(|i| hue(around(dark, *i, w))) {
        counts[(hue.rem_euclid(360.0) / 10.0) as usize % 36] += 1;
        coloured.push(hue);
    }
    let least = (LEAST * core.len() as f32).max(120.0) as u32;
    let mut found = Vec::new();
    while found.len() < 3 {
        let near = |k: usize| (0..7).map(|i| counts[(k + 33 + i) % 36]).sum::<u32>();
        let Some(best) = (0..36).max_by_key(|k| near(*k)).filter(|k| near(*k) >= least) else { break };
        found.push(best as f32 * 10.0 + 5.0);
        (0..9).for_each(|i| counts[(best + 32 + i) % 36] = 0);
    }
    found
}

/// Which of `hues` a pixel has.
fn hue_of(dark: [f32; 3], hues: &[f32]) -> Option<usize> {
    let own = hue(dark)?;
    (0..hues.len()).min_by(|a, b| turned(own, hues[*a]).total_cmp(&turned(own, hues[*b])))
}

/// The value that `share` of `values` are above.
fn share_from_top(values: impl Iterator<Item = u8>, share: f32) -> f32 {
    let mut counts = [0usize; 256];
    values.for_each(|v| counts[v as usize] += 1);
    let all: usize = counts.iter().sum();
    let mut above = 0;
    let at = (0..256).rev().find(|v| {
        above += counts[*v];
        above as f32 > share * all as f32
    });
    at.unwrap_or(0) as f32
}

/// The pieces of ink that hang together, whatever ink it is.
struct Pieces {
    of: Vec<u32>,
    boxes: Vec<[u32; 4]>,
}

impl Pieces {
    fn of(most: &[u8], w: usize, faint: u8) -> Pieces {
        // Runs of ink along each row, joined with those they touch in the row above.
        let mut parent: Vec<u32> = Vec::new();
        let mut runs: Vec<(u32, u32, u32)> = Vec::new();
        fn root(parent: &mut [u32], mut i: u32) -> u32 {
            while parent[i as usize] != i {
                parent[i as usize] = parent[parent[i as usize] as usize];
                i = parent[i as usize];
            }
            i
        }
        let mut above = 0..0;
        for (y, row) in most.chunks_exact(w).enumerate() {
            let first = runs.len();
            let mut x = 0;
            let mut over = above.start;
            while x < w {
                if row[x] <= faint {
                    x += 1;
                    continue;
                }
                let start = x;
                while x < w && row[x] > faint {
                    x += 1;
                }
                let own = runs.len() as u32;
                parent.push(own);
                while over < above.end && (runs[over].2 as usize) < start {
                    over += 1;
                }
                let mut k = over;
                while k < above.end && runs[k].1 as usize <= x {
                    let (a, b) = (root(&mut parent, k as u32), root(&mut parent, own));
                    parent[a.max(b) as usize] = a.min(b);
                    k += 1;
                }
                runs.push((y as u32, start as u32, x as u32));
            }
            above = first..runs.len();
        }
        let mut of = vec![u32::MAX; most.len()];
        let mut names = vec![u32::MAX; runs.len()];
        let mut boxes: Vec<[u32; 4]> = Vec::new();
        for (i, (y, start, end)) in runs.iter().enumerate() {
            let root = root(&mut parent, i as u32) as usize;
            if names[root] == u32::MAX {
                names[root] = boxes.len() as u32;
                boxes.push([u32::MAX, u32::MAX, 0, 0]);
            }
            let b = &mut boxes[names[root] as usize];
            *b = [b[0].min(*start), b[1].min(*y), b[2].max(*end), b[3].max(y + 1)];
            of[*y as usize * w + *start as usize..*y as usize * w + *end as usize].fill(names[root]);
        }
        Pieces { of, boxes }
    }
}

/// How dark the print of one colour is, and whether there is lighter print too.
#[derive(Clone, Copy, Debug, Default)]
struct Split {
    /// The dark print, or all of it.
    level: Option<f32>,
    light: Option<f32>,
    /// The lightest that dark print is.
    cut: u8,
}

/// Tell light print of one colour from dark print by what is surely light: pieces that have nothing dark in them, and
/// places inside large letters. The thin strokes of dark print are light too, but they hang on dark ones.
fn split(ink: &[(u8, u8)], core: &[u32], pieces: &Pieces, most: &[u8], w: usize, family: u8) -> Split {
    let own = |i: &&u32| ink[**i as usize].0 == family;
    let count = core.iter().filter(own).count();
    if count < 120 || (count as f32) < LEAST * core.len() as f32 {
        return Split::default();
    }
    let level = share_from_top(core.iter().filter(own).map(|i| ink[*i as usize].1), 0.05);
    let limit = (LIGHTER * level) as u8;
    let mut darkest = vec![0u8; pieces.boxes.len()];
    let mut foreign = vec![0i32; pieces.boxes.len()];
    for i in core {
        let piece = pieces.of[*i as usize] as usize;
        let (whose, much) = ink[*i as usize];
        darkest[piece] = darkest[piece].max(much);
        foreign[piece] += if whose == family { -1 } else { 9 };
    }
    let letter = |piece: usize| {
        let b = pieces.boxes[piece];
        (b[2] - b[0]).min(b[3] - b[1]) >= 6 && foreign[piece] < 0
    };
    let mut sure = [0usize; 256];
    for i in core.iter().filter(own) {
        let (i, piece) = (*i as usize, pieces.of[*i as usize] as usize);
        if letter(piece) && darkest[piece] <= limit || ink[i].1 <= limit && even(most, i, w) {
            sure[ink[i].1 as usize] += 1;
        }
    }
    let all: usize = sure.iter().sum();
    if all < 200.max(count / 60) {
        return Split { level: Some(level), light: None, cut: 0 };
    }
    let mut below = 0;
    let mut share = |of: f32| {
        below = 0;
        sure.iter().position(|n| {
            below += n;
            below as f32 >= of * all as f32
        })
    };
    let (light, high) = (share(0.5).unwrap_or(0) as f32, share(0.95).unwrap_or(0) as f32);
    let cut = (high + 10.0).min(0.5 * (high + level)) as u8;
    Split { level: Some(level), light: Some(light), cut }
}

/// Whether the ink around pixel `i` is all alike.
fn even(most: &[u8], i: usize, w: usize) -> bool {
    const REACH: usize = 3;
    if i < REACH * (w + 1) || i + REACH * (w + 1) >= most.len() {
        return false;
    }
    let own = most[i];
    [i - REACH * w, i + REACH * w, i - REACH, i + REACH, i - REACH * (w + 1), i + REACH * (w + 1), i - REACH * (w - 1), i + REACH * (w - 1)]
        .iter()
        .all(|k| most[*k].abs_diff(own) < 16)
}

/// Of each pixel, the colour of the dark print it is beside, or [`NONE`].
fn near_dark(ink: &[(u8, u8)], splits: &[Split], w: usize) -> Vec<u8> {
    let mut near: Vec<u8> = ink
        .iter()
        .map(|(family, much)| match splits.get(*family as usize) {
            Some(split) if *much > split.cut && split.level.is_some() => *family,
            _ => NONE,
        })
        .collect();
    // Along the rows, then down the columns.
    for row in near.chunks_exact_mut(w) {
        spread(row);
    }
    let from = near.clone();
    for (i, own) in near.iter_mut().enumerate().filter(|(_, own)| **own == NONE) {
        let beside = (1..=EDGE).flat_map(|k| [i.checked_sub(k * w), Some(i + k * w)]).flatten();
        *own = beside.filter_map(|k| from.get(k)).copied().find(|v| *v != NONE).unwrap_or(NONE);
    }
    near
}

fn spread(row: &mut [u8]) {
    let from = row.to_vec();
    for (x, own) in row.iter_mut().enumerate().filter(|(_, own)| **own == NONE) {
        let near = from[x.saturating_sub(EDGE)..(x + EDGE + 1).min(from.len())].iter();
        *own = near.copied().find(|v| *v != NONE).unwrap_or(NONE);
    }
}

/// Which inks touch another.
fn crossing(whose: &[u8], core: &[u32], pieces: &Pieces, inks: usize) -> Vec<bool> {
    let mut counts = vec![[0u32; MOST]; pieces.boxes.len()];
    for i in core {
        if let Some(n) = counts[pieces.of[*i as usize] as usize].get_mut(whose[*i as usize] as usize) {
            *n += 1;
        }
    }
    let mut out = vec![0; inks];
    for counts in counts {
        for a in 0..inks {
            let others = (0..inks).filter(|b| *b != a).map(|b| counts[b]).sum::<u32>();
            out[a] += counts[a].min(others).min(200);
        }
    }
    out.into_iter().map(|n| n >= 60).collect()
}

/// The page with ink `own` alone, black on white.
fn alone(ink: &[(u8, u8)], whose: &[u8], inks: &[(u8, Option<bool>, f32)], own: usize, image: &OcrImage) -> Option<OcrImage> {
    let w = image.width() as usize;
    let (family, _, level) = inks[own];
    let covers = |other: u8| {
        let Some((theirs, _, dark)) = inks.get(other as usize) else { return false };
        match (family, *theirs) {
            (_, 0) => *dark > level,
            (0, _) => false,
            _ => *dark > 0.8 * level,
        }
    };
    let covers: Vec<bool> = (0..=255u8).map(|v| v as usize != own && covers(v)).collect();
    let strength = 220.0 / level.max(1.0);
    let mut much: Vec<u8> = Vec::with_capacity(ink.len());
    let mut hidden = Vec::with_capacity(ink.len());
    for ((_, amount), whose) in ink.iter().zip(whose) {
        much.push(if *whose as usize == own { (f32::from(*amount) * strength).min(255.0) as u8 } else { 0 });
        hidden.push(covers[*whose as usize]);
    }
    fill(&mut much, &hidden, w);
    let rgba = much.iter().flat_map(|v| [255 - v, 255 - v, 255 - v, 255]).collect();
    OcrImage::new(image.width(), image.height(), rgba).ok()
}

/// Give the `hidden` pixels what those around them have on average.
fn fill(much: &mut [u8], hidden: &[bool], w: usize) {
    const REACH: usize = 5;
    let h = much.len() / w;
    let stride = w + 1;
    let (mut sums, mut counts) = (vec![0u32; stride * (h + 1)], vec![0u32; stride * (h + 1)]);
    for y in 0..h {
        let (mut sum, mut count) = (0, 0);
        for x in 0..w {
            if !hidden[y * w + x] {
                sum += u32::from(much[y * w + x]);
                count += 1;
            }
            // On a large page this runs over, which a difference doesn't mind.
            sums[(y + 1) * stride + x + 1] = sums[y * stride + x + 1].wrapping_add(sum);
            counts[(y + 1) * stride + x + 1] = counts[y * stride + x + 1] + count;
        }
    }
    for (i, _) in hidden.iter().enumerate().filter(|(_, hidden)| **hidden) {
        let (x, y) = (i % w, i / w);
        let (x0, y0, x1, y1) = (x.saturating_sub(REACH), y.saturating_sub(REACH), (x + REACH + 1).min(w), (y + REACH + 1).min(h));
        let two = |table: &[u32], a: usize, b: usize| table[a].wrapping_add(table[b]);
        let within = |table: &[u32]| two(table, y1 * stride + x1, y0 * stride + x0).wrapping_sub(two(table, y0 * stride + x1, y1 * stride + x0));
        much[i] = within(&sums).checked_div(within(&counts)).unwrap_or(0).min(255) as u8;
    }
}
