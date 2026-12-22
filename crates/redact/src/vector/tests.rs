//! What a path paints before and after a cut is compared point by point, by a reading of the
//! operators that shares nothing with the module's own.

use super::*;

fn ops(source: &str) -> Vec<Op> {
    let mut operands = Vec::new();
    let mut ops = Vec::new();
    for token in source.split_whitespace() {
        match token.parse::<f64>() {
            Ok(v) => operands.push(Object::Real(v)),
            Err(_) => ops.push(Op::new(token, std::mem::take(&mut operands))),
        }
    }
    ops
}

fn text(ops: &[Op]) -> String {
    let words = ops.iter().map(|op| {
        let mut words: Vec<String> = op.operands.iter().map(|o| format!("{}", o.as_f64().unwrap())).collect();
        words.push(String::from_utf8(op.op.clone()).unwrap());
        words.join(" ")
    });
    words.collect::<Vec<_>>().join(" ")
}

fn filled(source: &str, regions: &[Rect], even_odd: bool) -> String {
    text(&Outline::read(&ops(source), &Matrix::IDENTITY).unwrap().filled(regions, even_odd, &mut ROOM.clone()).unwrap())
}

fn stroked(source: &str, regions: &[Rect], close: bool) -> String {
    text(&Outline::read(&ops(source), &Matrix::IDENTITY).unwrap().stroked(regions, close, &mut ROOM.clone()).unwrap())
}

/// The path on the page, each outline as points close together, and whether it is closed.
fn drawn(ops: &[Op], ctm: &Matrix) -> Vec<(Vec<P>, bool)> {
    let mut all: Vec<(Vec<P>, bool)> = Vec::new();
    for op in ops {
        let v: Vec<P> = op.operands.chunks(2).map(|c| ctm.apply(c[0].as_f64().unwrap(), c[1].as_f64().unwrap())).collect();
        match op.op.as_slice() {
            b"m" => all.push((v, false)),
            b"l" => all.last_mut().unwrap().0.push(v[0]),
            b"c" => {
                let outline = &mut all.last_mut().unwrap().0;
                let a = *outline.last().unwrap();
                for k in 1..=100 {
                    let t = f64::from(k) / 100.0;
                    let mix = |p: P, q: P| (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
                    let (ab, bc, cd) = (mix(a, v[0]), mix(v[0], v[1]), mix(v[1], v[2]));
                    outline.push(mix(mix(ab, bc), mix(bc, cd)));
                }
            }
            b"h" => all.last_mut().unwrap().1 = true,
            other => panic!("{other:?}"),
        }
    }
    all
}

/// Is `p` filled? Counted along a line downwards.
fn paints(outlines: &[(Vec<P>, bool)], p: P, even_odd: bool) -> bool {
    let mut turns = 0;
    for (points, _) in outlines {
        for (k, a) in points.iter().enumerate() {
            let b = points[(k + 1) % points.len()];
            if (a.0 < p.0) != (b.0 < p.0) && a.1 + (p.0 - a.0) / (b.0 - a.0) * (b.1 - a.1) < p.1 {
                turns += if a.0 < b.0 { 1 } else { -1 };
            }
        }
    }
    if even_odd { turns % 2 != 0 } else { turns != 0 }
}

fn distance(p: P, a: P, b: P) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length).clamp(0.0, 1.0) } else { 0.0 };
    (p.0 - a.0 - dx * t).hypot(p.1 - a.1 - dy * t)
}

/// The lines of the outlines; a fill closes them all.
fn lines(outlines: &[(Vec<P>, bool)], close: bool) -> Vec<(P, P)> {
    let of = |(points, closed): &(Vec<P>, bool)| {
        let mut lines: Vec<(P, P)> = points.iter().copied().zip(points.iter().copied().skip(1)).collect();
        if *closed || close {
            lines.push((points[points.len() - 1], points[0]));
        }
        lines
    };
    outlines.iter().flat_map(of).collect()
}

fn away(lines: &[(P, P)], p: P) -> f64 {
    lines.iter().map(|(a, b)| distance(p, *a, *b)).fold(f64::INFINITY, f64::min)
}

/// How deep `p` is in the deepest region, negative outside.
fn depth(regions: &[Rect], p: P) -> f64 {
    regions.iter().map(|r| (p.0 - r[0]).min(r[2] - p.0).min(p.1 - r[1]).min(r[3] - p.1)).fold(f64::NEG_INFINITY, f64::max)
}

