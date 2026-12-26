//! The pixels around a line of scanned text: which are the paper, which the line's own ink, and
//! what the paper looks like where that ink is.

/// A grid of ink amounts: 0 is paper, about 1 is solid ink.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Field {
    pub w: usize,
    pub h: usize,
    pub v: Vec<f32>,
}

impl Field {
    pub fn new(w: usize, h: usize) -> Self {
        Self { w, h, v: vec![0.0; w.saturating_mul(h)] }
    }

    pub fn at(&self, x: i64, y: i64) -> f32 {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else { return 0.0 };
        if x < self.w && y < self.h { self.v.get(y * self.w + x).copied().unwrap_or(0.0) } else { 0.0 }
    }

    pub fn add(&mut self, x: i64, y: i64, value: f32) {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else { return };
        if x < self.w
            && let Some(v) = self.v.get_mut(y * self.w + x)
        {
            *v += value;
        }
    }

    /// The field averaged over blocks of `n` × `n` pixels.
    pub fn shrunk(&self, n: usize) -> Field {
        if n <= 1 {
            return self.clone();
        }
        let mut out = Field::new(self.w.div_ceil(n), self.h.div_ceil(n));
        let share = 1.0 / (n * n) as f32;
        for (y, row) in self.v.chunks(self.w.max(1)).enumerate() {
            for (x, v) in row.iter().enumerate() {
                out.add((x / n) as i64, (y / n) as i64, v * share);
            }
        }
        out
    }

    /// The field blurred by a Gaussian of standard deviations `sigma` pixels, across and down.
    pub fn blurred(self, sigma: Blur) -> Field {
        if self.v.is_empty() {
            return self;
        }
        self.blurred_across(sigma[0] as f32).blurred_down(sigma[1] as f32)
    }

    fn blurred_across(self, sigma: f32) -> Field {
        let Some(kernel) = kernel(sigma) else { return self };
        let (w, h) = (self.w, self.h);
        let mut across = Field::new(w, h);
        let r = kernel.len() / 2;
        for (from, to) in self.v.chunks(w).zip(across.v.chunks_mut(w)) {
            for (x, v) in from.iter().enumerate().filter(|(_, v)| **v != 0.0) {
                // Column x + i - r for kernel entry i, inside the row.
                let first = r.saturating_sub(x);
                let start = (x + first).saturating_sub(r);
                for (t, k) in to.iter_mut().skip(start).zip(kernel.iter().skip(first)) {
                    *t += v * k;
                }
            }
        }
        across
    }

    fn blurred_down(self, sigma: f32) -> Field {
        let Some(kernel) = kernel(sigma) else { return self };
        let (w, h) = (self.w, self.h);
        let mut out = Field::new(w, h);
        let r = kernel.len() / 2;
        for (y, row) in out.v.chunks_mut(w).enumerate() {
            for (i, k) in kernel.iter().enumerate() {
                let Some(from) = (y + i).checked_sub(r).filter(|from| *from < h) else { continue };
                for (t, v) in row.iter_mut().zip(self.v.iter().skip(from * w)) {
                    *t += v * k;
                }
            }
        }
        out
    }
}

/// How far ink is blurred across and down, as a Gaussian's standard deviations (pixels). Text drawn
/// for a screen is soft across only, and a scanner's carriage blurs along its way.
pub(super) type Blur = [f64; 2];

/// The weights of a Gaussian from the first pixel it reaches to the last. `None` for no blur.
fn kernel(sigma: f32) -> Option<Vec<f32>> {
    if sigma.is_nan() || sigma < 0.05 {
        return None;
    }
    let reach = (3.0 * sigma).ceil().clamp(1.0, 64.0) as i64;
    let mut kernel: Vec<f32> = (-reach..=reach).map(|i| (-0.5 * (i as f32 / sigma).powi(2)).exp()).collect();
    let sum: f32 = kernel.iter().sum();
    kernel.iter_mut().for_each(|k| *k /= sum);
    Some(kernel)
}

