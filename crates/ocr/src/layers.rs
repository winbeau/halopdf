//! The inks of a page, one from the other: the text, a watermark under it, a seal pressed over it. Where they cross, the detector
//! sees one tangle and finds no line in it. With each ink on paper of its own, every line is by itself.
//!
//! An ink is a colour, and of one colour light print is apart from dark. What an ink hides of another is filled in from around it.

use rten_imageproc::{PointF, RotatedRect, Vec2};

use crate::OcrImage;

/// The inks of a page that cross one another, those that don't on one sheet. The first sheet has the darkest, as text mostly is.
pub(crate) struct Layers {
    /// Whether the ink of each sheet is light print, such as a watermark.
    pub(crate) light: Vec<bool>,
    /// Of each pixel, which sheet its ink is on, or [`NONE`].
    pub(crate) whose: Vec<u8>,
    pub(crate) width: usize,
    /// Text is printed on panels or pictures, too, which are on no sheet.
    pub(crate) panels: bool,
    inks: Vec<Ink>,
    /// Which of `inks` each sheet has.
    sheets: Vec<Vec<usize>>,
    /// Of each pixel, which of `inks` its ink is, and how much there is of it.
    print: Vec<(u8, u8)>,
}

impl Layers {
    /// The page with the ink of sheet `own` alone, as strong as black on white.
    pub(crate) fn image(&self, own: usize) -> Option<OcrImage> {
        let sheet = self.sheets.get(own)?;
        let grey = self.alone(sheet);
        let rgba = grey.iter().flat_map(|v| [255 - v, 255 - v, 255 - v, 255]).collect();
        OcrImage::new(self.width as u32, (self.whose.len() / self.width) as u32, rgba).ok()
    }

    /// How much ink each pixel of the page has with the inks of `sheet` alone.
    fn alone(&self, sheet: &[usize]) -> Vec<u8> {
        // How much stronger each ink is made, none for one that isn't on the sheet, and whether it hides what is.
        let strength: Vec<f32> = (0..=255).map(|v| if sheet.contains(&v) { 220.0 / self.inks[v].level.max(1.0) } else { 0.0 }).collect();
        let hides =
            |v: usize| !sheet.contains(&v) && self.inks.get(v).is_some_and(|ink| sheet.first().is_some_and(|own| ink.hides(&self.inks[*own])));
        let hides: Vec<bool> = (0..=255).map(hides).collect();
        let mut grey: Vec<u8> = self.print.iter().map(|(ink, much)| (f32::from(*much) * strength[usize::from(*ink)]).min(255.0) as u8).collect();
        let hidden: Vec<bool> = self.print.iter().map(|(ink, _)| hides[usize::from(*ink)]).collect();
        fill(&mut grey, &hidden, self.width);
        grey
    }

    /// Where the ink of the sheets `own` is: the box around it that falls by `falls` degrees, with room for a line to be seen as
    /// one also from further away.
    pub(crate) fn around(&self, own: std::ops::Range<usize>, falls: f32) -> Option<RotatedRect> {
        let (sin, cos) = falls.to_radians().sin_cos();
        let mut b = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
        for (y, row) in self.whose.chunks_exact(self.width).enumerate() {
            let on = |v: &u8| own.contains(&usize::from(*v));
            // Of a row the ends say all.
            for x in [row.iter().position(on), row.iter().rposition(on)].into_iter().flatten() {
                let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
                let (u, v) = (x * cos + y * sin, y * cos - x * sin);
                b = [b[0].min(u), b[1].min(v), b[2].max(u), b[3].max(v)];
            }
        }
        let (u, v) = (0.5 * (b[0] + b[2]), 0.5 * (b[1] + b[3]));
        let centre = PointF::from_yx(u * sin + v * cos, u * cos - v * sin);
        (b[0] < b[2]).then(|| RotatedRect::new(centre, Vec2::from_yx(-cos, sin), b[2] - b[0] + 2.0 * ROOM, b[3] - b[1] + 2.0 * ROOM))
    }

