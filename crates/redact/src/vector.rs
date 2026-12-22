//! Cuts regions out of a path: what it paints outside them stays where it was, and nothing in the
//! file tells what it did inside them.
//!
//! A filled outline that enters a region leaves it again. The stretch inside is replaced by a walk
//! along the region's edge. The two differ by a loop inside the region, and such a loop changes the
//! winding number of no point outside it, so the fill there is exact. Afterwards no outline crosses
//! the region, so its winding number is the same everywhere in it, and outlines of the region itself
//! bring that to zero. The walk and those outlines follow from what is outside alone.
//!
//! A stroked line keeps the stretches outside. A curve that enters a region is written as short
//! lines: a part of the curve, written as a curve, would give the rest of it away.

use halopdf_content::{Matrix, Op, contains, num};
use halopdf_cos::Object;

type Rect = [f64; 4];
type P = (f64, f64);

/// How far, in points, the lines written in place of a curve may stray from it.
const FLATNESS: f64 = 0.01;
/// The lines one curve may become.
const MAX_LINES: f64 = 1000.0;
/// What a point of a curve written as lines costs of the room, where a segment looked at costs 1.
const POINT_COST: usize = 20;
/// The room a page has for cutting paths, so that a small file can't become a huge one. A path
/// that needs more than is left goes whole.
pub(crate) const ROOM: usize = 20_000_000;
/// The most outlines of a region written to empty it.
const MAX_TURNS: u64 = 64;
/// What lies in a region but for this much, in points, lies in it.
const SLACK: f64 = 0.01;

/// A point as the page has it, where the regions are, and as the content stream writes it.
#[derive(Clone, Copy, Debug)]
struct Point {
    page: P,
    user: P,
}

#[derive(Clone, Copy, Debug)]
enum Segment {
    Line(Point),
    Curve([Point; 3]),
}

#[derive(Clone, Debug)]
struct Contour {
    start: Point,
    segments: Vec<Segment>,
    closed: bool,
}

impl Contour {
    fn at(start: Point) -> Self {
        Contour { start, segments: Vec::new(), closed: false }
    }

    fn end(&self) -> Point {
        match self.segments.last() {
            None => self.start,
            Some(Segment::Line(p) | Segment::Curve([_, _, p])) => *p,
        }
    }

    /// The box around its points, control points included.
    fn hull(&self) -> Rect {
        let points = self.segments.iter().flat_map(|s| match s {
            Segment::Line(p) => std::slice::from_ref(p),
            Segment::Curve(c) => c.as_slice(),
        });
        hull(self.start.page, points.map(|p| p.page))
    }
}

/// A path as its construction operators build it.
pub(crate) struct Outline {
    contours: Vec<Contour>,
    back: Matrix,
    /// Coordinates are written to a whole number of these, about 1/10,000 point on the page.
    grain: f64,
}

impl Outline {
    /// `None` for a path that can't be followed: a segment with no point before it, operands
    /// missing, numbers out of range, or a matrix that flattens the page.
    pub fn read(ops: &[Op], ctm: &Matrix) -> Option<Self> {
        let back = ctm.invert()?;
        let at = |x: f64, y: f64| {
            let page = ctm.apply(x, y);
            [x, y, page.0, page.1].iter().all(|v| v.is_finite()).then_some(Point { page, user: (x, y) })
        };
        let mut contours: Vec<Contour> = Vec::new();
        for op in ops {
            match op.op.as_slice() {
                b"m" => {
                    let [x, y] = op.nums()?;
                    contours.push(Contour::at(at(x, y)?));
                }
                b"re" => {
                    let [x, y, w, h] = op.nums()?;
                    let sides = vec![Segment::Line(at(x + w, y)?), Segment::Line(at(x + w, y + h)?), Segment::Line(at(x, y + h)?)];
                    contours.push(Contour { start: at(x, y)?, segments: sides, closed: true });
                }
                b"h" => contours.last_mut()?.closed = true,
                b"l" | b"c" | b"v" | b"y" => {
                    let last = contours.last()?;
                    // After `h` or `re` the current point is where that outline began.
                    if last.closed {
                        let start = last.start;
                        contours.push(Contour::at(start));
                    }
                    let open = contours.last_mut()?;
                    let segment = match op.op.as_slice() {
                        b"l" => {
                            let [x, y] = op.nums()?;
                            Segment::Line(at(x, y)?)
                        }
                        b"c" => {
                            let [x1, y1, x2, y2, x3, y3] = op.nums()?;
                            Segment::Curve([at(x1, y1)?, at(x2, y2)?, at(x3, y3)?])
                        }
                        b"v" => {
                            let [x2, y2, x3, y3] = op.nums()?;
                            Segment::Curve([open.end(), at(x2, y2)?, at(x3, y3)?])
                        }
                        _ => {
                            let [x1, y1, x3, y3] = op.nums()?;
                            Segment::Curve([at(x1, y1)?, at(x3, y3)?, at(x3, y3)?])
                        }
                    };
                    open.segments.push(segment);
                }
                _ => {}
            }
        }
        let stretch = ctm.0.iter().take(4).fold(1.0, |m: f64, v| m.max(v.abs()));
        Some(Outline { contours, back, grain: 10f64.powf(4.0 + stretch.log10().ceil().min(5.0)) })
    }