/// A picture of part of a page, as RGB from 0 to 1.
#[derive(Clone, Debug, Default)]
pub(super) struct Picture {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[f32; 3]>,
}

/// A box in pixels: left, top, right, bottom.
pub(super) type Box4 = [f32; 4];

/// A line's ink, taken off the paper.
#[derive(Clone, Debug)]
pub(super) struct Lifted {
    /// What the ink takes from the paper at each pixel (paper less page), zero where the ink
    /// isn't the line's.
    pub taken: Vec<[f32; 3]>,
    /// Which pixels are the line's.
    pub own: Vec<bool>,
    /// The paper under the line's ink, and the page as it is everywhere else.
    pub clean: Vec<[f32; 3]>,
    /// The line's ink, as an amount.
    pub ink: Field,
    /// Where other ink lies over the line, so that its own is a guess. Empty when none does.
    pub hidden: Vec<bool>,
}

/// How much darker (or lighter) than the paper the ink has to be, at least; and that of a line known to be one, such as one
/// whose text layer says which way it runs.
pub(super) const MIN_CONTRAST: f32 = 0.12;
pub(super) const FAINT_CONTRAST: f32 = 0.05;

pub(super) fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(super) fn length(a: [f32; 3]) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

pub(super) fn percentile(mut values: Vec<f32>, p: f32) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let i = ((values.len() - 1) as f32 * p) as usize;
    *values.select_nth_unstable_by(i, f32::total_cmp).1
}

/// The paper as a colour that changes evenly across the picture: `[c, x, y]` for each channel.
pub(super) struct Paper {
    plane: [[f64; 3]; 3],
    /// How far paper pixels are from the plane, usually.
    pub noise: f32,
}

impl Paper {
    pub fn at(&self, x: usize, y: usize) -> [f32; 3] {
        self.plane.map(|p| (p[0] + p[1] * x as f64 + p[2] * y as f64) as f32)
    }

    /// The paper of `area` of `picture`: most of what is around a line of text.
    pub fn of(picture: &Picture, area: [usize; 4]) -> Option<Paper> {
        let [x0, y0, x1, y1] = area;
        let step = (((x1 - x0) * (y1 - y0)) as f32 / 20_000.0).sqrt().ceil().max(1.0) as usize;
        let samples: Vec<Sample> = (y0..y1)
            .step_by(step)
            .flat_map(|y| (x0..x1).step_by(step).map(move |x| (x, y)))
            .filter_map(|(x, y)| Some((x, y, *picture.px.get(y * picture.w + x)?)))
            .collect();
        if samples.len() < 32 {
            return None;
        }
        // Lines of text leave most pixels paper; the median by channel is on it.
        let median = [0, 1, 2].map(|c: usize| percentile(samples.iter().map(|s| s.2.get(c).copied().unwrap_or(0.0)).collect(), 0.5));
        let mut paper = Paper { plane: median.map(|m| [f64::from(m), 0.0, 0.0]), noise: 0.0 };
        for round in 0..4 {
            let away: Vec<f32> = samples.iter().map(|(x, y, c)| length(sub(*c, paper.at(*x, *y)))).collect();
            let near = percentile(away.clone(), 0.4);
            paper.noise = near;
            if round == 3 {
                break;
            }
            let within = (near * 3.0).max(0.02);
            let kept: Vec<_> = samples.iter().zip(&away).filter(|(_, d)| **d <= within).map(|(s, _)| *s).collect();
            if let Some(plane) = fit_plane(&kept) {
                paper.plane = plane;
            }
        }
        Some(paper)
    }
}

/// A pixel: its column, row and colour.
type Sample = (usize, usize, [f32; 3]);