    /// The box around what may be letters of sheet `own` outside `lines`, when there are more than a few.
    pub(crate) fn unread(&self, own: usize, lines: &[RotatedRect]) -> Option<RotatedRect> {
        let mut rest: Vec<u8> = self.whose.iter().map(|v| u8::from(usize::from(*v) == own)).collect();
        lines.iter().flat_map(|at| self.pixels(at)).for_each(|i| rest[i] = 0);
        let pieces = Pieces::of(&rest, self.width, 0).boxes;
        let size = |p: &[u32; 4]| (p[2] - p[0], p[3] - p[1]);
        let mut letters: Vec<[u32; 4]> = pieces
            .iter()
            .copied()
            .filter(|p| {
                let (w, h) = size(p);
                (7..=90).contains(&h) && 5 * w > h && w <= 4 * h
            })
            .collect();
        letters.sort_unstable_by_key(|p| p[1]);
        // Letters have others beside them, about as high.
        let middle = |p: &[u32; 4]| [0.5 * (p[0] + p[2]) as f32, 0.5 * (p[1] + p[3]) as f32];
        let beside = |i: usize| {
            let (own, high) = (middle(&letters[i]), size(&letters[i]).1 as f32);
            let near = letters[i..].iter().skip(1).chain(letters[..i].iter().rev()).take(200);
            let alike = |p: &&[u32; 4]| {
                let other = middle(p);
                (0.6..1.7).contains(&(size(p).1 as f32 / high)) && (own[0] - other[0]).hypot(own[1] - other[1]) < 2.0 * high
            };
            near.filter(alike).count() > 1
        };
        let letters = (0..letters.len()).filter(|i| beside(*i)).map(|i| letters[i]);
        let (count, b) =
            letters.fold((0, [u32::MAX, u32::MAX, 0, 0]), |(n, b), p| (n + 1, [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[2]), b[3].max(p[3])]));
        if count < 4 {
            return None;
        }
        // The rest of their lines, where letters hang together, and the lines it would cut through.
        let mut b = b.map(|v| v as f32);
        let mut others: Vec<([f32; 4], f32)> = pieces
            .iter()
            .filter(|p| (3..=90).contains(&size(p).1) && size(p).0 <= 20 * size(p).1)
            .map(|p| (p.map(|v| v as f32), 2.0 * (b[3] - b[1]).min(size(p).1.max(12) as f32)))
            .collect();
        others.extend(lines.iter().map(|at| {
            let c = at.corners();
            let of = |v: fn(&PointF) -> f32, pick: fn(f32, f32) -> f32| c.iter().map(v).reduce(pick).unwrap_or(0.0);
            ([of(|p| p.x, f32::min), of(|p| p.y, f32::min), of(|p| p.x, f32::max), of(|p| p.y, f32::max)], ROOM)
        }));
        // Each round may bring in what is beside the last; a page of specks has no end of them.
        for _ in 0..100 {
            let count = others.len();
            others.retain(|(p, near)| {
                let beside = p[0] < b[2] + near && p[2] > b[0] - near && p[1] < b[3] + near && p[3] > b[1] - near;
                if beside {
                    b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[2]), b[3].max(p[3])];
                }
                !beside
            });
            if others.len() == count {
                break;
            }
        }
        Some(level_box(b))
    }

    /// Whether the strokes of sheet `own` stand askew, as those of slanted letters do: few of their edges go straight up.
    pub(crate) fn leans(&self, own: usize) -> bool {
        /// So many rows further down an edge is looked for again, and so far aside.
        const DOWN: usize = 6;
        const ASIDE: usize = 6;
        let w = self.width;
        let edge = |i: usize| usize::from(self.whose[i]) == own && usize::from(self.whose[i - 1]) != own;
        let (mut straight, mut all) = (0u32, 0u32);
        for start in (0..self.whose.len().saturating_sub(DOWN * w)).step_by(w * 2) {
            for x in (ASIDE + 1..w - ASIDE).filter(|x| edge(start + x)) {
                let below = start + DOWN * w + x;
                let Some(off) = (0..=ASIDE).find(|d| edge(below - d) || edge(below + d)) else { continue };
                all += 1;
                straight += u32::from(off < 2);
            }
        }
        all >= 40 && 20 * straight < 11 * all
    }

    /// The pixels in `at`.
    pub(crate) fn pixels(&self, at: &RotatedRect) -> impl Iterator<Item = usize> + use<> {
        let (w, h) = (self.width, self.whose.len() / self.width);
        let corners = at.corners();
        let reach = |v: fn(&PointF) -> f32, most: usize| {
            let (a, b) = corners.iter().map(v).fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
            a.floor().clamp(0.0, most as f32) as usize..b.ceil().clamp(0.0, most as f32) as usize
        };
        let (columns, rows, at) = (reach(|p| p.x, w), reach(|p| p.y, h), *at);
        rows.flat_map(move |y| columns.clone().map(move |x| (x, y)))
            .filter(move |(x, y)| at.contains(PointF::from_yx(*y as f32 + 0.5, *x as f32 + 0.5)))
            .map(move |(x, y)| y * w + x)
    }
}

pub(crate) const NONE: u8 = u8::MAX;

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
/// Inks that touch in fewer places than this don't cross.
const TOUCHES: u32 = 40;