    /// The outlines a fill paints: it closes them all.
    fn to_fill(&self) -> Vec<Contour> {
        self.contours.iter().filter(|c| !c.segments.is_empty()).map(|c| Contour { closed: true, ..c.clone() }).collect()
    }

    /// The outlines a stroke paints. `close` for an operator that closes the last one first.
    fn to_stroke(&self, close: bool) -> Vec<Contour> {
        let mut contours = self.contours.clone();
        if close && let Some(last) = contours.last_mut() {
            last.closed = true;
        }
        contours.retain(|c| c.closed || !c.segments.is_empty());
        contours
    }

    /// Does the path paint nothing inside `regions`? `fills` when it is filled, by the even-odd rule
    /// or not. When it is stroked, `pen` is how far from its line that paints and whether it closes the
    /// last outline first. `None` when finding out takes more than `room`.
    pub fn misses(&self, regions: &[Rect], fills: Option<bool>, pen: Option<(f64, bool)>, room: &mut usize) -> Option<bool> {
        let contours = if fills.is_some() { self.to_fill() } else { self.to_stroke(pen.is_some_and(|(_, close)| close)) };
        let reach = pen.map_or(0.0, |(reach, _)| reach);
        for [x0, y0, x1, y1] in with_area(regions) {
            let near = [x0 - reach, y0 - reach, x1 + reach, y1 + reach];
            for contour in &contours {
                spend(room, 1 + contour.segments.len())?;
                if meets(near, contour.hull()) && matches!(self.follow(contour, near, room)?, Met::Cut(_)) {
                    return Some(false);
                }
            }
            if let Some(even_odd) = fills {
                let turns = winding(&contours, ((x0 + x1) / 2.0, (y0 + y1) / 2.0), room)?;
                if turns != 0 && !(even_odd && turns % 2 == 0) {
                    return Some(false);
                }
            }
        }
        Some(true)
    }

    /// The path to fill in place of this one: the same outside `regions`, nothing inside them. No
    /// operators when nothing is left, `None` when it can't be cut within `room`.
    pub fn filled(&self, regions: &[Rect], even_odd: bool, room: &mut usize) -> Option<Vec<Op>> {
        let mut contours = self.to_fill();
        for region in with_area(regions) {
            let mut left = Vec::with_capacity(contours.len());
            for contour in contours {
                spend(room, 1 + contour.segments.len())?;
                let hull = contour.hull();
                if contains(region, hull, SLACK) {
                    continue;
                }
                match if meets(region, hull) { self.follow(&contour, region, room)? } else { Met::Never } {
                    Met::Never => left.push(contour),
                    Met::Cut(runs) => left.extend(self.joined(runs, region).filter(|c| !contains(region, c.hull(), SLACK))),
                }
            }
            let mut turns = winding(&left, ((region[0] + region[2]) / 2.0, (region[1] + region[3]) / 2.0), room)?;
            if even_odd {
                turns %= 2;
            }
            if turns.unsigned_abs() > MAX_TURNS {
                return None;
            }
            left.extend((0..turns.unsigned_abs()).map(|_| self.edge(region, turns > 0)));
            contours = left;
        }
        Some(self.write(&contours))
    }