/// The least-squares plane through each channel of `samples`.
fn fit_plane(samples: &[Sample]) -> Option<[[f64; 3]; 3]> {
    let n = samples.len() as f64;
    if n < 16.0 {
        return None;
    }
    let mean = |f: &dyn Fn(&Sample) -> f64| samples.iter().map(f).sum::<f64>() / n;
    let (mx, my) = (mean(&|s| s.0 as f64), mean(&|s| s.1 as f64));
    let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
    for (x, y, _) in samples {
        let (dx, dy) = (*x as f64 - mx, *y as f64 - my);
        xx += dx * dx;
        xy += dx * dy;
        yy += dy * dy;
    }
    let det = xx * yy - xy * xy;
    let mut out = [[0.0; 3]; 3];
    for (channel, plane) in out.iter_mut().enumerate() {
        let value = |s: &Sample| f64::from(s.2.get(channel).copied().unwrap_or(0.0));
        let m = mean(&value);
        let (mut xv, mut yv) = (0.0, 0.0);
        for s in samples {
            xv += (s.0 as f64 - mx) * (value(s) - m);
            yv += (s.1 as f64 - my) * (value(s) - m);
        }
        let (a, b) = if det > 1e-6 * (xx * yy).max(1.0) { ((xv * yy - yv * xy) / det, (yv * xx - xv * xy) / det) } else { (0.0, 0.0) };
        *plane = [m - a * mx - b * my, a, b];
    }
    Some(out)
}

/// `line`, clamped to the picture and grown by `x` and `y`, as whole pixels.
pub(super) fn grown(line: Box4, x: f32, y: f32, w: usize, h: usize) -> [usize; 4] {
    let to = |v: f32, max: usize| v.clamp(0.0, max as f32) as usize;
    [to((line[0] - x).floor(), w), to((line[1] - y).floor(), h), to((line[2] + x).ceil(), w), to((line[3] + y).ceil(), h)]
}

/// Strong ink that hangs together: a letter, the dot of an i, a rule.
struct Part {
    /// The rows it starts and ends at.
    top: f32,
    bottom: f32,
    /// The columns it starts and ends at.
    left: f32,
    right: f32,
    pixels: Vec<usize>,
}

