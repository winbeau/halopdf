//! The lines drawn along letters: underlines and strikethroughs. A PDF has no such attribute, they are paths over
//! the text. The ones drawn here say what they are, each stretch of a row in a marked-content sequence of its own
//! (`/PCUnderline`, `/PCStrike`), so that they are found again after saving and opening: a change of the text takes
//! them along, and they can be taken off. A line some other program drew says nothing, and is taken for one only where
//! it can hardly be anything else ([`found_along`]); every other line is part of the page's artwork.

use std::ops::Range;

use halopdf_content::{Matrix, Op, num};
use halopdf_cos::Object;

use super::blocks::{BlockStyle, TextBlock, aligned};
use super::interp::{Shown, direction, to_frame};

/// The lines a character has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Decor {
    pub underline: bool,
    pub strike: bool,
}

impl Decor {
    /// Whether it has any.
    pub fn any(self) -> bool {
        self.underline || self.strike
    }

    pub(super) fn has(self, rule: Rule) -> bool {
        match rule {
            Rule::Underline => self.underline,
            Rule::Strike => self.strike,
        }
    }

    fn both(self, other: Decor) -> Decor {
        Decor { underline: self.underline && other.underline, strike: self.strike && other.strike }
    }
}

/// Which of the lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rule {
    Underline,
    Strike,
}

impl Rule {
    pub(super) const ALL: [Rule; 2] = [Rule::Underline, Rule::Strike];

    /// The marked-content tag that says a path is this line.
    fn tag(self) -> &'static str {
        match self {
            Rule::Underline => "PCUnderline",
            Rule::Strike => "PCStrike",
        }
    }

    fn of(op: &Op) -> Option<Rule> {
        let name = op.is("BMC").then(|| op.name(0)).flatten()?;
        Rule::ALL.into_iter().find(|rule| rule.tag().as_bytes() == name)
    }

    /// How far above the baseline it is, in ems.
    fn height(self) -> f64 {
        match self {
            Rule::Underline => -0.12,
            // A little above the middle of small letters, which is still inside an ideograph.
            Rule::Strike => 0.28,
        }
    }
}

/// How thick the lines are, in ems.
const THICKNESS: f64 = 0.06;

/// A stretch of a baseline, in the space the operators that draw along it are in.
#[derive(Clone, Copy, Debug)]
pub(super) struct Stretch {
    pub(super) from: (f64, f64),
    pub(super) to: (f64, f64),
    /// One em up from the baseline.
    pub(super) up: (f64, f64),
    /// One em, as a line width counts it.
    pub(super) em: f64,
}

/// Draws `rule` along `stretch`, after `paint`, which sets the colour of strokes and may move to another space. This is
/// the one place either line is drawn.
pub(super) fn rule_ops(rule: Rule, stretch: &Stretch, paint: &[Op]) -> Vec<Op> {
    let Stretch { from, to, up, em } = *stretch;
    let at = |p: (f64, f64)| vec![num(p.0 + up.0 * rule.height()), num(p.1 + up.1 * rule.height())];
    let mut ops = vec![Op::new("BMC", vec![Object::name(rule.tag())]), Op::new("q", vec![])];
    ops.extend(paint.iter().cloned());
    // A dash pattern or a cap of the page's own would show in the line.
    ops.push(Op::new("d", vec![Object::Array(Vec::new()), num(0.0)]));
    ops.push(Op::new("J", vec![Object::Int(0)]));
    ops.push(Op::new("w", vec![num(em * THICKNESS)]));
    ops.push(Op::new("m", at(from)));
    ops.push(Op::new("l", at(to)));
    ops.extend(["S", "Q", "EMC"].map(|op| Op::new(op, vec![])));
    ops
}

/// The operators that stroke in the colour `fill` fills in; black, the initial colour, when it sets none.
pub(super) fn stroke_of(fill: &[Op]) -> Vec<Op> {
    if fill.is_empty() {
        return vec![Op::new("G", vec![num(0.0)])];
    }
    let twin = |op: &Op| {
        let name = match op.op.as_slice() {
            b"g" => "G",
            b"rg" => "RG",
            b"k" => "K",
            b"cs" => "CS",
            b"sc" => "SC",
            _ => "SCN",
        };
        Op::new(name, op.operands.clone())
    };
    fill.iter().map(twin).collect()
}

/// A line along text, as the page has it.
#[derive(Clone, Debug)]
pub(super) struct Mark {
    pub(super) rule: Rule,
    /// Its operators, the marked-content ones included. Without the one that paints it, when that paints other lines too.
    pub(super) ops: Range<usize>,
    /// The operators of the path it is in, to the one that paints it.
    pub(super) path: Range<usize>,
    /// It doesn't say what it is.
    unnamed: bool,
    /// The parts it is in (user space): one, or what a redaction left of it.
    parts: Vec<[(f64, f64); 2]>,
    /// The space its path is in.
    ctm: Matrix,
}

impl Mark {
    /// The boxes its strokes are in (user space).
    pub(super) fn boxes(&self) -> impl Iterator<Item = [f64; 4]> {
        self.parts.iter().map(|[a, b]| [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)])
    }
}

/// The most marks and pieces of text compared with each other; past it, a page's lines are taken for artwork.
const MAX_PAIRS: usize = 8_000_000;