    /// The path to stroke in place of this one: its lines outside `regions`. `close` for an
    /// operator that closes the last outline before it strokes. As for [`Self::filled`] otherwise.
    /// The pen still reaches into a region from a line beside it: that takes a clip.
    pub fn stroked(&self, regions: &[Rect], close: bool, room: &mut usize) -> Option<Vec<Op>> {
        let mut contours = self.to_stroke(close);
        for region in with_area(regions) {
            let mut left = Vec::with_capacity(contours.len());
            for contour in contours {
                spend(room, 1 + contour.segments.len())?;
                let hull = contour.hull();
                if contains(region, hull, SLACK) {
                    continue;
                }
                match if meets(region, hull) { self.follow(&contour, region, room)? } else { Met::Never } {
                    Met::Never => left.push(contour),
                    Met::Cut(runs) => left.extend(runs.into_iter().filter(|r| !r.segments.is_empty())),
                }
            }
            contours = left;
        }
        Some(self.write(&contours))
    }

    fn follow(&self, contour: &Contour, region: Rect, room: &mut usize) -> Option<Met> {
        let outside = !within(region, contour.start.page);
        let mut follow =
            Follow { region, back: &self.back, at: contour.start, run: outside.then(|| Contour::at(contour.start)), runs: Vec::new(), cut: !outside };
        for segment in &contour.segments {
            match segment {
                Segment::Line(to) => follow.line(*to),
                Segment::Curve(c) => follow.curve(*c, room)?,
            }
        }
        if contour.closed && follow.at.page != contour.start.page {
            follow.line(contour.start);
        }
        if !follow.cut {
            return Some(Met::Never);
        }
        let mut runs = follow.runs;
        if let Some(mut last) = follow.run {
            match runs.first_mut() {
                // The last stretch goes on into the first one, which begins where it ends.
                Some(first) if contour.closed && outside => {
                    last.segments.append(&mut first.segments);
                    *first = last;
                }
                _ => runs.push(last),
            }
        }
        Some(Met::Cut(runs))
    }

    /// One closed outline from the stretches of one, with a walk along the edge of `region` from
    /// the end of each to the start of the next.
    fn joined(&self, runs: Vec<Contour>, region: Rect) -> Option<Contour> {
        let mut runs = runs.into_iter();
        let mut all = runs.next()?;
        for run in runs {
            self.walk(&mut all, run.start, region);
            all.segments.extend(run.segments);
        }
        let start = all.start;
        self.walk(&mut all, start, region);
        all.closed = true;
        Some(all)
    }

    /// Goes from the end of `contour` to `to` along the edge of `region`, the shorter way round.
    fn walk(&self, contour: &mut Contour, to: Point, region: Rect) {
        let [x0, y0, x1, y1] = region;
        let (w, h) = (x1 - x0, y1 - y0);
        let around = 2.0 * (w + h);
        // How far along the edge a point is, counter-clockwise from the bottom left corner.
        let along = |(x, y): P| {
            if y <= y0 {
                x - x0
            } else if x >= x1 {
                w + (y - y0)
            } else if y >= y1 {
                w + h + (x1 - x)
            } else {
                2.0 * w + h + (y1 - y)
            }
        };
        let (from, until) = (along(contour.end().page), along(to.page));
        let ahead = (until - from).rem_euclid(around);
        let forward = ahead <= around / 2.0;
        let length = if forward { ahead } else { around - ahead };
        let mut corners: Vec<(f64, P)> = [(0.0, (x0, y0)), (w, (x1, y0)), (w + h, (x1, y1)), (2.0 * w + h, (x0, y1))]
            .into_iter()
            .map(|(s, corner)| {
                let ahead = if forward { s - from } else { from - s };
                (ahead.rem_euclid(around), corner)
            })
            .filter(|(s, _)| *s > 0.0 && *s < length)
            .collect();
        corners.sort_by(|a, b| a.0.total_cmp(&b.0));
        contour.segments.extend(corners.into_iter().map(|(_, corner)| Segment::Line(on_page(&self.back, corner))));
        contour.segments.push(Segment::Line(to));
    }