/// Which pixels a line's ink owns: 1 for the line's, 2 for other ink, 0 for paper. `strength` is
/// how far each pixel is from the paper; from `strong` on it is surely ink, down to `faint` it is
/// the edge of some. Strokes are told apart by their strong parts, since the faint edges of close
/// lines run into each other.
fn ownership(strength: &[f32], (faint, strong): (f32, f32), line: Box4, (w, h): (usize, usize)) -> Vec<u8> {
    let height = line[3] - line[1];
    let across = |i: usize| {
        let x = (i % w) as f32 + 0.5;
        x >= line[0] - 0.4 * height && x <= line[2] + 0.4 * height
    };
    let core = |i: usize| strength.get(i).is_some_and(|v| *v >= strong);
    let mut owner = vec![0u8; strength.len()];
    let mut seen = vec![false; strength.len()];
    let mut parts: Vec<Part> = Vec::new();
    for start in 0..strength.len() {
        if !core(start) || seen[start] {
            continue;
        }
        let mut part = vec![start];
        seen[start] = true;
        let mut next = 0;
        while let Some(&i) = part.get(next) {
            next += 1;
            let (x, y) = (i % w, i / w);
            for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let n = ny * w + nx;
                    if !seen[n] && core(n) {
                        seen[n] = true;
                        part.push(n);
                    }
                }
            }
        }
        let (first, last) = part.iter().map(|i| i / w).fold((h, 0), |(a, z), y| (a.min(y), z.max(y)));
        let (left, right) = part.iter().map(|i| i % w).fold((w, 0), |(a, z), x| (a.min(x), z.max(x)));
        parts.push(Part { top: first as f32, bottom: (last + 1) as f32, left: left as f32, right: (right + 1) as f32, pixels: part });
    }
    // OCR boxes reach into the lines above and below, so the box only says roughly where the line's
    // middle is. Near it, the row the most letters stand in is the line's: a tail hanging down from
    // the line above reaches in too, but on its own. Those letters say how high the line really is.
    let whole = |part: &Part| part.bottom - part.top <= 1.1 * height;
    let letters: Vec<&Part> =
        parts.iter().filter(|part| whole(part) && 2 * part.pixels.iter().filter(|i| across(**i)).count() >= part.pixels.len()).collect();
    let (middle, reach) = (0.5 * (line[1] + line[3]), 0.2 * height);
    let standing = |y: f32| letters.iter().filter(move |part| part.top <= y && y < part.bottom);
    let row = ((middle - reach).max(0.0) as usize..=(middle + reach).max(0.0) as usize)
        .map(|y| y as f32 + 0.5)
        .map(|y| (y, standing(y).count() as f32 * (1.0 - ((y - middle) / reach).powi(2)).max(0.0)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(middle, |(y, _)| y);
    let band = standing(row).map(|part| [part.top, part.bottom]).reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])]);
    let [top, bottom] = band.unwrap_or([line[1], line[3]]);
    let slack = 0.04 * (bottom - top);
    let inside = |i: usize| across(i) && ((top - slack)..=(bottom + slack)).contains(&((i / w) as f32 + 0.5));
    // The dot of an i or an accent may be higher than anything that stands on the line.
    let dot = |part: &Part| {
        let near = |letter: &&&Part| {
            let gap = letter.top - part.bottom;
            (0.0..=0.3 * (bottom - top)).contains(&gap) && letter.left < part.right && part.left < letter.right
        };
        // A rule over the line is as low, but wide.
        let small = (part.bottom - part.top).max(0.6 * (part.right - part.left)) <= 0.35 * (bottom - top);
        small && standing(row).any(|letter| near(&letter))
    };
    // A comma hangs from the line. In one of digits, or of capitals, nothing else reaches as low.
    let tail = |part: &Part| {
        let high = bottom - top;
        let small = (part.bottom - part.top).max(0.6 * (part.right - part.left)) <= 0.5 * high;
        let hangs = part.top >= row && part.top < bottom - 0.05 * high && part.bottom <= bottom + 0.35 * high;
        small && hangs && 2 * part.pixels.iter().filter(|i| across(**i)).count() >= part.pixels.len()
    };
    // The rule between two cells runs on above and below the line, where no letter of it does.
    let beyond = 0.3 * (bottom - top);
    let run = (top - beyond).max(0.0) as usize..((bottom + beyond).ceil() as usize).min(h);
    let ruled: Vec<bool> = (0..w)
        .map(|x| {
            let inked = |y: usize| (x.saturating_sub(1)..=(x + 1).min(w - 1)).any(|x| core(y * w + x));
            !run.is_empty() && run.clone().all(inked)
        })
        .collect();
    for part in &parts {
        let held = part.pixels.iter().filter(|i| inside(**i)).count() as f32 / part.pixels.len() as f32;
        // Letters of two lines that touch, or a rule through the line, are the line's where the
        // line is; anything smaller is all the line's or none of it.
        for i in &part.pixels {
            let ours = if whole(part) { held >= 0.8 || dot(part) || tail(part) } else { inside(*i) && !ruled[i % w] };
            owner[*i] = if ours { 1 } else { 2 };
        }
    }
    // The faint edges go with the nearest strong ink, and so does the paper right beside them,
    // where the last of the blur is.
    let mut edge: Vec<usize> = (0..owner.len()).filter(|i| owner[*i] != 0).collect();
    let mut spread = |edge: &[usize], least: f32| {
        let mut next = Vec::new();
        for &i in edge {
            let (x, y) = (i % w, i / w);
            let near = [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)];
            for n in near.into_iter().flatten() {
                if owner[n] == 0 && strength[n] > least {
                    owner[n] = owner[i];
                    next.push(n);
                }
            }
        }
        next
    };
    let reach = (0.12 * height).round().clamp(2.0, 8.0) as usize;
    let mut rim = edge.clone();
    for _ in 0..reach {
        edge = spread(&edge, faint);
        rim.extend(&edge);
    }
    for _ in 0..2 {
        rim = spread(&rim, -1.0);
    }
    // Faint marks on their own (a hairline, a speck) are somebody else's.
    owner.iter_mut().zip(strength).filter(|(o, v)| **o == 0 && **v > faint).for_each(|(o, _)| *o = 2);
    owner
}