/// Does `p`, a point of a cut path, tell more than where the regions are? Outside them everything
/// shows; the edge of one may run through another.
fn tells(regions: &[Rect], p: P) -> bool {
    depth(regions, p) > 0.001 && !regions.iter().any(|r| depth(&[*r], p).abs() < 0.001)
}

struct Random(u64);

impl Random {
    fn next(&mut self, below: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % below
    }

    /// Whole numbers now and then meet a region's edge and corners exactly.
    fn at(&mut self) -> f64 {
        if self.next(3) == 0 { self.next(11) as f64 * 10.0 } else { self.next(10_000) as f64 / 100.0 }
    }

    fn path(&mut self) -> String {
        let mut path = String::new();
        for _ in 0..=self.next(3) {
            if self.next(5) == 0 {
                path += &format!("{} {} {} {} re ", self.at(), self.at(), self.at() - 50.0, self.at() - 50.0);
                continue;
            }
            path += &format!("{} {} m ", self.at(), self.at());
            for _ in 0..2 + self.next(5) {
                path += &match self.next(6) {
                    0 => format!("{} {} {} {} {} {} c ", self.at(), self.at(), self.at(), self.at(), self.at(), self.at()),
                    1 => format!("{} {} {} {} v ", self.at(), self.at(), self.at(), self.at()),
                    2 => format!("{} {} {} {} y ", self.at(), self.at(), self.at(), self.at()),
                    _ => format!("{} {} l ", self.at(), self.at()),
                };
            }
            if self.next(2) == 0 {
                path += "h ";
            }
        }
        path
    }

    fn regions(&mut self) -> Vec<Rect> {
        let mut region = || {
            let (x, y) = (self.at(), self.at());
            [x, y, x + 1.0 + self.at() / 2.0, y + 1.0 + self.at() / 2.0]
        };
        let first = region();
        let mut all = vec![first];
        if self.next(2) == 0 {
            // Beside the first and over part of it, as the marks of two lines of text are.
            all.push([first[0] - 7.0, first[1] - 5.0, first[2] - 3.0, first[1] + 0.5]);
        }
        all
    }

    fn matrix(&mut self) -> Matrix {
        [
            Matrix::IDENTITY,
            Matrix([1.0, 0.0, 0.0, -1.0, 0.0, 100.0]),
            Matrix([0.0, 1.0, -1.0, 0.0, 100.0, 0.0]),
            Matrix([0.8, 0.3, -0.4, 0.9, 12.0, -3.0]),
        ][self.next(4) as usize]
    }
}

/// The path as [`drawn`] reads it: with `re`, `v` and `y` written out.
fn plain(ops: &[Op]) -> Vec<Op> {
    let everything = Outline::read(ops, &Matrix::IDENTITY).unwrap();
    everything.write(&everything.contours)
}

#[test]
fn a_fill_is_the_same_outside_the_regions_and_gone_inside() {
    let mut random = Random(7);
    let (mut outside, mut inside, mut kept) = (0, 0, 0);
    for round in 0..300 {
        let (source, regions, ctm, even_odd) = (random.path(), random.regions(), random.matrix(), round % 2 == 0);
        let path = ops(&source);
        let cut = Outline::read(&path, &ctm).unwrap().filled(&regions, even_odd, &mut ROOM.clone()).unwrap();
        let (before, after) = (drawn(&plain(&path), &ctm), drawn(&cut, &ctm));
        let edges = lines(&before, true);
        for sample in 0..80 {
            // Anywhere on the page, and in and around a region.
            let [x0, y0, x1, y1] = if sample % 2 == 0 { [0.0, 0.0, 100.0, 100.0] } else { regions[sample / 2 % regions.len()] };
            let mut between = |from: f64, to: f64| from - 5.0 + (to - from + 10.0) * random.next(10_000) as f64 / 10_000.0;
            let p = (between(x0, x1), between(y0, y1));
            let depth = depth(&regions, p);
            if depth.abs() < 0.03 || away(&edges, p) < 0.03 {
                continue;
            }
            let (was, is) = (paints(&before, p, even_odd), paints(&after, p, even_odd));
            if depth > 0.0 {
                inside += usize::from(was);
                assert!(!is, "{p:?} is under a region: {source}| {regions:?} {ctm:?} -> {}", text(&cut));
            } else {
                outside += 1;
                kept += usize::from(was);
                assert_eq!(was, is, "{p:?} is outside: {source}| {regions:?} {ctm:?} -> {}", text(&cut));
            }
        }
        for (points, _) in &after {
            for p in points {
                assert!(!tells(&regions, *p), "{p:?} stays inside a region: {source}| {regions:?} {ctm:?} -> {}", text(&cut));
            }
        }
    }
    assert!(outside > 10_000 && inside > 500 && kept > 2_000, "{outside} {inside} {kept}");
}