/// An ink: its colour, 0 for grey and black, whether it is the light print of that colour, how dark it is, and from what on it
/// is more than the edge of print.
#[derive(Clone, Copy, Debug)]
struct Ink {
    family: u8,
    light: bool,
    level: f32,
    firm: f32,
}

impl Ink {
    /// Whether nothing is seen of `under` where this ink lies too.
    fn hides(&self, under: &Ink) -> bool {
        match (self.family, under.family) {
            (0, _) => self.level > under.level,
            // Black is seen through any colour.
            (_, 0) if !under.light => false,
            _ => self.level > 0.8 * under.level,
        }
    }
}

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
        share_from_top(levels.map(|d| d[0].min(d[1]).min(d[2])), 0.02)
    };
    // How dark a colour is where it is lightest, against where it is darkest: of two inks one over the other, that leaves what is black.
    let shares: Vec<f32> = (0..hues.len())
        .map(|hue| {
            let own = core.iter().map(|i| (dark[*i as usize], around(&dark, *i, w))).filter(|(_, mean)| hue_of(*mean, &hues) == Some(hue));
            let ends = own.map(|(d, _)| (d[0].min(d[1]).min(d[2]), d[0].max(d[1]).max(d[2])));
            let share = |(least, most): (u8, u8)| (255.0 * f32::from(least) / f32::from(most.max(1))) as u8;
            share_from_top(ends.filter(|(least, _)| f32::from(*least) <= BLACK * depth).map(share), 0.25) / 255.0
        })
        .collect();
    // The colour of each pixel's ink and how much there is of it, and how much of it may be black under a colour.
    let mut under = vec![0.0f32; dark.len()];
    let mut much: Vec<(u8, u8)> = dark
        .iter()
        .zip(&most)
        .zip(&mut under)
        .map(|((d, most), under)| {
            let least = d[0].min(d[1]).min(d[2]);
            if *most <= faint {
                return (NONE, 0);
            }
            // Black stays black under any ink that is seen through.
            if f32::from(least) > BLACK * depth {
                return (0, least);
            }
            let Some(hue) = hue_of(d.map(f32::from), &hues) else { return (0, least.max(faint)) };
            let share = shares[hue].min(0.8);
            *under = (f32::from(least) - share * f32::from(*most)) / (1.0 - share);
            (hue as u8 + 1, *most)
        })
        .collect();
    if !hues.is_empty() {
        // Faint black amid a colour looks like the colour's edge.
        let coloured = |i: usize| much[i].0 != 0 && much[i].0 != NONE;
        for (i, under) in under.iter_mut().enumerate().filter(|(i, _)| much[*i].0 == 0) {
            let (x, y) = (i % w, i / w);
            let mut near = (y.saturating_sub(2)..(y + 3).min(h)).flat_map(|y| (x.saturating_sub(2)..(x + 3).min(w)).map(move |x| y * w + x));
            if near.any(coloured) {
                *under = f32::from(much[i].1);
            }
        }
        go_on(&mut much, &mut under, w, depth);
    }
    let pieces = Pieces::of(&most, w, faint);
    let mut inks: Vec<Ink> = Vec::new();
    // Of each colour, which ink its dark print is and its light print, and how dark the light print gets.
    let mut index = vec![([NONE; 2], 0u8); hues.len() + 1];
    for (family, index) in index.iter_mut().enumerate() {
        let split = split(&much, &core, &pieces, &most, w, family as u8);
        index.1 = split.cut;
        for (light, level) in [(false, split.level), (true, split.light)] {
            if let Some(level) = level.filter(|_| inks.len() < MOST) {
                index.0[usize::from(light)] = inks.len() as u8;
                let firm = if light || split.light.is_none() { 0.6 * level } else { f32::from(split.cut) };
                inks.push(Ink { family: family as u8, light, level, firm });
            }
        }
    }
    if inks.len() < 2 {
        return None;
    }
    let mut whose: Vec<u8> = much
        .iter()
        .map(|(family, much)| index.get(*family as usize).map_or(NONE, |(own, cut)| own[usize::from(*much <= *cut && own[1] != NONE)]))
        .collect();
    if index[0].0[0] != NONE {
        strokes_in_colour(&mut whose, &much, &inks, w, index[0].0[0]);
    }
    thin_strokes(&mut whose, &much, &inks, w);
    edges(&mut whose, &much, &inks, w);
    let touching = touching(&whose, &core, w, inks.len());
    if !tangled(&whose, &core, &pieces, inks.len()) {
        return None;
    }
    // The darkest first; each goes on the first sheet that has nothing it touches.
    let mut order: Vec<usize> = (0..inks.len()).filter(|own| touching[*own][*own] > 0).collect();
    order.sort_by(|a, b| {
        (inks[*a].light, inks[*a].family != 0).cmp(&(inks[*b].light, inks[*b].family != 0)).then(inks[*b].level.total_cmp(&inks[*a].level))
    });
    let mut sheets: Vec<Vec<usize>> = Vec::new();
    for own in order {
        // Light print that touches another all over is the same print, in a colour that isn't even.
        let one = |other: usize| inks[own].light && 10 * touching[own][other] > touching[own][own].min(touching[other][other]);
        let free = |other: &usize| inks[own].light == inks[*other].light && (touching[own][*other] < TOUCHES || one(*other));
        match sheets.iter_mut().find(|sheet| sheet.iter().all(free)) {
            Some(sheet) => sheet.push(own),
            None => sheets.push(vec![own]),
        }
    }
    let on_sheets = |sheets: &[Vec<usize>]| -> Vec<u8> {
        let sheet_of = |ink: u8| sheets.iter().position(|sheet| sheet.contains(&usize::from(ink))).map_or(NONE, |at| at as u8);
        let sheet_of: Vec<u8> = (0..=u8::MAX).map(sheet_of).collect();
        whose.iter().map(|ink| sheet_of[usize::from(*ink)]).collect()
    };
    let all = sheets.len();
    // What text is printed on, a panel or a picture, is no print that crosses it.
    let solid = solid(&on_sheets(&sheets), w, all);
    let sheets: Vec<Vec<usize>> = sheets.into_iter().zip(solid).filter(|(_, solid)| !solid).map(|(sheet, _)| sheet).collect();
    if sheets.len() < 2 || inks[sheets[0][0]].light {
        return None;
    }
    let light = sheets.iter().map(|sheet| sheet.iter().all(|i| inks[*i].light)).collect();
    let print = whose.iter().zip(&much).map(|(ink, (_, much))| (*ink, *much)).collect();
    Some(Layers { light, whose: on_sheets(&sheets), width: w, panels: sheets.len() < all, inks, sheets, print })
}