/// Take the ink of the line in `line` off `picture`. `None` when the line has no clear ink on a
/// clear paper: it has to take at least `least` from it.
pub(super) fn lift(picture: &Picture, line: Box4, least: f32) -> Option<Lifted> {
    let (w, h) = (picture.w, picture.h);
    let height = line[3] - line[1];
    if w == 0 || h == 0 || picture.px.len() != w * h || height < 4.0 || line[2] <= line[0] {
        return None;
    }
    let around = grown(line, height, 0.8 * height, w, h);
    let paper = Paper::of(picture, around)?;
    let away: Vec<[f32; 3]> = picture.px.iter().enumerate().map(|(i, c)| sub(paper.at(i % w, i / w), *c)).collect();
    let [lx0, ly0, lx1, ly1] = grown(line, 0.0, 0.0, w, h);
    let mut strongest: Vec<[f32; 3]> = (ly0..ly1).flat_map(|y| (lx0..lx1).map(move |x| y * w + x)).filter_map(|i| away.get(i).copied()).collect();
    let contrast = percentile(strongest.iter().map(|c| length(*c)).collect(), 0.97);
    if contrast < least || contrast < 5.0 * paper.noise {
        return None;
    }
    strongest.retain(|c| length(*c) >= 0.8 * contrast);
    let sum = strongest.iter().fold([0.0f32; 3], |s, c| [s[0] + c[0], s[1] + c[1], s[2] + c[2]]);
    let toward = length(sum).max(1e-6);
    let toward = sum.map(|v| v / toward);
    let faint = (0.12 * contrast).max(3.0 * paper.noise);
    // Only near the line: the rest of a wide picture is somebody else's.
    let near = grown(line, 3.0 * height, 1.6 * height, w, h);
    let within = |i: usize| (near[0]..near[2]).contains(&(i % w)) && (near[1]..near[3]).contains(&(i / w));
    let strength: Vec<f32> = away.iter().enumerate().map(|(i, c)| if within(i) { length(*c) } else { 0.0 }).collect();
    let owner = ownership(&strength, (faint, (0.4 * contrast).max(faint)), line, (w, h));
    let mut ink = Field::new(w, h);
    let mut taken = vec![[0.0; 3]; w * h];
    let under = paper_under(picture, &paper, &owner, near, height);
    let mut clean = picture.px.clone();
    for i in (0..owner.len()).filter(|i| owner[*i] == 1) {
        let paper = under[i];
        let gone = sub(paper, picture.px[i]);
        taken[i] = gone;
        clean[i] = paper;
        ink.v[i] = ((gone[0] * toward[0] + gone[1] * toward[1] + gone[2] * toward[2]) / contrast).max(0.0);
    }
    let around = (near[1]..near[3]).flat_map(|y| (near[0]..near[2]).map(move |x| y * w + x)).filter(|i| owner[*i] == 0);
    grain(&mut clean, around.map(|i| sub(picture.px[i], under[i])), (0..owner.len()).filter(|i| owner[*i] == 1));
    Some(Lifted { taken, own: owner.iter().map(|o| *o == 1).collect(), clean, ink, hidden: Vec::new() })
}