/// A sequence with one of the tags, as far as it has been read.
struct Open {
    rule: Rule,
    start: usize,
    /// The sequences open inside it, as tagging puts one around the path.
    depth: usize,
    /// Where the path is, and its straight parts.
    at: Option<(f64, f64)>,
    parts: Vec<[(f64, f64); 2]>,
    stroked: Option<Matrix>,
}

/// The lines `ops` (a page's joined operators) draw, in order. A sequence with one of the tags that is anything but one
/// stroke of straight parts isn't one of ours.
pub(super) fn marks(ops: &[Op]) -> Vec<Mark> {
    if !ops.iter().any(|op| Rule::of(op).is_some()) {
        return Vec::new();
    }
    let mut out = Vec::new();
    let (mut ctm, mut saved) = (Matrix::IDENTITY, Vec::new());
    let mut open: Option<Open> = None;
    for (i, op) in ops.iter().enumerate() {
        match op.op.as_slice() {
            b"q" => saved.push(ctm),
            b"Q" => ctm = saved.pop().unwrap_or(ctm),
            b"cm" => {
                if let Some(m) = op.nums::<6>() {
                    ctm = Matrix(m).then(&ctm);
                }
            }
            _ => {}
        }
        if let Some(rule) = Rule::of(op) {
            open = Some(Open { rule, start: i, depth: 0, at: None, parts: Vec::new(), stroked: None });
            continue;
        }
        let Some(own) = &mut open else { continue };
        let drawing = own.stroked.is_none();
        match op.op.as_slice() {
            b"m" | b"l" if drawing => {
                let to = op.nums::<2>().map(|[x, y]| ctm.apply(x, y)).filter(|p| p.0.is_finite() && p.1.is_finite());
                if let (true, Some(from), Some(to)) = (op.is("l"), own.at, to) {
                    own.parts.push([from, to]);
                }
                own.at = to;
            }
            b"S" if drawing && !own.parts.is_empty() => own.stroked = Some(ctm),
            // A redaction cuts a line with a clip of rectangles.
            b"re" | b"W" | b"W*" | b"n" if own.parts.is_empty() => {}
            b"q" | b"Q" | b"cm" | b"G" | b"RG" | b"K" | b"CS" | b"SC" | b"SCN" | b"d" | b"J" | b"w" => {}
            b"BMC" | b"BDC" => own.depth = own.depth.saturating_add(1),
            b"EMC" if own.depth > 0 => own.depth -= 1,
            b"EMC" => {
                if let Some(Open { rule, start, parts, stroked: Some(ctm), .. }) = open.take() {
                    out.push(Mark { rule, ops: start..i + 1, path: start..i + 1, unnamed: false, parts, ctm });
                }
            }
            _ => open = None,
        }
    }
    out
}

/// A straight line, or a filled bar as thin as one, in a path of nothing else.
struct Line {
    ops: Range<usize>,
    path: Range<usize>,
    /// Its ends, half way up its thickness, and how thick it is (user space).
    ends: [(f64, f64); 2],
    thick: f64,
    colour: [f64; 3],
    ctm: Matrix,
}

/// What a page draws with straight lines.
#[derive(Default)]
pub(super) struct Straight {
    lines: Vec<Line>,
    /// The straight parts of every other path, such as the sides of a box.
    sides: Vec<[(f64, f64); 2]>,
}

/// The most lines and sides a page may have for one of them to be looked at.
const MAX_STRAIGHT: usize = 10_000;

/// The most lines one path may have to be taken for lines along the rows of a paragraph.
const MAX_IN_PATH: usize = 200;

/// The colours and the pen paths are painted with, as far as they are looked at here. A pattern is no colour.
#[derive(Clone)]
struct Pen {
    ctm: Matrix,
    width: f64,
    dashed: bool,
    fill: Option<[f64; 3]>,
    stroke: Option<[f64; 3]>,
}

/// One figure of a path.
struct Figure {
    ops: Range<usize>,
    points: Vec<(f64, f64)>,
    closed: bool,
    curved: bool,
}

impl Figure {
    fn sides(&self) -> impl Iterator<Item = [(f64, f64); 2]> {
        let back = self.points.last().zip(self.points.first()).filter(|_| self.closed && self.points.len() > 2).map(|(a, b)| [*a, *b]);
        self.points.windows(2).filter_map(|p| Some([*p.first()?, *p.last()?])).chain(back)
    }

    /// Whether it is as narrow as a table's rule.
    fn narrow(&self) -> bool {
        let reach = |of: fn(&(f64, f64)) -> f64| {
            let (low, high) = self.points.iter().map(of).fold((f64::MAX, f64::MIN), |(low, high), v| (low.min(v), high.max(v)));
            high - low
        };
        reach(|p| p.0).min(reach(|p| p.1)) <= 3.0
    }

    /// The middle line and the thickness of a bar: four corners, or five when it goes back to the first.
    fn bar(&self) -> Option<([(f64, f64); 2], f64)> {
        let (a, b, c, d) = match self.points.as_slice() {
            [a, b, c, d] => (a, b, c, d),
            [a, b, c, d, e] if apart(*a, *e) < 1e-3 => (a, b, c, d),
            _ => return None,
        };
        let middle = |p: &(f64, f64), q: &(f64, f64)| (0.5 * (p.0 + q.0), 0.5 * (p.1 + q.1));
        let (one, other) = (apart(*a, *b), apart(*b, *c));
        let square = (one - apart(*c, *d)).abs() < 1e-3 && (other - apart(*d, *a)).abs() < 1e-3 && (apart(*a, *c) - apart(*b, *d)).abs() < 1e-3;
        square.then(|| if one >= other { ([middle(d, a), middle(b, c)], other) } else { ([middle(a, b), middle(c, d)], one) })
    }
}