#[test]
fn a_stroke_keeps_its_lines_outside_the_regions_and_no_other() {
    let mut random = Random(11);
    let (mut outside, mut inside) = (0, 0);
    for round in 0..300 {
        let (source, regions, ctm, close) = (random.path(), random.regions(), random.matrix(), round % 2 == 0);
        let path = ops(&source);
        let cut = Outline::read(&path, &ctm).unwrap().stroked(&regions, close, &mut ROOM.clone()).unwrap();
        let (mut before, after) = (drawn(&plain(&path), &ctm), drawn(&cut, &ctm));
        before.last_mut().unwrap().1 |= close;
        let (was, is) = (lines(&before, false), lines(&after, false));
        for (a, b) in was.iter().step_by(3) {
            let p = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
            let depth = depth(&regions, p);
            if depth < -0.03 {
                outside += 1;
                assert!(away(&is, p) < 0.02, "{p:?} is gone: {source}| {regions:?} {ctm:?} -> {}", text(&cut));
            } else if depth > 0.03 {
                inside += 1;
            }
        }
        for (a, b) in &is {
            for p in [*a, ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0), *b] {
                assert!(depth(&regions, p) < 0.001, "{p:?} stays inside a region: {source}| {regions:?} {ctm:?} -> {}", text(&cut));
                assert!(away(&was, p) < 0.02, "{p:?} was not drawn: {source}| {regions:?} {ctm:?} -> {}", text(&cut));
            }
        }
    }
    assert!(outside > 2_000 && inside > 300, "{outside} {inside}");
}

const MARK: [Rect; 1] = [[40.0, 40.0, 60.0, 60.0]];

#[test]
fn a_background_gets_a_hole() {
    assert_eq!(filled("0 0 100 100 re", &MARK, false), "0 0 m 100 0 l 100 100 l 0 100 l h 40 40 m 40 60 l 60 60 l 60 40 l h");
    assert_eq!(filled("0 0 100 100 re", &MARK, true), "0 0 m 100 0 l 100 100 l 0 100 l h 40 40 m 40 60 l 60 60 l 60 40 l h");
    // A frame round the region is as it was.
    let frame = "0 0 m 100 0 l 100 100 l 0 100 l h 10 10 m 10 90 l 90 90 l 90 10 l h";
    assert_eq!(filled(frame, &MARK, false), frame);
}

#[test]
fn an_edge_through_a_region_goes_round_it() {
    assert_eq!(filled("0 0 45 100 re", &MARK, false), "45 60 m 45 100 l 0 100 l 0 0 l 45 0 l 45 40 l 40 40 l 40 60 l 45 60 l h");
}

#[test]
fn a_path_under_a_region_leaves_nothing() {
    for path in ["45 45 10 10 re", "40 40 20 20 re", "45 45 m 50 58 55 58 55 45 c h", "39.995 40 20 20 re"] {
        assert_eq!(filled(path, &MARK, false), "", "{path}");
        assert_eq!(stroked(path, &MARK, true), "", "{path}");
    }
    // Two regions that cover it between them.
    assert_eq!(filled("45 45 10 30 re", &[MARK[0], [40.0, 55.0, 60.0, 80.0]], false), "");
}

#[test]
fn lines_stop_at_the_region() {
    assert_eq!(stroked("0 50 m 100 50 l", &MARK, false), "0 50 m 40 50 l 60 50 m 100 50 l");
    // A frame that begins outside is one line afterwards, so its corner stays a corner.
    assert_eq!(stroked("0 0 50 50 re", &MARK, false), "40 50 m 0 50 l 0 0 l 50 0 l 50 40 l");
    // A line along the edge is beside the region.
    assert_eq!(stroked("0 40 m 100 40 l", &MARK, false), "0 40 m 100 40 l");
}