/// What is known of a line's ink and what lies around it, where other ink crosses the line.
pub(super) struct Crossed<'a> {
    /// What the line's ink takes from bare paper.
    pub taken: &'a [[f32; 3]],
    /// The page without the line's ink, where nothing lies over that.
    pub under: &'a [[f32; 3]],
    /// Where something does, and the page without the line's ink there: at a pixel, when that takes so much from the paper.
    pub hidden: Vec<bool>,
    pub without: &'a dyn Fn(usize, [f32; 3]) -> [f32; 3],
    /// How far bare paper is off from what it is around it.
    pub bare: Vec<[f32; 3]>,
    /// The least that is ink.
    pub faint: f32,
    /// Which pixels are the line's for sure.
    pub sure: Option<Vec<bool>>,
    /// Which go with the strokes they are beside, however little ink is on them.
    pub soft: Option<&'a [bool]>,
}

/// How far beside a stroke what goes with it may be (pixels).
const SOFT: usize = 6;

/// [`lift`], when the ink of the line at `line` was told from what crosses it.
pub(super) fn lift_crossed(picture: &Picture, line: Box4, crossed: Crossed) -> Option<Lifted> {
    let (w, h) = (picture.w, picture.h);
    let Crossed { taken: all, under, hidden, without, bare, faint, sure, soft } = crossed;
    let [x0, y0, x1, y1] = grown(line, 0.0, 0.0, w, h);
    let mut strongest: Vec<[f32; 3]> = (y0..y1).flat_map(|y| (x0..x1).map(move |x| y * w + x)).filter(|i| !hidden[*i]).map(|i| all[i]).collect();
    let contrast = percentile(strongest.iter().map(|c| length(*c)).collect(), 0.97);
    if contrast < FAINT_CONTRAST.max(1.3 * faint) {
        return None;
    }
    strongest.retain(|c| length(*c) >= 0.8 * contrast);
    let sum = strongest.iter().fold([0.0f32; 3], |s, c| [s[0] + c[0], s[1] + c[1], s[2] + c[2]]);
    let long = length(sum).max(1e-6);
    let toward = sum.map(|v| v / long);
    let strength: Vec<f32> = all.iter().map(|c| length(*c)).collect();
    let faint = faint.max(0.12 * contrast);
    let mut owner = ownership(&strength, (faint, (0.4 * contrast).max(faint)), line, (w, h));
    owner.iter_mut().zip(sure.iter().flatten()).filter(|(_, sure)| **sure).for_each(|(owner, _)| *owner = 1);
    if let Some(soft) = soft {
        let weak = |i: usize| soft[i] && strength[i] <= faint;
        let mut edge: Vec<usize> = (0..owner.len()).filter(|i| owner[*i] == 1).collect();
        for _ in 0..SOFT {
            let mut next = Vec::new();
            for n in edge.iter().flat_map(|i| [i.checked_sub(1), Some(i + 1), i.checked_sub(w), Some(i + w)]).flatten() {
                if n < owner.len() && owner[n] != 1 && weak(n) {
                    owner[n] = 1;
                    next.push(n);
                }
            }
            edge = next;
        }
    }
    let (mut ink, mut taken, mut clean) = (Field::new(w, h), vec![[0.0; 3]; w * h], picture.px.clone());
    for i in (0..owner.len()).filter(|i| owner[*i] == 1) {
        let gone = all[i];
        taken[i] = gone;
        clean[i] = if hidden[i] { without(i, gone) } else { under[i] };
        ink.v[i] = ((gone[0] * toward[0] + gone[1] * toward[1] + gone[2] * toward[2]) / contrast).max(0.0);
    }
    grain(&mut clean, bare.into_iter(), (0..owner.len()).filter(|i| owner[*i] == 1 && !hidden[*i]));
    Some(Lifted { taken, own: owner.iter().map(|o| *o == 1).collect(), clean, ink, hidden })
}