fn apart(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// The lines and the straight sides `ops` (a page's joined operators) draw. A drawing of very many has none that are looked at.
pub(super) fn straight(ops: &[Op]) -> Straight {
    let mut out = Straight::default();
    let mut pen = Pen { ctm: Matrix::IDENTITY, width: 1.0, dashed: false, fill: Some([0.0; 3]), stroke: Some([0.0; 3]) };
    let mut saved: Vec<Pen> = Vec::new();
    let mut figures: Vec<Figure> = Vec::new();
    let mut clips = false;
    for (i, op) in ops.iter().enumerate() {
        let point = |at: Option<[f64; 2]>| at.map(|[x, y]| pen.ctm.apply(x, y)).filter(|p| p.0.is_finite() && p.1.is_finite());
        match op.op.as_slice() {
            b"q" => saved.push(pen.clone()),
            b"Q" => pen = saved.pop().unwrap_or(pen),
            b"cm" => {
                if let Some(m) = op.nums::<6>() {
                    pen.ctm = Matrix(m).then(&pen.ctm);
                }
            }
            b"w" => pen.width = op.nums::<1>().map_or(pen.width, |[w]| w),
            b"d" => pen.dashed = op.operands.first().and_then(Object::as_array).is_some_and(|dashes| !dashes.is_empty()),
            b"g" | b"rg" | b"k" | b"cs" | b"sc" | b"scn" => pen.fill = colour_of(op),
            b"G" | b"RG" | b"K" | b"CS" | b"SC" | b"SCN" => pen.stroke = colour_of(op),
            b"m" => {
                if let Some(p) = point(op.nums()) {
                    figures.push(Figure { ops: i..i + 1, points: vec![p], closed: false, curved: false });
                }
            }
            b"re" => {
                if let Some([x, y, w, h]) = op.nums::<4>() {
                    let points = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]].into_iter().filter_map(|p| point(Some(p))).collect();
                    figures.push(Figure { ops: i..i + 1, points, closed: true, curved: false });
                }
            }
            b"l" | b"h" | b"c" | b"v" | b"y" => {
                let Some(figure) = figures.last_mut() else { continue };
                figure.ops.end = i + 1;
                match op.op.as_slice() {
                    b"l" => figure.points.extend(point(op.nums())),
                    b"h" => figure.closed = true,
                    _ => figure.curved = true,
                }
            }
            b"W" | b"W*" => clips = true,
            b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"n" => {
                let figures = std::mem::take(&mut figures);
                let clips = std::mem::take(&mut clips);
                let path = figures.first().map_or(i, |f| f.ops.start)..i + 1;
                let one = |figure: &Figure| {
                    let (ends, thick, colour) = match op.op.as_slice() {
                        b"S" if !pen.dashed && !figure.closed => {
                            let [a, b] = figure.points.as_slice() else { return None };
                            let [m, n, o, p, ..] = pen.ctm.0;
                            ([*a, *b], pen.width * (m * p - n * o).abs().sqrt(), pen.stroke?)
                        }
                        b"f" | b"F" | b"f*" => {
                            let (ends, thick) = figure.bar()?;
                            (ends, thick, pen.fill?)
                        }
                        _ => return None,
                    };
                    (!figure.curved && thick.is_finite() && apart(ends[0], ends[1]) > 2.0 * thick).then(|| {
                        let ops = if figures.len() == 1 { path.clone() } else { figure.ops.clone() };
                        Line { ops, path: path.clone(), ends, thick, colour, ctm: pen.ctm }
                    })
                };
                let lines = if clips || figures.len() > MAX_IN_PATH { None } else { figures.iter().map(one).collect::<Option<Vec<_>>>() };
                match lines {
                    Some(lines) => out.lines.extend(lines),
                    None if op.is("n") => {}
                    // A filled area has no lines around it, but one as thin as a line is one.
                    None => {
                        let filled = matches!(op.op.as_slice(), b"f" | b"F" | b"f*");
                        out.sides.extend(figures.iter().filter(|figure| !filled || figure.narrow()).flat_map(Figure::sides));
                    }
                }
                if out.lines.len().saturating_add(out.sides.len()) > MAX_STRAIGHT {
                    return Straight::default();
                }
            }
            _ => {}
        }
    }
    out
}

/// The colour `op` sets; none for a pattern, and for a colour space until a colour in it is set.
fn colour_of(op: &Op) -> Option<[f64; 3]> {
    let named = op.operands.iter().any(|o| o.as_name().is_some());
    let lower = Op::new(&String::from_utf8_lossy(&op.op).to_lowercase(), op.operands.clone());
    (!named).then(|| super::lines::fill_color(&[lower]))
}

impl Straight {
    pub(super) fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Each line as a mark, whatever it is.
    fn marks(&self) -> impl Iterator<Item = Mark> {
        self.lines.iter().map(|line| line.mark(Rule::Underline))
    }
}

/// Every line `ops` draw that may be along text: those that say so and all others.
pub(super) fn drawn(ops: &[Op]) -> Vec<Mark> {
    let named = marks(ops);
    let others = straight(ops);
    let own = |mark: &Mark| named.iter().any(|m| m.ops.contains(&mark.ops.start));
    let others: Vec<Mark> = others.marks().filter(|mark| !own(mark)).collect();
    named.into_iter().chain(others).collect()
}