/// So much of the darkest black is black whatever else is there.
const BLACK: f32 = 0.55;

/// Let print that is surely black, for `depth` as black gets, go on where some is `under` a colour or amid it, as thin strokes do:
/// there is `much` ink of the colour and little of the black.
fn go_on(much: &mut [(u8, u8)], under: &mut [f32], w: usize, depth: f32) {
    let sure = |i: &usize| under[*i] > 0.4 * depth || much[*i].0 == 0 && f32::from(much[*i].1) > BLACK * depth;
    let mut from: Vec<usize> = (0..much.len()).filter(sure).collect();
    while let Some(i) = from.pop() {
        if under[i] > 0.25 * depth {
            much[i] = (0, much[i].1.max((0.75 * depth) as u8));
            under[i] = 0.0;
        }
        let (x, y) = (i % w, i / w);
        for y in y.saturating_sub(1)..(y + 2).min(much.len() / w) {
            from.extend((x.saturating_sub(1)..(x + 2).min(w)).map(|x| y * w + x).filter(|i| under[*i] > 0.25 * depth));
        }
    }
}

/// Black strokes across light print of a colour look like dark print of that colour where they are thin: a scan has its colours
/// blurred. Where there is little such ink, give the pieces of it that lie beside black to `black`.
fn strokes_in_colour(whose: &mut [u8], much: &[(u8, u8)], inks: &[Ink], w: usize, black: u8) {
    const REACH: usize = 3;
    let mut count = vec![0usize; inks.len()];
    for own in whose.iter() {
        if let Some(n) = count.get_mut(usize::from(*own)) {
            *n += 1;
        }
    }
    for own in (0..inks.len()).filter(|own| inks[*own].family != 0 && !inks[*own].light) {
        let light = (0..inks.len()).find(|light| inks[*light].family == inks[own].family && inks[*light].light);
        if light.is_none_or(|light| 4 * count[own] > count[light]) {
            continue;
        }
        // Piece by piece: other text may well be printed in the dark of that colour. Its faint edges are grey, which is no black.
        let solid: Vec<bool> = (0..whose.len()).map(|i| whose[i] == black && f32::from(much[i].1) >= inks[usize::from(black)].firm).collect();
        let pieces = Pieces::of(&whose.iter().map(|v| u8::from(usize::from(*v) == own)).collect::<Vec<_>>(), w, 0);
        let mut beside = vec![(0usize, 0usize); pieces.boxes.len()];
        for (i, piece) in pieces.of.iter().enumerate() {
            let Some((near, all)) = beside.get_mut(*piece as usize) else { continue };
            let x = i % w;
            let mut around = (i - x.min(REACH)..=i + REACH.min(w - 1 - x)).chain(i.checked_sub(REACH * w)).chain([i + REACH * w]);
            *near += usize::from(around.any(|k| solid.get(k) == Some(&true)));
            *all += 1;
        }
        for (own, piece) in whose.iter_mut().zip(&pieces.of) {
            if beside.get(*piece as usize).is_some_and(|(near, all)| 2 * near > *all) {
                *own = black;
            }
        }
    }
}