    /// The outline of `region`.
    fn edge(&self, [x0, y0, x1, y1]: Rect, clockwise: bool) -> Contour {
        let (second, last) = if clockwise { ((x0, y1), (x1, y0)) } else { ((x1, y0), (x0, y1)) };
        let point = |p| on_page(&self.back, p);
        let segments = vec![Segment::Line(point(second)), Segment::Line(point((x1, y1))), Segment::Line(point(last))];
        Contour { start: point((x0, y0)), segments, closed: true }
    }

    fn write(&self, contours: &[Contour]) -> Vec<Op> {
        let number = |v: f64| if v.fract() == 0.0 { num(v) } else { Object::Real((v * self.grain).round() / self.grain) };
        let operands = |points: &[Point]| points.iter().flat_map(|p| [number(p.user.0), number(p.user.1)]).collect::<Vec<_>>();
        let mut ops = Vec::new();
        for contour in contours {
            ops.push(Op::new("m", operands(&[contour.start])));
            ops.extend(contour.segments.iter().map(|s| match s {
                Segment::Line(p) => Op::new("l", operands(&[*p])),
                Segment::Curve(c) => Op::new("c", operands(c)),
            }));
            if contour.closed {
                ops.push(Op::new("h", Vec::new()));
            }
        }
        ops
    }
}

/// How an outline and a region meet.
enum Met {
    /// It never enters the region.
    Never,
    /// Its stretches outside the region. Those of a closed outline begin and end on the region's edge.
    Cut(Vec<Contour>),
}

/// Follows an outline and keeps the stretches outside a region.
struct Follow<'a> {
    region: Rect,
    back: &'a Matrix,
    at: Point,
    /// The stretch being followed: there is one whenever `at` is not inside.
    run: Option<Contour>,
    runs: Vec<Contour>,
    cut: bool,
}

impl Follow<'_> {
    fn line(&mut self, to: Point) {
        let from = std::mem::replace(&mut self.at, to);
        let Some((enters, leaves)) = crossing(self.region, from.page, to.page) else {
            if let Some(run) = &mut self.run {
                run.segments.push(Segment::Line(to));
            }
            return;
        };
        self.cut = true;
        if let Some(mut run) = self.run.take() {
            if let Some(p) = enters.filter(|p| *p != from.page) {
                run.segments.push(Segment::Line(on_page(self.back, p)));
            }
            self.runs.push(run);
        }
        self.run = leaves.map(|p| {
            if p == to.page {
                return Contour::at(to);
            }
            Contour { segments: vec![Segment::Line(to)], ..Contour::at(on_page(self.back, p)) }
        });
    }

    fn curve(&mut self, curve: [Point; 3], room: &mut usize) -> Option<()> {
        let from = self.at.page;
        let points = curve.map(|p| p.page);
        let inside = within(self.region, from);
        let mut keep = !inside && !meets(self.region, hull(from, points));
        if !keep {
            let (lines, stray) = flatten(from, points, room)?;
            let [x0, y0, x1, y1] = self.region;
            let near = [x0 - stray, y0 - stray, x1 + stray, y1 + stray];
            keep = !inside && !std::iter::once(&from).chain(&lines).zip(&lines).any(|(a, b)| crossing(near, *a, *b).is_some());
            if !keep {
                let (_, middle) = lines.split_last()?;
                for p in middle {
                    self.line(on_page(self.back, *p));
                }
                self.line(curve[2]);
            }
        }
        if keep {
            self.run.as_mut()?.segments.push(Segment::Curve(curve));
            self.at = curve[2];
        }
        Some(())
    }
}

/// The regions that have an inside.
fn with_area(regions: &[Rect]) -> impl Iterator<Item = Rect> {
    regions.iter().copied().filter(|r| r[0] < r[2] && r[1] < r[3])
}

fn spend(room: &mut usize, cost: usize) -> Option<()> {
    *room = room.checked_sub(cost)?;
    Some(())
}

fn on_page(back: &Matrix, page: P) -> Point {
    Point { page, user: back.apply(page.0, page.1) }
}

fn hull(first: P, rest: impl IntoIterator<Item = P>) -> Rect {
    rest.into_iter().fold([first.0, first.1, first.0, first.1], |b, (x, y)| [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)])
}

/// Is any of the box `b`, which may have no area, inside `region`?
fn meets(region: Rect, b: Rect) -> bool {
    b[0] < region[2] && b[2] > region[0] && b[1] < region[3] && b[3] > region[1]
}