/// Where a line of `rule` can be along letters: its height above the baseline, in ems. Underlines are drawn higher or lower
/// by different programs, but above where a table has its rules.
fn heights(rule: Rule) -> std::ops::RangeInclusive<f64> {
    match rule {
        Rule::Underline => -0.32..=-0.03,
        Rule::Strike => 0.15..=0.42,
    }
}

/// How thick a line along letters can be, in ems.
const THICK: std::ops::RangeInclusive<f64> = 0.01..=0.13;

impl Line {
    fn mark(&self, rule: Rule) -> Mark {
        Mark { rule, ops: self.ops.clone(), path: self.path.clone(), unnamed: true, parts: vec![self.ends], ctm: self.ctm }
    }

    /// Where it is along the direction `dir` and across it, when it goes along it.
    fn along(&self, dir: (f64, f64)) -> Option<([f64; 2], f64)> {
        let [a, b] = self.ends.map(|p| to_frame(dir, p));
        ((a.1 - b.1).abs() <= 0.05).then(|| ([a.0.min(b.0), a.0.max(b.0)], 0.5 * (a.1 + b.1)))
    }

    /// What it is to the text of `rows`: a line of one of the two kinds all along its letters, in their colour, from
    /// one letter to another and no longer than they are.
    fn of_text(&self, rows: &[Rows<'_>]) -> Option<(Rule, (f64, f64))> {
        let mut found: Option<(Rule, &Rows<'_>)> = None;
        let mut covered: Vec<&Shown> = Vec::new();
        let (mut size, mut own_colour) = (0.0f64, false);
        for rows in rows {
            let Some(([from, to], across)) = self.along(rows.dir) else { continue };
            for Row { shown: s, base, rise } in rows.near(across) {
                if to <= s.frame[0] || from >= s.frame[2] || !THICK.contains(&(self.thick / s.size)) {
                    continue;
                }
                let at = |height: f64| Rule::ALL.into_iter().find(|rule| heights(*rule).contains(&(height / s.size)));
                let Some(rule) = at(across - base - rise).or_else(|| at(across - base)) else { continue };
                covered.push(s);
                // Spaces that are a piece of their own have the line too, but a line under nothing else is a blank to fill in.
                if blank(s) {
                    continue;
                }
                if found.is_some_and(|(kind, of)| kind != rule || of.dir != rows.dir) {
                    return None;
                }
                found = Some((rule, rows));
                size = size.max(s.size);
                let colour = super::lines::fill_color(&s.state.fill);
                own_colour |= colour.iter().zip(&self.colour).all(|(a, b)| (a - b).abs() < 0.1);
            }
        }
        let (rule, rows) = found.filter(|_| own_colour)?;
        let ([from, to], across) = self.along(rows.dir)?;
        covered.sort_by(|a, b| a.frame[0].total_cmp(&b.frame[0]));
        // The gaps on its way are spaces, and it is no longer than the text.
        let (over, space) = (0.15 * size, 0.7 * size);
        let mut reached = from + over - space;
        for s in &covered {
            if s.frame[0] - reached > space {
                return None;
            }
            reached = reached.max(s.frame[2]);
        }
        if to - reached > over {
            return None;
        }
        // The bar of a fraction is as wide as what is over it, and what is right under it is no wider.
        let under = |Row { shown: s, base, .. }: &Row<'_>| {
            !blank(s) && (0.0..0.97).contains(&((across - base) / s.size)) && s.frame[0] >= from - over && s.frame[2] <= to + over
        };
        (rule == Rule::Strike || !rows.near(across).iter().any(under)).then_some((rule, rows.dir))
    }
}

/// A piece of text with the height of its baseline, without its rise, and the rise.
struct Row<'a> {
    shown: &'a Shown,
    base: f64,
    rise: f64,
}

/// The visible text that runs in one direction, from the lowest baseline up.
struct Rows<'a> {
    dir: (f64, f64),
    rows: Vec<Row<'a>>,
    /// The greatest size and rise among them.
    size: f64,
    rise: f64,
}

impl<'a> Rows<'a> {
    /// Whether a line at `across` that ends at `at` ends between two letters, or beside the text.
    fn between_letters(&self, across: f64, at: f64) -> bool {
        self.near(across).iter().map(|row| row.shown).all(|s| {
            let near = |x: f64| (x - at).abs() <= 0.1 * s.size;
            let along = Rule::ALL.into_iter().any(|rule| heights(rule).contains(&((across - baseline(s).0) / s.size)));
            !along || at < s.frame[0] + s.size * 0.15 || at > s.frame[2] - s.size * 0.15 || cells(s).into_iter().any(|(a, b)| near(a) || near(b))
        })
    }