/// How much room a line needs around it to be seen as one, also from further away (pixels).
const ROOM: f32 = 64.0;

/// The level box from left and top to right and bottom, with [`ROOM`] around it.
pub(crate) fn level_box([left, top, right, bottom]: [f32; 4]) -> RotatedRect {
    let centre = PointF::from_yx(0.5 * (top + bottom), 0.5 * (left + right));
    RotatedRect::new(centre, Vec2::from_yx(-1.0, 0.0), right - left + 2.0 * ROOM, bottom - top + 2.0 * ROOM)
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
            colour[c] = (0..256)
                .rev()
                .find(|v| {
                    above += counts[*v];
                    above * 10 > all
                })
                .unwrap_or(255) as u8;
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
    let level = share_from_top(core.iter().filter(own).map(|i| ink[*i as usize].1), 0.02);
    let limit = (LIGHTER * level) as u8;
    let mut darkest = vec![0u8; pieces.boxes.len()];
    let mut foreign = vec![0i32; pieces.boxes.len()];
    let mut size = vec![0u32; pieces.boxes.len()];
    for i in core {
        let piece = pieces.of[*i as usize] as usize;
        let (whose, much) = ink[*i as usize];
        darkest[piece] = darkest[piece].max(much);
        foreign[piece] += if whose == family { -1 } else { 9 };
        size[piece] += 1;
    }
    let letter = |piece: usize| {
        let b = pieces.boxes[piece];
        (b[2] - b[0]).min(b[3] - b[1]) >= 6 && size[piece] >= 40 && foreign[piece] < 0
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
    let print = core.iter().filter(own).filter(|i| ink[**i as usize].1 > cut).count();
    // A few dark places aren't print of their own.
    if (print as f32) < (LEAST * core.len() as f32).max(120.0) {
        return Split { level: Some(light), light: None, cut: 0 };
    }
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

/// Give the thin level strokes of dark print, which are as light as light print, back to it: straight ones that start or end at a
/// thick stroke. A slanted watermark has few that are level.
fn thin_strokes(whose: &mut [u8], much: &[(u8, u8)], inks: &[Ink], w: usize) {
    /// How far off a thin stroke has faded away, and how long it is.
    const THIN: usize = 4;
    const LONG: std::ops::RangeInclusive<usize> = 5..=64;
    let light = |i: usize| inks.get(whose[i] as usize).is_some_and(|ink| ink.light && ink.family == 0);
    let dark = |i: usize| inks.get(whose[i] as usize).filter(|ink| !ink.light).map(|_| whose[i]);
    let ridge = |i: usize| {
        let own = much[i].1;
        let fades = |up: bool| {
            let beside = |k: usize| if up { i.checked_sub(k * w) } else { Some(i + k * w) }.and_then(|k| much.get(k)).map_or(0, |v| v.1);
            beside(1) <= own && (1..=THIN).any(|k| beside(k) < own / 2)
        };
        fades(true) && fades(false)
    };
    let mut found: Vec<(usize, usize, u8)> = Vec::new();
    for start in (0..whose.len()).step_by(w) {
        let mut x = 0;
        while x < w {
            if !(light(start + x) && ridge(start + x)) {
                x += 1;
                continue;
            }
            let from = x;
            while x < w && light(start + x) && ridge(start + x) {
                x += 1;
            }
            let at = |range: std::ops::Range<usize>| range.filter_map(|x| dark(start + x)).next();
            let ends = [at(from.saturating_sub(3)..from), at(x..(x + 3).min(w))];
            let least = if ends.iter().all(Option::is_some) { *LONG.start() } else { 2 * LONG.start() - 2 };
            if let Some(own) = ends[0].or(ends[1]).filter(|_| (least..=*LONG.end()).contains(&(x - from))) {
                found.push((start + from, start + x, own));
            }
        }
    }
    for (from, to, own) in found {
        for i in (from..to).flat_map(|i| [i.checked_sub(w), Some(i), Some(i + w)]).flatten() {
            if inks.get(whose.get(i).copied().unwrap_or(NONE) as usize).is_some_and(|ink| ink.light) {
                whose[i] = own;
            }
        }
    }
}

/// Give the ink where print fades out to the print it is the edge of: dark print beside it, or else any.
fn edges(whose: &mut [u8], much: &[(u8, u8)], inks: &[Ink], w: usize) {
    let firm = |i: usize| inks.get(whose[i] as usize).filter(|ink| f32::from(much[i].1) >= ink.firm);
    let near = |light: bool| {
        let mut near: Vec<u8> = (0..whose.len()).map(|i| if firm(i).is_some_and(|ink| light || !ink.light) { whose[i] } else { NONE }).collect();
        spread(&mut near, w, EDGE, inks);
        near
    };
    let (dark, any) = (near(false), near(true));
    // Light print goes on up to the dark print that crosses it: what is as light, and beside more of it, is no edge.
    let mut open: Vec<u8> = (0..whose.len()).map(|i| if dark[i] == NONE && firm(i).is_some_and(|ink| ink.light) { whose[i] } else { NONE }).collect();
    // Of a piece large enough to be a part of a letter: thin strokes of the dark print are as light.
    let pieces = Pieces::of(&open.iter().map(|v| u8::from(*v != NONE)).collect::<Vec<_>>(), w, 0);
    let mut sizes = vec![0u32; pieces.boxes.len()];
    for piece in &pieces.of {
        if let Some(n) = sizes.get_mut(*piece as usize) {
            *n += 1;
        }
    }
    for (own, piece) in open.iter_mut().zip(&pieces.of) {
        if sizes.get(*piece as usize).is_none_or(|n| *n < 80) {
            *own = NONE;
        }
    }
    spread(&mut open, w, EDGE + 1, inks);
    let mut own: Vec<u8> = (0..whose.len())
        .map(|i| match (whose[i], firm(i)) {
            (NONE, _) => NONE,
            (own, Some(ink)) if !ink.light || dark[i] == NONE || open[i] == own => own,
            (own, None) if dark[i] == NONE => {
                if any[i] == NONE {
                    own
                } else {
                    any[i]
                }
            }
            _ => dark[i],
        })
        .collect();
    // Beside grey print, what is no darker than that is a bit of it between the letters.
    for (grey, _) in inks.iter().enumerate().filter(|(_, ink)| ink.light && ink.family == 0) {
        let is_grey = |i: usize| usize::from(own[i]) == grey && f32::from(much[i].1) >= inks[grey].firm;
        let usual = share_from_top((0..own.len()).filter(|i| is_grey(*i)).map(|i| much[i].1), 0.5);
        let mut near: Vec<u8> = (0..own.len()).map(|i| if is_grey(i) { grey as u8 } else { NONE }).collect();
        spread(&mut near, w, EDGE + 1, inks);
        let bit = |i: usize| near[i] != NONE && much[i].0 == 0 && f32::from(much[i].1) <= 1.1 * usual;
        let bits: Vec<usize> = (0..own.len()).filter(|i| inks.get(usize::from(own[*i])).is_some_and(|ink| !ink.light) && bit(*i)).collect();
        bits.into_iter().for_each(|i| own[i] = grey as u8);
    }
    whose.copy_from_slice(&own);
}

/// Let each ink in `near` reach `by` pixels further, along the rows and then down the columns; the darkest goes first.
fn spread(near: &mut [u8], w: usize, by: usize, inks: &[Ink]) {
    let mut from = vec![NONE; w];
    for row in near.chunks_exact_mut(w) {
        from.copy_from_slice(row);
        for (x, own) in row.iter_mut().enumerate().filter(|(_, own)| **own == NONE) {
            *own = darkest(from[x.saturating_sub(by)..(x + by + 1).min(w)].iter().copied(), inks);
        }
    }
    let from = near.to_vec();
    for (i, own) in near.iter_mut().enumerate().filter(|(_, own)| **own == NONE) {
        let beside = (1..=by).flat_map(|k| [i.checked_sub(k * w), Some(i + k * w)]).flatten();
        *own = darkest(beside.filter_map(|k| from.get(k)).copied(), inks);
    }
}

/// The darkest of `some`.
fn darkest(some: impl Iterator<Item = u8>, inks: &[Ink]) -> u8 {
    let level = |v: u8| inks.get(v as usize).map_or(-1.0, |ink| ink.level);
    some.fold(NONE, |best, v| if v != NONE && level(v) > level(best) { v } else { best })
}

/// Whether each of `sheets` is mostly areas and not strokes: as wide as many letters, and higher than a stroke is thick.
fn solid(sheet: &[u8], w: usize, sheets: usize) -> Vec<bool> {
    let least = w.min(sheet.len() / w);
    let (wide, high) = (least / 7, least / 45);
    // How far up the same ink goes from each place of the row before.
    let mut up = vec![0usize; w];
    let (mut all, mut areas) = (vec![0usize; sheets], vec![0usize; sheets]);
    let mut above: Vec<u8> = vec![NONE; w];
    for row in sheet.chunks_exact(w) {
        for ((up, above), own) in up.iter_mut().zip(&above).zip(row) {
            *up = if own == above { *up + 1 } else { 1 };
        }
        let mut from = 0;
        for run in row.chunk_by(|a, b| a == b) {
            let own = run[0] as usize;
            if own < sheets {
                all[own] += run.len();
                areas[own] += if run.len() > wide { up[from..from + run.len()].iter().filter(|up| **up > high).count() } else { 0 };
            }
            from += run.len();
        }
        above.copy_from_slice(row);
    }
    all.iter().zip(&areas).map(|(all, areas)| 5 * areas > 2 * all).collect()
}

/// In how many places the middle of one ink's print is beside another's; beside itself, how many places it has.
fn touching(whose: &[u8], core: &[u32], w: usize, inks: usize) -> Vec<Vec<u32>> {
    const REACH: usize = 4;
    let mut out = vec![vec![0; inks]; inks];
    for i in core.iter().map(|i| *i as usize) {
        let own = whose[i] as usize;
        if own < inks {
            out[own][own] += 1;
        }
        let beside = [i.checked_sub(REACH), Some(i + REACH), i.checked_sub(REACH * w), Some(i + REACH * w)];
        for other in beside.into_iter().flatten().filter_map(|k| whose.get(k)).map(|v| *v as usize).filter(|v| *v != own) {
            if own < inks && other < inks {
                out[own][other] += 1;
                out[other][own] += 1;
            }
        }
    }
    out
}

/// Whether the print of different inks hangs together.
fn tangled(whose: &[u8], core: &[u32], pieces: &Pieces, inks: usize) -> bool {
    let mut counts = vec![[0u32; MOST]; pieces.boxes.len()];
    for i in core {
        if let Some(n) = counts[pieces.of[*i as usize] as usize].get_mut(whose[*i as usize] as usize) {
            *n += 1;
        }
    }
    let both = |counts: &[u32; MOST]| {
        let (all, most) = counts[..inks].iter().fold((0, 0), |(all, most), n| (all + n, most.max(*n)));
        (all - most).min(200)
    };
    counts.iter().map(both).sum::<u32>() >= 60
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_page::Page;

    const BLACK: [u8; 3] = [20, 20, 24];

    fn text() -> Page {
        let mut page = Page::new(700, 300);
        for y in [80.0, 150.0, 220.0] {
            page.set("Rows of plain text", [60.0, y], 0.0, 40.0, BLACK, 1.0);
        }
        page
    }

    /// The ink of `image` in the box from the first corner to the second, on average (0–255).
    fn ink(image: &OcrImage, [x0, y0]: [i64; 2], [x1, y1]: [i64; 2]) -> f64 {
        let all = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).map(|(x, y)| 255.0 - f64::from(image.gray(x, y).unwrap()));
        all.sum::<f64>() / ((x1 - x0) * (y1 - y0)) as f64
    }

    /// The text without the bar across it, and the bar without the text, whole where that hid it; the bar grey or in colour.
    #[test]
    fn each_ink_has_a_sheet_of_its_own() {
        for (colour, light) in [([150, 150, 154], true), ([220, 60, 60], false)] {
            let mut page = text();
            page.set("—————", [120.0, 280.0], -30.0, 120.0, colour, 1.0);
            let inks = layers(&page.image()).unwrap_or_else(|| panic!("{colour:?}: no layers"));
            assert_eq!(inks.light, [false, light], "{colour:?}");
            let alone = text().image();
            let [rows, bar] = [0, 1].map(|own| inks.image(own).unwrap());
            assert!(inks.leans(1) && !inks.leans(0), "{colour:?}");
            let (own, wanted) = (ink(&rows, [60, 40], [420, 230]), ink(&alone, [60, 40], [420, 230]));
            // The faintest edges are left out, and what is as light as the bar.
            assert!((own - wanted).abs() < if light { 0.25 } else { 0.12 } * wanted, "{colour:?}: the text's ink {own:.1}, alone {wanted:.1}");
            // To the right of the rows there is only the bar.
            assert!(ink(&rows, [480, 0], [690, 40]) < 1.0 && ink(&bar, [60, 40], [110, 120]) < 1.0, "{colour:?}");
            assert!(ink(&bar, [60, 0], [690, 300]) > 5.0, "{colour:?}");
        }
    }

    /// A row in dark red stays whole beside black ones that a watermark in light red crosses.
    #[test]
    fn a_row_in_the_dark_of_a_watermarks_colour_stays_whole() {
        let page = |rows: bool| {
            let mut page = Page::new(700, 300);
            for (y, ink) in [(80.0, BLACK), (150.0, [150, 40, 50]), (220.0, BLACK)] {
                if rows || ink != BLACK {
                    page.set("Rows of plain text", [60.0, y], 0.0, 40.0, ink, 1.0);
                }
            }
            if rows {
                page.set("————", [100.0, 290.0], -30.0, 110.0, [255, 182, 182], 1.0);
            }
            with_blurred_colours(&page.image(), 2)
        };
        let inks = layers(&page(true)).unwrap();
        let row = |image: &OcrImage| ink(image, [60, 118], [150, 162]);
        let wanted = row(&page(false)) * 255.0 / 200.0;
        let most = (0..inks.light.len()).map(|own| row(&inks.image(own).unwrap())).fold(0.0, f64::max);
        assert!(most > 0.8 * wanted, "{most:.1} of {wanted:.1}");
    }

    /// `page` as a scan has it: its colours in squares of `side` pixels, how dark it is in each pixel.
    fn with_blurred_colours(page: &OcrImage, side: usize) -> OcrImage {
        let (w, h) = (page.width() as usize, page.height() as usize);
        let at = |x: usize, y: usize| [0, 1, 2].map(|c| f32::from(page.rgba()[4 * (y * w + x) + c]));
        let grey = |p: [f32; 3]| 0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2];
        let mut out = vec![255u8; 4 * w * h];
        for (x0, y0) in (0..h).step_by(side).flat_map(|y| (0..w).step_by(side).map(move |x| (x, y))) {
            let places: Vec<(usize, usize)> = (y0..(y0 + side).min(h)).flat_map(|y| (x0..(x0 + side).min(w)).map(move |x| (x, y))).collect();
            let mean = [0, 1, 2].map(|c| places.iter().map(|(x, y)| at(*x, *y)[c] - grey(at(*x, *y))).sum::<f32>() / places.len() as f32);
            for (x, y) in places {
                (0..3).for_each(|c| out[4 * (y * w + x) + c] = (grey(at(x, y)) + mean[c]).clamp(0.0, 255.0) as u8);
            }
        }
        OcrImage::new(w as u32, h as u32, out).unwrap()
    }

    /// Thin black strokes that light print of a colour crosses are the text's, though the scan has blurred the colour into them.
    #[test]
    fn thin_black_strokes_amid_a_colour_stay_with_the_text() {
        let text = || {
            let mut page = Page::new(700, 360);
            (0..7).for_each(|row| _ = page.set("ooo eee ooo eee ooo eee ooo", [60.0, 60.0 + 40.0 * f64::from(row)], 0.0, 26.0, BLACK, 1.0));
            page
        };
        for colour in [[255, 176, 176], [178, 188, 255]] {
            for side in [1, 4] {
                let mut page = text();
                (0..3).for_each(|k| _ = page.set("————", [60.0 + 90.0 * f64::from(k), 330.0], -35.0, 130.0, colour, 1.0));
                let inks = layers(&with_blurred_colours(&page.image(), side)).unwrap_or_else(|| panic!("{colour:?}, {side}: no layers"));
                assert_eq!(inks.light.len(), 2, "{colour:?}, {side}");
                let around = ([50, 30], [440, 320]);
                let (own, wanted) = (ink(&inks.image(0).unwrap(), around.0, around.1), ink(&text().image(), around.0, around.1));
                assert!((own - wanted).abs() < 0.2 * wanted, "{colour:?}, {side}: the text's ink {own:.1}, alone {wanted:.1}");
            }
        }
    }

    #[test]
    fn one_ink_or_a_panel_under_the_text_is_no_layers() {
        assert!(layers(&text().image()).is_none(), "one ink");
        let mut page = Page::new(700, 300);
        page.set("—————", [-60.0, 470.0], 0.0, 900.0, [190, 200, 240], 1.0);
        page.set("Rows of plain text", [60.0, 150.0], 0.0, 40.0, BLACK, 1.0);
        assert!(layers(&page.image()).is_none(), "on a panel");
        assert!(layers(&OcrImage::new(300, 200, vec![255; 300 * 200 * 4]).unwrap()).is_none(), "nothing");
    }

    #[test]
    fn ink_that_hangs_together_is_one_piece() {
        let n = 0u8;
        let page = [n, 9, 9, n, n, 9, n, n, n, 9, 9, 9, 9, n, n, 9, n, n, n, n];
        let pieces = Pieces::of(&page, 5, 5);
        assert_eq!(pieces.boxes.len(), 2, "{:?}", pieces.boxes);
        assert!([2, 5, 10, 12, 15].iter().all(|i| pieces.of[*i] == pieces.of[1]) && pieces.of[9] != pieces.of[1]);
    }
}