/// A frame round a region has the region in its box, but paints nothing in it.
#[test]
fn a_path_that_only_surrounds_a_region_misses_it() {
    let misses = |path: &str, fills: Option<bool>, pen: Option<(f64, bool)>| {
        Outline::read(&ops(path), &Matrix::IDENTITY).unwrap().misses(&MARK, fills, pen, &mut ROOM.clone()).unwrap()
    };
    let nested = "0 0 100 100 re 10 10 80 80 re";
    assert!(misses(nested, Some(true), None));
    assert!(!misses(nested, Some(false), None), "both go round the same way, so the nonzero rule fills the middle");
    assert!(misses("0 0 m 100 0 l 100 100 l 0 100 l h 10 10 m 10 90 l 90 90 l 90 10 l h", Some(false), None));
    // A stroke: as far as the pen reaches from the line.
    assert!(misses("30 30 40 40 re", None, Some((9.9, false))) && !misses("30 30 40 40 re", None, Some((10.1, false))));
    assert!(!misses("30 30 40 40 re", Some(false), Some((1.0, false))));
    assert!(!misses("30 50 m 70 50 l", None, Some((1.0, false))) && !misses("50 50 m 51 51 l", None, Some((1.0, false))));
    // The line that closes it runs through the region.
    let corner = "30 30 m 30 70 l 70 70 l";
    assert!(misses(corner, None, Some((1.0, false))) && !misses(corner, None, Some((1.0, true))));
}

/// What a path does under a region can't be read back: two that differ only there come out the same.
#[test]
fn nothing_tells_what_was_under_a_region() {
    let round = |middle: &str| format!("0 0 m 100 0 l 100 50 l {middle} 0 50 l h");
    let middles =
        ["", "50 50 l", "55 50 l 55 41 l 42 59 l 45 50 l", "55 50 l 58 58 57 42 50 50 c 41 41 l 41 50 l", "50 50 l 45 45 l 55 45 l 50 50 l"];
    for middle in middles {
        assert_eq!(filled(&round(middle), &MARK, false), filled(&round(""), &MARK, false), "{middle}");
        assert_eq!(stroked(&round(middle), &MARK, false), stroked(&round(""), &MARK, false), "{middle}");
    }
    assert_eq!(filled(&format!("{} 45 45 5 5 re", round("")), &MARK, true), filled(&round(""), &MARK, true));
}

/// The rest of a curve follows from any part of it, so one that enters a region is no curve afterwards.
#[test]
fn a_curve_through_a_region_becomes_lines_and_one_beside_it_stays() {
    let cut = stroked("0 0 m 30 90 70 90 100 0 c", &[[45.0, 60.0, 55.0, 80.0]], false);
    assert!(!cut.contains('c') && cut.matches('m').count() == 2, "{cut}");
    // Its control points are over the region; the curve is not.
    let beside = "0 0 m 45 70 55 70 100 0 c";
    assert_eq!(stroked(beside, &[[45.0, 60.0, 55.0, 80.0]], false), beside);
}

/// A path the reader can't follow, or one that takes too much, is not cut: the caller removes it.
#[test]
fn what_cant_be_cut_is_refused() {
    for path in ["10 10 l", "h", "10 m", "0 0 m 1 2 3 4 5 c"] {
        assert!(Outline::read(&ops(path), &Matrix::IDENTITY).is_none(), "{path}");
    }
    assert!(Outline::read(&ops("0 0 m 1 1 l"), &Matrix([1.0, 1.0, 1.0, 1.0, 0.0, 0.0])).is_none());
    let outline = Outline::read(&ops("0 0 m 1e6 1e6 0 1e6 100 0 c h"), &Matrix::IDENTITY).unwrap();
    let mut room = 1_000;
    assert!(outline.filled(&MARK, false, &mut room).is_none() && outline.stroked(&MARK, false, &mut room).is_none());
    let spiral = "0 0 100 100 re ".repeat(100);
    assert!(Outline::read(&ops(&spiral), &Matrix::IDENTITY).unwrap().filled(&MARK, false, &mut ROOM.clone()).is_none());
}

/// Under a matrix that makes the page of small numbers, four decimals would move the drawing.
#[test]
fn coordinates_keep_their_precision_under_a_large_scale() {
    let ctm = Matrix([1000.0, 0.0, 0.0, 1000.0, 0.0, 0.0]);
    let cut = Outline::read(&ops("0.0123456 0.05 m 0.0987654 0.05 l"), &ctm).unwrap().stroked(&MARK, false, &mut ROOM.clone()).unwrap();
    assert_eq!(text(&cut), "0.0123456 0.05 m 0.04 0.05 l 0.06 0.05 m 0.0987654 0.05 l");
}