    /// The text of `shown` by its direction; only so many directions are looked at.
    fn of(shown: &'a [Shown]) -> Vec<Rows<'a>> {
        const MOST: usize = 8;
        let mut out: Vec<Rows<'a>> = Vec::new();
        for s in shown.iter().filter(|s| visible(s)) {
            let dir = direction(&s.tm.then(&s.state.ctm));
            let (base, rise) = baseline(s);
            let at = out.iter().position(|rows| rows.dir == dir).or_else(|| {
                (out.len() < MOST && base.is_finite() && rise.is_finite()).then(|| {
                    out.push(Rows { dir, rows: Vec::new(), size: 0.0, rise: 0.0 });
                    out.len() - 1
                })
            });
            if let Some(rows) = at.and_then(|at| out.get_mut(at)) {
                rows.rows.push(Row { shown: s, base, rise });
                (rows.size, rows.rise) = (rows.size.max(s.size), rows.rise.max(rise.abs()));
            }
        }
        out.iter_mut().for_each(|rows| rows.rows.sort_by(|a, b| a.base.total_cmp(&b.base)));
        out
    }

    /// Those a line at `across` can be along, or right above.
    fn near(&self, across: f64) -> &[Row<'a>] {
        let (low, high) = (across - self.size - self.rise, across + 0.5 * self.size + self.rise);
        let (from, to) = (self.rows.partition_point(|row| row.base < low), self.rows.partition_point(|row| row.base <= high));
        self.rows.get(from..to).unwrap_or_default()
    }
}

/// Whether `s` is drawn along a row.
fn visible(s: &Shown) -> bool {
    s.state.vertical.is_none() && (0..=2).contains(&s.state.render_mode) && s.size > 0.0
}

fn blank(s: &Shown) -> bool {
    s.text.trim().is_empty()
}

/// The underlines and strikethroughs among `straight`, lines that other programs and older versions of this one drew
/// without saying what they are. A rule of a table must never be taken for one, so a line counts only when it is thin, at
/// the height of such a line all along letters of its colour, no longer than they are, and has nothing of a table around it:
/// no side that meets it, no other line at its height that isn't along text, and none beside it as a double line has.
pub(super) fn found_along(straight: &Straight, named: &[Mark], shown: &[Shown]) -> Vec<Mark> {
    let Straight { lines, sides } = straight;
    if lines.is_empty() {
        return Vec::new();
    }
    let rows = Rows::of(shown);
    let own = |line: &Line| named.iter().any(|mark| mark.ops.contains(&line.ops.start));
    let lines: Vec<&Line> = lines.iter().filter(|line| !own(line)).collect();
    let kinds: Vec<Option<(Rule, (f64, f64))>> = lines.iter().map(|line| line.of_text(&rows)).collect();
    let alone = |i: usize| -> Option<Rule> {
        let (line, (rule, dir)) = (lines.get(i)?, (*kinds.get(i)?)?);
        let ([from, to], across) = line.along(dir)?;
        let near = (0.5 * line.thick).max(0.5) + 0.5;
        // A side or a line that starts, ends or goes through where this one is.
        let meets = |ends: &[(f64, f64); 2]| {
            let [a, b] = ends.map(|p| to_frame(dir, p));
            let (low, high) = (a.1.min(b.1), a.1.max(b.1));
            high - low > near && low <= across + near && high >= across - near && a.0.max(b.0) >= from - near && a.0.min(b.0) <= to + near
        };
        let level = |ends: &[(f64, f64); 2]| ends.map(|p| to_frame(dir, p)).iter().all(|p| (p.1 - across).abs() <= 0.5);
        let beside = |j: usize, other: &Line| {
            let own = kinds.get(j).copied().flatten().filter(|(_, of)| *of == dir).map(|(rule, _)| rule);
            let thick = line.thick.max(other.thick);
            let over = |[a, b]: [f64; 2]| b.min(to) - a.max(from) > 3.0 * thick;
            // Another program's double line would come back as a single one.
            own == Some(rule) && other.along(dir).is_some_and(|(ends, at)| over(ends) && (at - across).abs() < 8.0 * thick)
        };
        let table = sides.iter().any(|side| meets(side) || level(side))
            || lines
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .any(|(j, other)| meets(&other.ends) || (level(&other.ends) && kinds.get(j).is_none_or(Option::is_none)) || beside(j, other));
        // Where no other line takes it up, a line along text ends where a letter does.
        let ends_well = |end: f64| {
            let goes_on =
                |other: &Line| other.along(dir).is_some_and(|(ends, _)| ends.iter().any(|at| (at - end).abs() <= 2.0) && level(&other.ends));
            lines.iter().enumerate().any(|(j, other)| j != i && goes_on(other))
                || rows.iter().filter(|rows| rows.dir == dir).all(|rows| rows.between_letters(across, end))
        };
        (!table && ends_well(from) && ends_well(to)).then_some(rule)
    };
    let rules: Vec<Option<Rule>> = (0..lines.len()).map(alone).collect();
    // Of a path with several, all are or none is.
    let whole = |path: &Range<usize>| lines.iter().zip(&rules).filter(|(line, _)| line.path == *path).all(|(_, rule)| rule.is_some());
    lines.iter().zip(&rules).filter_map(|(line, rule)| Some(line.mark((*rule).filter(|_| whole(&line.path))?))).collect()
}

/// Where each character of `s` starts and ends along its baseline (user space): from its glyphs, or, when its text is
/// not what they say (`/ActualText`), from the boxes of its words, or else shared out evenly.
fn cells(s: &Shown) -> Vec<(f64, f64)> {
    let count = s.text.chars().count();
    if s.cells.len() == count {
        let trm = s.tm.then(&s.state.ctm);
        let unit = trm.0[0].hypot(trm.0[1]);
        let start = to_frame(direction(&trm), trm.apply(0.0, s.state.rise)).0;
        return s.cells.iter().map(|(a, b)| (start + a.min(*b) * unit, start + a.max(*b) * unit)).collect();
    }
    let chars: Vec<char> = s.text.chars().collect();
    let words: Vec<Range<usize>> = words(&chars);
    let upright = direction(&s.tm.then(&s.state.ctm)) == (1.0, 0.0);
    let mut out = shares(s.frame[0], s.frame[2], count);
    if upright && words.len() == s.ink.len() {
        for (word, ink) in words.iter().zip(&s.ink) {
            for (slot, cell) in out.iter_mut().skip(word.start).zip(shares(ink[0], ink[2], word.len())) {
                *slot = cell;
            }
        }
        // A space is what is between the words beside it.
        for pair in words.windows(2) {
            if let ([before, after], Some(from)) = (pair, out.get(pair[0].end.saturating_sub(1)).map(|c| c.1)) {
                let to = out.get(after.start).map_or(from, |c| c.0);
                let gap = shares(from, to, after.start - before.end);
                out.iter_mut().skip(before.end).zip(gap).for_each(|(slot, cell)| *slot = cell);
            }
        }
    }
    out
}

/// The words of `chars`, without the space around them.
fn words(chars: &[char]) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for i in chars.iter().enumerate().filter(|(_, c)| !c.is_whitespace()).map(|(i, _)| i) {
        match out.last_mut() {
            Some(word) if word.end == i => word.end = i + 1,
            _ => out.push(i..i + 1),
        }
    }
    out
}