/// Is `p` inside `region`? Its edge is not.
fn within(region: Rect, p: P) -> bool {
    meets(region, [p.0, p.1, p.0, p.1])
}

/// Where the line from `a` to `b` is inside `region`: the point on the edge it enters by, unless
/// `a` is inside, and the one it leaves by, unless `b` is. `None` when it is nowhere inside.
fn crossing(region: Rect, a: P, b: P) -> Option<(Option<P>, Option<P>)> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for (towards, room) in [(-dx, a.0 - region[0]), (dx, region[2] - a.0), (-dy, a.1 - region[1]), (dy, region[3] - a.1)] {
        if towards == 0.0 {
            if room <= 0.0 {
                return None;
            }
        } else if towards < 0.0 {
            t0 = t0.max(room / towards);
        } else {
            t1 = t1.min(room / towards);
        }
    }
    let (a_inside, b_inside) = (within(region, a), within(region, b));
    if !a_inside && !b_inside && t0 >= t1 {
        return None;
    }
    let edge = |t: f64| to_edge(region, (a.0 + dx * t, a.1 + dy * t));
    Some(((!a_inside).then(|| edge(t0)), (!b_inside).then(|| edge(t1))))
}

/// The point of the edge of `region` nearest to `p`, which is on it but for rounding.
fn to_edge([x0, y0, x1, y1]: Rect, (x, y): P) -> P {
    let (x, y) = (x.clamp(x0, x1), y.clamp(y0, y1));
    let (nx, ny) = (if x - x0 <= x1 - x { x0 } else { x1 }, if y - y0 <= y1 - y { y0 } else { y1 });
    if (x - nx).abs() <= (y - ny).abs() { (nx, y) } else { (x, ny) }
}

/// The curve from `a` as points joined by lines, `a` left out, and how far those may stray from it.
fn flatten(a: P, [b, c, d]: [P; 3], room: &mut usize) -> Option<(Vec<P>, f64)> {
    let bend = |p: P, q: P, r: P| (p.0 - 2.0 * q.0 + r.0).hypot(p.1 - 2.0 * q.1 + r.1);
    // The second derivative is at most 6 times this, and a line across 1/n of the curve strays by
    // at most the second derivative / 8n².
    let bend = 0.75 * bend(a, b, c).max(bend(b, c, d));
    let n = (bend / FLATNESS).sqrt().ceil().clamp(1.0, MAX_LINES);
    let count = n as usize;
    spend(room, count * POINT_COST)?;
    let points = (1..=count).map(|k| {
        if k == count {
            return d;
        }
        let t = k as f64 / n;
        let s = 1.0 - t;
        let (wa, wb, wc, wd) = (s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t);
        (wa * a.0 + wb * b.0 + wc * c.0 + wd * d.0, wa * a.1 + wb * b.1 + wc * c.1 + wd * d.1)
    });
    Some((points.collect(), bend / (n * n)))
}

/// How often closed `contours` go round `p` counter-clockwise, less how often clockwise.
fn winding(contours: &[Contour], p: P, room: &mut usize) -> Option<i64> {
    let mut turns = 0;
    for contour in contours {
        spend(room, 1 + contour.segments.len())?;
        let mut at = contour.start.page;
        for segment in &contour.segments {
            match segment {
                Segment::Line(to) => {
                    turns += passes(p, at, to.page);
                    at = to.page;
                }
                Segment::Curve(c) => {
                    let c = c.map(|p| p.page);
                    // A curve can be on the other side of `p` than the line between its ends only
                    // when `p` is among its points.
                    let lines = if contains(hull(at, c), [p.0, p.1, p.0, p.1], 0.0) { flatten(at, c, room)?.0 } else { vec![c[2]] };
                    for to in lines {
                        turns += passes(p, at, to);
                        at = to;
                    }
                }
            }
        }
        turns += passes(p, at, contour.start.page);
    }
    Some(turns)
}

/// 1 when the line from `a` to `b` passes the level of `p` upwards to its right, -1 downwards.
fn passes(p: P, a: P, b: P) -> i64 {
    if (a.1 <= p.1) == (b.1 <= p.1) || a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0) <= p.0 {
        return 0;
    }
    if b.1 > a.1 { 1 } else { -1 }
}

#[cfg(test)]
mod tests;