/// The paper at each pixel of `near`: the plane, corrected by the bare paper around it, so a
/// shadow or a stain goes on under the ink.
pub(super) fn paper_under(picture: &Picture, paper: &Paper, owner: &[u8], near: [usize; 4], height: f32) -> Vec<[f32; 3]> {
    let w = picture.w;
    let limit = (4.0 * paper.noise).max(0.03);
    // Running sums over rows then columns of (difference, count) on bare paper.
    let mut sums = vec![[0.0f64; 4]; (w + 1) * (picture.h + 1)];
    for y in near[1]..near[3] {
        let mut row = [0.0f64; 4];
        for x in 0..w {
            let i = y * w + x;
            if (near[0]..near[2]).contains(&x) && owner[i] == 0 {
                let d = sub(picture.px[i], paper.at(x, y));
                if length(d) <= limit {
                    row = [row[0] + f64::from(d[0]), row[1] + f64::from(d[1]), row[2] + f64::from(d[2]), row[3] + 1.0];
                }
            }
            let above = sums[y * (w + 1) + x + 1];
            sums[(y + 1) * (w + 1) + x + 1] = [0, 1, 2, 3].map(|c: usize| above[c] + row[c]);
        }
    }
    let under = |i: usize| {
        let (x, y) = (i % w, i / w);
        if !(near[0]..near[2]).contains(&x) || !(near[1]..near[3]).contains(&y) {
            return picture.px[i];
        }
        {
            let mut change = [0.0f32; 3];
            for reach in [0.35f32, 0.8, 1.6] {
                let r = (reach * height).max(3.0) as usize;
                let (x0, x1) = (x.saturating_sub(r).max(near[0]), (x + r + 1).min(near[2]));
                let (y0, y1) = (y.saturating_sub(r).max(near[1]), (y + r + 1).min(near[3]));
                let at = |x: usize, y: usize| sums[y * (w + 1) + x];
                let (a, b, c, d) = (at(x1, y1), at(x0, y1), at(x1, y0), at(x0, y0));
                let sum = [0, 1, 2, 3].map(|k: usize| a[k] - b[k] - c[k] + d[k]);
                if sum[3] >= 12.0 {
                    change = [sum[0], sum[1], sum[2]].map(|v| (v / sum[3]) as f32);
                    break;
                }
            }
            let base = paper.at(x, y);
            [base[0] + change[0], base[1] + change[1], base[2] + change[2]]
        }
    };
    super::crew::map(picture.px.len(), under)
}

/// Give the paper put under the line, its pixels `own`, the grain of the paper around it: how far off that is, `around`.
fn grain(clean: &mut [[f32; 3]], around: impl Iterator<Item = [f32; 3]>, own: impl Iterator<Item = usize>) {
    let bare: Vec<[f32; 3]> = around.filter(|d| length(*d) < 0.08).collect();
    if bare.len() < 64 || percentile(bare.iter().map(|d| length(*d)).collect(), 0.5) < 0.004 {
        return;
    }
    // A fixed sequence: the same edit gives the same page.
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    for i in own {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let d = bare[(state % bare.len() as u64) as usize];
        clean[i] = [clean[i][0] + d[0], clean[i][1] + d[1], clean[i][2] + d[2]];
    }
}

/// How blurred a line's edges are, as a Gaussian's standard deviation: the steepest edges of its
/// ink say it, whatever the letters are.
pub(super) fn blur_of(ink: &Field) -> f64 {
    let steps = ink.v.chunks(ink.w.max(1)).flat_map(|row| row.iter().zip(row.iter().skip(1)).map(|(a, b)| (a - b).abs()));
    let steepest = percentile(steps.filter(|d| *d > 0.05).collect(), 0.97);
    // A sharp edge is already as soft as a pixel is wide. Few edges lie so that a step between two
    // pixels shows all their steepness, but the darkest ink is a little darker than the usual.
    let all = 0.44 / f64::from(steepest.max(0.02));
    (all * all - 1.0 / 12.0).max(0.04).sqrt().min(8.0)
}