/// `from..to` cut into `count` even parts.
fn shares(from: f64, to: f64, count: usize) -> Vec<(f64, f64)> {
    let each = (to - from) / count.max(1) as f64;
    (0..count).map(|i| (from + each * i as f64, from + each * (i + 1) as f64)).collect()
}

/// The baseline of `s` without its rise, and the rise (user space), across the direction it runs in.
fn baseline(s: &Shown) -> (f64, f64) {
    let trm = s.tm.then(&s.state.ctm);
    let across = |rise: f64| to_frame(direction(&trm), trm.apply(0.0, rise)).1;
    (across(0.0), across(s.state.rise) - across(0.0))
}

/// How far a row is raised from its baselines: as its largest letters are. A superscript has a rise of its own, and the
/// line under it goes on straight; a paragraph that was moved has all of its rows raised.
pub(super) fn row_rise(runs: impl Iterator<Item = (f64, f64)>) -> f64 {
    runs.reduce(|most, run| if run.0 > most.0 { run } else { most }).map_or(0.0, |(_, rise)| rise)
}

/// Tells each piece of text which lines its characters have, and which operators draw them.
pub(super) fn attach(marks: &[Mark], shown: &mut [Shown]) {
    if marks.is_empty() || marks.len().saturating_mul(shown.len()) > MAX_PAIRS {
        return;
    }
    for s in shown.iter_mut().filter(|s| s.state.vertical.is_none()) {
        let dir = direction(&s.tm.then(&s.state.ctm));
        let (across, rise) = baseline(s);
        // The line of a raised letter is where that of the letters around it is, which isn't known here.
        let reach = |off: f64| off.abs() <= 0.05 * s.size || (rise != 0.0 && off.abs() <= 0.75 * s.size);
        let on: Vec<(&Mark, f64, f64)> = marks
            .iter()
            .flat_map(|mark| mark.parts.iter().map(move |part| (mark, part)))
            .filter_map(|(mark, part)| {
                let [a, b] = part.map(|p| to_frame(dir, p));
                let height = across + rise + mark.rule.height() * s.size;
                let along = if mark.unnamed {
                    let at = |p: (f64, f64)| [across, across + rise].iter().any(|base| heights(mark.rule).contains(&((p.1 - base) / s.size)));
                    visible(s) && at(a) && at(b)
                } else {
                    reach(a.1 - height) && reach(b.1 - height)
                };
                (along && a.0.min(b.0) < s.frame[2] && a.0.max(b.0) > s.frame[0]).then(|| (mark, a.0.min(b.0), a.0.max(b.0)))
            })
            .collect();
        if on.is_empty() {
            continue;
        }
        s.decor = cells(s)
            .into_iter()
            .map(|(from, to)| {
                let middle = 0.5 * (from + to);
                let under = |rule: Rule| on.iter().any(|(mark, a, b)| mark.rule == rule && *a <= middle && middle <= *b);
                Decor { underline: under(Rule::Underline), strike: under(Rule::Strike) }
            })
            .collect();
        s.marks = on.iter().map(|(mark, ..)| mark.ops.clone()).collect();
        s.marks.dedup();
    }
}

/// `added` characters with the lines `more` put after the `had` characters with the lines `decor`; either is empty when
/// none has any.
pub(super) fn append(decor: &mut Vec<Decor>, had: usize, more: &[Decor], added: usize) {
    if decor.is_empty() && more.is_empty() {
        return;
    }
    decor.resize(had, Decor::default());
    decor.extend(more.iter().copied().chain(std::iter::repeat(Decor::default())).take(added));
}

/// The lines a space read between two pieces of text has: those of both sides.
pub(super) fn between(before: &[Decor], after: &[Decor]) -> Option<Decor> {
    Some(before.last()?.both(*after.first()?)).filter(|d| d.any())
}

/// `decor`, where the characters `from` says are none of the text's are spaces put between two of them: those have the lines
/// of both.
pub(super) fn bridged(mut decor: Vec<Decor>, from: &[Option<usize>]) -> Vec<Decor> {
    // What the next character of the text has, seen from each.
    let mut next = Decor::default();
    let mut after = Vec::with_capacity(decor.len());
    for (own, from) in decor.iter().zip(from).rev() {
        after.push(next);
        next = if from.is_some() { *own } else { next };
    }
    let mut before = Decor::default();
    for ((own, from), after) in decor.iter_mut().zip(from).zip(after.into_iter().rev()) {
        if from.is_none() {
            *own = before.both(after);
        }
        before = *own;
    }
    decor
}

/// The lines of a text put into another order: those all of it had.
pub(super) fn reordered(decor: &mut [Decor]) {
    if let Some(all) = decor.iter().copied().reduce(Decor::both) {
        decor.fill(all);
    }
}

/// `decor`, one for each character of `text`, as the byte ranges that have any.
pub(super) fn ranges(text: &str, decor: &[Decor]) -> Vec<(Range<usize>, Decor)> {
    let mut out: Vec<(Range<usize>, Decor)> = Vec::new();
    for ((at, c), decor) in text.char_indices().zip(decor).filter(|(_, d)| d.any()) {
        let end = at + c.len_utf8();
        match out.last_mut() {
            Some((range, last)) if range.end == at && last == decor => range.end = end,
            _ => out.push((at..end, *decor)),
        }
    }
    out
}

/// One for each character of `text`, from the byte ranges that have lines.
fn each(text: &str, ranges: &[(Range<usize>, Decor)]) -> Vec<Decor> {
    let mut ranges = ranges.iter().peekable();
    text.char_indices()
        .map(|(at, _)| {
            while ranges.next_if(|(range, _)| range.end <= at).is_some() {}
            ranges.peek().filter(|(range, _)| range.contains(&at)).map_or(Decor::default(), |(_, decor)| *decor)
        })
        .collect()
}

/// The lines each character of `draft` has: a character the paragraph had keeps its own, and one typed gets those of
/// the character before it.
pub(super) fn kept(block: &TextBlock, draft: &str) -> Vec<Decor> {
    if block.decor.is_empty() {
        return vec![Decor::default(); draft.chars().count()];
    }
    follow(&block.editor_text, draft, &each(&block.editor_text, &block.decor))
}

/// `decor`, one for each character of `old`, for the characters of `new`, which `old` became.
pub(super) fn follow(old: &str, new: &str, decor: &[Decor]) -> Vec<Decor> {
    let (a, b): (Vec<char>, Vec<char>) = (old.chars().collect(), new.chars().collect());
    // The same text with its breaks written another way.
    if a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| a == b || a.is_whitespace() && b.is_whitespace()) {
        return decor.to_vec();
    }
    if decor.iter().all(|d| Some(d) == decor.first()) {
        return vec![decor.first().copied().unwrap_or_default(); b.len()];
    }
    // A word typed over another gets the lines that one had.
    aligned(&a, &b, (decor, Decor::default()), true)
}

/// The lines each character of `draft` gets: its own ([`kept`]), but for what `style` asks.
pub(super) fn wanted(block: &TextBlock, draft: &str, style: &BlockStyle) -> Vec<Decor> {
    let mut out = kept(block, draft);
    let set = |d: &mut Decor, underline: Option<bool>, strike: Option<bool>| {
        d.underline = underline.unwrap_or(d.underline);
        d.strike = strike.unwrap_or(d.strike);
    };
    out.iter_mut().for_each(|d| set(d, style.underline, style.strike));
    for range in style.ranges.iter().filter(|r| r.underline.is_some() || r.strike.is_some()) {
        for (d, _) in out.iter_mut().zip(draft.char_indices()).filter(|(_, (at, _))| range.range.contains(at)) {
            set(d, range.underline, range.strike);
        }
    }
    out
}

/// `style` without what it says of the lines.
pub(super) fn without(style: &BlockStyle) -> BlockStyle {
    let mut rest = BlockStyle { underline: None, strike: None, ..style.clone() };
    rest.ranges.iter_mut().for_each(|range| (range.underline, range.strike) = (None, None));
    rest.ranges.retain(|range| !range.is_plain());
    rest
}

/// Some characters of a row, where they are drawn.
pub(super) struct Span<'a> {
    /// Their indexes in the row.
    pub(super) chars: Range<usize>,
    /// Along the baseline (user space).
    pub(super) from: f64,
    pub(super) to: f64,
    /// How many rows further down than the text it is shown with.
    pub(super) row: usize,
    /// The text they are part of, or are drawn like.
    pub(super) shown: &'a Shown,
}

/// Where the characters of row `row` of `block` are. `None` when they can't be told apart where `decor` wants some of
/// them to have lines and others not.
pub(super) fn spans<'a>(
    block: &TextBlock,
    row: usize,
    lines: &[super::TextLine],
    shown: &std::collections::HashMap<usize, &'a Shown>,
    decor: &[Decor],
) -> Option<Vec<Span<'a>>> {
    let members = block.rows.get(row)?;
    let row_start = block.editor_text.split('\n').take(row).map(|r| r.len() + 1).sum::<usize>();
    let mut out = Vec::new();
    for (range, index) in block.spans.iter().filter(|(_, index)| members.contains(index)) {
        let start = block.editor_text.get(row_start..range.start)?.chars().count();
        let text: Vec<char> = block.editor_text.get(range.clone())?.chars().collect();
        let own: Vec<&'a Shown> = lines.get(*index)?.ops.iter().filter_map(|op| shown.get(op).copied()).collect();
        if own.is_empty() || own.iter().any(|s| s.state.vertical.is_some()) {
            return None;
        }
        let first = out.len();
        let mut at = 0;
        let told = own.iter().all(|s| {
            s.text.chars().zip(cells(s)).all(|(c, (from, to))| {
                // A space the reader put between two pieces isn't in either.
                if text.get(at) == Some(&' ') && c != ' ' {
                    at += 1;
                }
                let here = text.get(at) == Some(&c);
                if here {
                    out.push(Span { chars: start + at..start + at + 1, from, to, row: 0, shown: s });
                    at += 1;
                }
                // A space at the end of a piece whose next one starts with a word may be left out of the text.
                here || c.is_whitespace()
            })
        });
        if told && text.get(at..)?.iter().all(|c| c.is_whitespace()) {
            continue;
        }
        // Text in another order than it is drawn in: all of it or nothing.
        out.truncate(first);
        let all = decor.get(start..start + text.len())?;
        if all.iter().any(|d| Some(d) != all.first()) {
            return None;
        }
        let ends = own.iter().map(|s| (s.frame[0], s.frame[2])).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
        out.push(Span { chars: start..start + text.len(), from: ends.0, to: ends.1, row: 0, shown: own[0] });
    }
    Some(out)
}

/// Draws the lines `decor` gives the characters of a row, which are at `spans`, in the space `ctm`. `step` is from one
/// row down to the next.
pub(super) fn row_ops(spans: &[Span<'_>], decor: &[Decor], step: f64, ctm: &Matrix) -> Option<Vec<Op>> {
    let mut out = Vec::new();
    let raised = row_rise(spans.iter().map(|span| (span.shown.size, baseline(span.shown).1)));
    for rule in Rule::ALL {
        let on = |i: usize| decor.get(i).is_some_and(|d| d.has(rule));
        let mut runs: Vec<(f64, f64, usize, &Span<'_>)> = Vec::new();
        for span in spans.iter().filter(|span| on(span.chars.start)) {
            let joined = runs.last_mut().filter(|(.., end, last)| {
                last.row == span.row && alike(last.shown, span.shown) && *end <= span.chars.start && (*end..span.chars.start).all(on)
            });
            match joined {
                Some((from, to, end, _)) => (*from, *to, *end) = (from.min(span.from), to.max(span.to), span.chars.end),
                None => runs.push((span.from, span.to, span.chars.end, span)),
            }
        }
        for (from, to, _, span) in runs.into_iter().filter(|(from, to, ..)| to > from) {
            out.extend(stretch_ops(rule, (from, to), raised - step * span.row as f64, span.shown, ctm)?);
        }
    }
    Some(out)
}

/// Whether one line can go along both: their size, colour and baseline are the same.
fn alike(a: &Shown, b: &Shown) -> bool {
    let same_fill =
        || a.state.fill.len() == b.state.fill.len() && a.state.fill.iter().zip(&b.state.fill).all(|(a, b)| a.op == b.op && a.operands == b.operands);
    std::ptr::eq(a, b) || ((a.size - b.size).abs() < 0.01 && (baseline(a).0 - baseline(b).0).abs() < 0.01 && same_fill())
}

/// Draws `rule` from `along.0` to `along.1`, `above` the baseline of `s` (all user space), in the space `ctm`.
fn stretch_ops(rule: Rule, along: (f64, f64), above: f64, s: &Shown, ctm: &Matrix) -> Option<Vec<Op>> {
    let (dx, dy) = direction(&s.tm.then(&s.state.ctm));
    let back = ctm.invert()?;
    let across = baseline(s).0 + above;
    let user = |along: f64, across: f64| back.apply(along * dx - across * dy, along * dy + across * dx);
    let (from, to, em) = (user(along.0, across), user(along.1, across), user(along.0, across + s.size));
    let up = (em.0 - from.0, em.1 - from.1);
    let stretch = Stretch { from, to, up, em: up.0.hypot(up.1) };
    [from.0, from.1, to.0, to.1, up.0, up.1].iter().all(|v| v.is_finite()).then(|| rule_ops(rule, &stretch, &stroke_of(&s.state.fill)))
}

/// The operators that move `mark` by `by` (user space): those of its path, by their index.
pub(super) fn moved(mark: &Mark, ops: &[Op], by: [f64; 2]) -> Option<Vec<(usize, Op)>> {
    let [a, b, c, d, _, _] = mark.ctm.0;
    let (dx, dy) = Matrix([a, b, c, d, 0.0, 0.0]).invert()?.apply(by[0], by[1]);
    let shifted = |i: usize, op: &Op| -> Option<(usize, Op)> {
        let real = |values: &[f64]| values.iter().map(|v| Object::Real(*v)).collect::<Vec<_>>();
        Some(match op.op.as_slice() {
            b"re" => (i, Op::new("re", op.nums::<4>().map(|[x, y, w, h]| real(&[x + dx, y + dy, w, h]))?)),
            b"m" => (i, Op::new("m", op.nums::<2>().map(|[x, y]| real(&[x + dx, y + dy]))?)),
            _ => (i, Op::new("l", op.nums::<2>().map(|[x, y]| real(&[x + dx, y + dy]))?)),
        })
    };
    let path = mark.ops.clone().filter_map(|i| ops.get(i).filter(|op| op.is("m") || op.is("l") || op.is("re")).map(|op| (i, op)));
    path.map(|(i, op)| shifted(i, op)).collect()
}
