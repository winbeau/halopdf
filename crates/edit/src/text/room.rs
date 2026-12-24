//! Making room for a paragraph that got longer: what stands below it on the page goes down, with the pictures, the rules and
//! the links among it. It is done only where it can be told what goes along; otherwise nothing changes, and the reason is given.

use std::collections::{HashMap, HashSet};

use halopdf_content::Matrix;

use super::blocks::TextBlock;
use super::interp::{Carry, Shown, interpret, union};
use super::lines::{ContentStream, Read, content_streams, joined, page_dict, rewritten_contents, splice, text_lines};
use super::regions::group_blocks;
use super::rewrite::moved_show;
use super::{Dict, Document, EditError, Object, Op};

/// The space at the end of a page that is kept free, in points, and where its footer stands.
const MARGIN: f64 = 36.0;
const FOOTER: f64 = 62.0;

fn refused(why: &str) -> EditError {
    EditError::Invalid(why.into())
}

/// Something the page paints.
struct Painted {
    /// The operators that draw it, from the first to the last.
    ops: std::ops::RangeInclusive<usize>,
    /// Where it is (user space).
    rect: [f64; 4],
    /// It is text of this size.
    size: Option<f64>,
    ctm: Matrix,
}

/// A clip that is set, by the operators of its path.
struct Clip {
    ops: std::ops::RangeInclusive<usize>,
    rect: [f64; 4],
    ctm: Matrix,
}

/// A paragraph that things below give way to.
struct Above {
    /// Where it ended before it got longer, or begins when it goes down as well, and its sides.
    line: f64,
    span: [f64; 2],
    /// The operators that draw it, with the lines along its text; none when it goes down as well.
    ops: HashSet<usize>,
}

impl Above {
    /// Paragraph `block` of `page`, which got `owed` points longer without room made for that.
    fn of(doc: &Document, page: usize, block: usize, owed: f64) -> Result<Self, EditError> {
        let lines = text_lines(doc, page)?;
        let own: TextBlock = group_blocks(&lines).into_iter().nth(block).ok_or_else(|| refused("the paragraph no longer exists"))?;
        let rows = own.lines.iter().filter_map(|i| lines.get(*i));
        let ops = rows.flat_map(|line| line.ops.iter().copied().chain(line.marks.iter().cloned().flatten())).collect();
        Ok(Above { line: own.rect[1] + owed, span: [own.rect[0], own.rect[2]], ops })
    }

    /// `painted` without the paragraph itself.
    fn others(&self, painted: Vec<Painted>) -> Vec<Painted> {
        painted.into_iter().filter(|p| !p.ops.clone().any(|op| self.ops.contains(&op))).collect()
    }
}

/// How far under the end of paragraph `block` of `page` the next thing is, by where the paragraph would end were it `owed` points
/// shorter. `None` when nothing is under it.
pub fn space_below(doc: &Document, page: usize, block: usize, owed: f64) -> Result<Option<f64>, EditError> {
    let above = Above::of(doc, page, block, owed)?;
    let p = page_dict(doc, page)?;
    let resources = p.dict.get(b"Resources").and_then(|r| doc.dict(r)).unwrap_or_default();
    let ops = joined(&content_streams(doc, &p.dict)?).parse().ops;
    let shown = interpret(doc, &ops, &resources, &mut HashMap::new(), &mut Carry::new(), None, None)?;
    let (painted, _) = inventory(doc, &ops, &resources, &shown)?;
    let under = |p: &&Painted| p.rect[3] <= above.line + slack(p) && p.rect[2] > above.span[0] + TOUCH && p.rect[0] < above.span[1] - TOUCH;
    let tops = above.others(painted);
    Ok(tops.iter().filter(under).map(|p| above.line - p.rect[3]).reduce(f64::min))
}

/// Moves paragraph `block` of `page` down by `by` with all that is below it, for letters that reach up over what stands above it.
pub fn move_down(doc: &mut Document, page: usize, block: usize, by: f64) -> Result<(), EditError> {
    let own = super::text_blocks(doc, page)?.into_iter().nth(block).ok_or_else(|| refused("the paragraph no longer exists"))?;
    go_down(doc, page, Above { line: own.rect[3], span: [own.rect[0], own.rect[2]], ops: HashSet::new() }, by)
}

/// Moves what is below paragraph `block` of `page` down by `by`: all that is under it, and under that in turn. The footer stays.
/// The paragraph may have got `owed` points longer already, over what goes down now.
pub fn make_room(doc: &mut Document, page: usize, block: usize, by: f64, owed: f64) -> Result<(), EditError> {
    let above = Above::of(doc, page, block, owed)?;
    go_down(doc, page, above, by)
}

fn go_down(doc: &mut Document, page: usize, above: Above, by: f64) -> Result<(), EditError> {
    let (line, span) = (above.line, above.span);
    if !(by.is_finite() && line.is_finite() && by > 0.0) {
        return Ok(());
    }
    let p = page_dict(doc, page)?;
    if p.rotation(doc) != 0 {
        return Err(refused("what is below can't be moved on a page that is turned"));
    }
    let crop = p.crop(doc);
    let resources = p.dict.get(b"Resources").and_then(|r| doc.dict(r)).unwrap_or_default();
    let streams: Vec<ContentStream> = content_streams(doc, &p.dict)?;
    if streams.iter().any(|s| s.read != Read::Whole) {
        return Err(refused("part of the page can't be read, so what is below can't be moved"));
    }
    let pieces = joined(&streams);
    let ops = pieces.parse().ops;
    let shown = interpret(doc, &ops, &resources, &mut HashMap::new(), &mut Carry::new(), None, None)?;
    let (painted, clips) = inventory(doc, &ops, &resources, &shown)?;
    let painted = above.others(painted);
    let moved = below(&painted, line, span, crop)?;
    // The paragraph itself stays above the footer, and on the page.
    let foot = |(i, p): &(usize, &Painted)| {
        !moved.contains(i) && p.rect[3] <= (crop[1] + FOOTER).min(line) && p.rect[2] > span[0] + TOUCH && p.rect[0] < span[1] - TOUCH
    };
    let end = painted.iter().enumerate().filter(foot).map(|(_, p)| p.rect[3]).fold(crop[1], f64::max);
    if line - by < end - 0.5 && line >= end {
        return Err(refused("there isn't enough room at the end of the page for what is below"));
    }
    let Some(all) = moved.iter().filter_map(|i| painted.get(*i)).map(|p| p.rect).reduce(union) else { return Ok(()) };
    let footer = painted.iter().enumerate().filter(|(i, p)| !moved.contains(i) && p.rect[3] <= crop[1] + FOOTER && p.rect[3] < all[1]);
    let floor = footer.map(|(_, p)| p.rect[3] + 6.0).fold(crop[1] + MARGIN, f64::max).min(all[1]);
    if all[1] - by < floor - 0.5 {
        return Err(refused("there isn't enough room at the end of the page for what is below"));
    }
    let by_op: HashMap<usize, &Shown> = shown.iter().map(|s| (s.op, s)).collect();
    let mut edits: HashMap<usize, (Vec<Op>, bool)> = HashMap::new();
    for item in moved.iter().filter_map(|i| painted.get(*i)) {
        let (first, last) = (*item.ops.start(), *item.ops.end());
        if item.size.is_some() {
            let s = by_op.get(&first).ok_or_else(|| refused("what is below has text that can't be moved"))?;
            edits.insert(first, (moved_show(s, &ops, [0.0, -by])?, false));
            continue;
        }
        let (dx, dy) = local(&item.ctm, by)?;
        // The group ends before anything else is drawn, so only this is moved.
        let mut open = vec![Op::new("q", Vec::new()), Op::new("cm", [1.0, 0.0, 0.0, 1.0, dx, dy].map(Object::Real).to_vec())];
        let end = ops.get(last).cloned().ok_or_else(|| refused("the page's content changed"))?;
        if first == last {
            open.extend([end, Op::new("Q", Vec::new())]);
            edits.insert(first, (open, false));
        } else {
            edits.insert(first, (open, true));
            edits.insert(last, (vec![end, Op::new("Q", Vec::new())], false));
        }
    }
    for clip in &clips {
        let holds =
            |rect: &[f64; 4]| rect[1] >= clip.rect[1] - 0.5 && rect[3] <= clip.rect[3] + 0.5 && rect[0] < clip.rect[2] && rect[2] > clip.rect[0];
        let inside: Vec<bool> =
            painted.iter().enumerate().filter(|(_, p)| p.ops.start() > clip.ops.end() && holds(&p.rect)).map(|(i, _)| moved.contains(&i)).collect();
        if clip.rect[3] <= line + 1.0 && inside.iter().any(|moved| *moved) {
            for i in clip.ops.clone() {
                if let Some(op) = ops.get(i).and_then(|op| shifted(op, &clip.ctm, by)) {
                    edits.insert(i, (vec![op], false));
                }
            }
        } else if inside.iter().any(|moved| *moved) && all[1] - by < clip.rect[1] - 0.5 && clip.rect[1] > crop[1] + 0.5 {
            return Err(refused("what is below is cut off at an edge that would hide it further down"));
        }
    }
    let data = splice(&pieces, &ops, |i| edits.remove(&i).unwrap_or((Vec::new(), true)));
    let mut trial = doc.clone();
    let contents = rewritten_contents(&mut trial, &streams, data)?;
    trial.update_dict(p.obj, |d| d.set(b"Contents".to_vec(), contents))?;
    move_annotations(&mut trial, &p.dict, line, by, [all[0].min(span[0]), all[2].max(span[1])])?;
    *doc = trial;
    Ok(())
}

/// Whether rows of text in `rows` lie over a picture, a rule or a fill of `page` that the rows in `were` didn't lie over.
pub(super) fn over_drawings(doc: &Document, page: usize, were: &[[f64; 4]], rows: &[[f64; 4]]) -> Result<bool, EditError> {
    let p = page_dict(doc, page)?;
    let resources = p.dict.get(b"Resources").and_then(|r| doc.dict(r)).unwrap_or_default();
    let ops = joined(&content_streams(doc, &p.dict)?).parse().ops;
    let shown = interpret(doc, &ops, &resources, &mut HashMap::new(), &mut Carry::new(), None, None)?;
    let (painted, _) = inventory(doc, &ops, &resources, &shown)?;
    // To where its letters reach, not to the row below.
    let covers = |row: &[f64; 4], other: &[f64; 4]| {
        let less = 0.15 * (row[3] - row[1]);
        row[2].min(other[2]) - row[0].max(other[0]) > 1.0 && other[1] < row[3] - less && other[3] > row[1] + less
    };
    let new = |p: &Painted| rows.iter().any(|row| covers(row, &p.rect)) && !were.iter().any(|row| covers(row, &p.rect));
    Ok(painted.iter().filter(|p| p.size.is_none()).any(new))
}

/// What the page paints and the clips it sets.
fn inventory(doc: &Document, ops: &[Op], resources: &Dict, shown: &[Shown]) -> Result<(Vec<Painted>, Vec<Clip>), EditError> {
    const MOST: usize = 8_000;
    let by_op: HashMap<usize, &Shown> = shown.iter().map(|s| (s.op, s)).collect();
    let objects = resources.get(b"XObject").and_then(|x| doc.dict(x)).unwrap_or_default();
    let (mut painted, mut clips): (Vec<Painted>, Vec<Clip>) = (Vec::new(), Vec::new());
    let mut ctm = Matrix::IDENTITY;
    let mut saved = Vec::new();
    // The path being built: where it begins, its box, and whether it is a clip too.
    let mut path: Option<(usize, Option<[f64; 4]>)> = None;
    let mut clips_to = false;
    let mut width = 1.0;
    for (i, op) in ops.iter().enumerate() {
        if painted.len() > MOST {
            return Err(refused("the page has too much on it to move what is below"));
        }
        match op.op.as_slice() {
            b"q" => saved.push((ctm, width)),
            b"Q" => (ctm, width) = saved.pop().unwrap_or((ctm, width)),
            b"cm" => ctm = op.nums::<6>().map_or(ctm, |m| Matrix(m).then(&ctm)),
            b"w" => width = op.num(0).unwrap_or(width),
            b"re" | b"m" | b"l" | b"c" | b"v" | b"y" => {
                let (_, rect) = path.get_or_insert((i, None));
                for (x, y) in points(op) {
                    let (x, y) = ctm.apply(x, y);
                    *rect = Some(rect.map_or([x, y, x, y], |r| union(r, [x, y, x, y])));
                }
            }
            b"W" | b"W*" => clips_to = true,
            b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"S" | b"s" | b"n" => {
                let clip = std::mem::take(&mut clips_to);
                let Some((first, Some(rect))) = path.take() else { continue };
                if clip {
                    if !op.is("n") {
                        return Err(refused("a shape on the page also cuts off what is drawn after it, so what is below can't be moved"));
                    }
                    clips.push(Clip { ops: first..=i, rect, ctm });
                } else if !op.is("n") {
                    let half = if matches!(op.op.as_slice(), b"f" | b"F" | b"f*") { 0.0 } else { 0.5 * width * ctm.0[0].hypot(ctm.0[1]) };
                    painted.push(Painted { ops: first..=i, rect: [rect[0] - half, rect[1] - half, rect[2] + half, rect[3] + half], size: None, ctm });
                }
            }
            b"Do" => {
                let form = op.name(0).and_then(|name| objects.get(name)).map(|o| doc.resolve(o));
                let dict = match form.as_deref() {
                    Some(Object::Stream(stream)) => stream.dict.clone(),
                    _ => Dict::new(),
                };
                let rect = if dict.name(b"Subtype") == Some(b"Form") {
                    let nums = |key: &[u8]| {
                        dict.get(key)
                            .and_then(|o| doc.resolve(o).as_array().map(|a| a.iter().filter_map(|v| doc.resolve(v).as_f64()).collect::<Vec<_>>()))
                    };
                    let own = nums(b"Matrix").and_then(|m| <[f64; 6]>::try_from(m).ok()).map_or(ctm, |m| Matrix(m).then(&ctm));
                    let sides = nums(b"BBox").and_then(|b| <[f64; 4]>::try_from(b).ok());
                    boxed(&own, sides.ok_or_else(|| refused("artwork on the page has no size, so what is below can't be moved"))?)
                } else {
                    boxed(&ctm, [0.0, 0.0, 1.0, 1.0])
                };
                painted.push(Painted { ops: i..=i, rect, size: None, ctm });
            }
            b"sh" => return Err(refused("a shading fills part of the page, so what is below can't be moved")),
            _ if op.inline.is_some() => painted.push(Painted { ops: i..=i, rect: boxed(&ctm, [0.0, 0.0, 1.0, 1.0]), size: None, ctm }),
            _ => {
                if let Some(s) = by_op.get(&i).filter(|s| !s.text.trim().is_empty()) {
                    if s.state.vertical.is_some() || s.state.render_mode >= 4 {
                        return Err(refused("what is below has text that can't be moved"));
                    }
                    // To the height of its capitals: rows may be set close.
                    let rect = [s.rect[0], s.rect[1], s.rect[2], s.rect[3].min(s.baseline + 0.75 * s.size)];
                    painted.push(Painted { ops: i..=i, rect: if rect[3] > rect[1] { rect } else { s.rect }, size: Some(s.size), ctm });
                }
            }
        }
    }
    Ok((painted, clips))
}

/// The points that path operator `op` names.
fn points(op: &Op) -> Vec<(f64, f64)> {
    let nums: Vec<f64> = (0..op.operands.len()).filter_map(|i| op.num(i)).collect();
    match (op.op.as_slice(), nums.as_slice()) {
        (b"re", [x, y, w, h]) => vec![(*x, *y), (x + w, y + h), (x + w, *y), (*x, y + h)],
        (_, nums) => nums.as_chunks::<2>().0.iter().map(|[x, y]| (*x, *y)).collect(),
    }
}

fn boxed(ctm: &Matrix, [x0, y0, x1, y1]: [f64; 4]) -> [f64; 4] {
    let corner = |(x, y): (f64, f64)| {
        let (x, y) = ctm.apply(x, y);
        [x, y, x, y]
    };
    let first = corner((x0, y0));
    [(x1, y0), (x0, y1), (x1, y1)].map(corner).into_iter().fold(first, union)
}

/// How far two boxes may cover each other that only touch.
const TOUCH: f64 = 1.0;

/// How far `p` may reach over a line that it is still under.
fn slack(p: &Painted) -> f64 {
    p.size.map_or(TOUCH, |size| 0.3 * size)
}

/// Which of `painted` go down: those below `line` under `span`, and under one another, with what is drawn up against them, as the
/// cells and borders of a table are. What reaches across the line there stays when it is the page's background; anything else is
/// a reason not to.
fn below(painted: &[Painted], line: f64, span: [f64; 2], crop: [f64; 4]) -> Result<HashSet<usize>, EditError> {
    let (wide, high) = (crop[2] - crop[0], crop[3] - crop[1]);
    // A border stands right at the edge of what it is the border of.
    let under = |rect: &[f64; 4], span: [f64; 2]| {
        let inside = if rect[2] - rect[0] < 3.0 { -TOUCH } else { TOUCH };
        rect[2] > span[0] + inside && rect[0] < span[1] - inside
    };
    let touching = |a: &[f64; 4], b: &[f64; 4]| a[0] < b[2] + TOUCH && b[0] < a[2] + TOUCH && a[1] < b[3] + TOUCH && b[1] < a[3] + TOUCH;
    let candidates: Vec<usize> = (0..painted.len())
        .filter(|i| painted.get(*i).is_some_and(|p| p.rect[3] <= line + slack(p) && p.rect[3] > crop[1] + FOOTER && p.rect[1] < p.rect[3] + TOUCH))
        .collect();
    let own = span;
    let mut span = span;
    let mut moved: HashSet<usize> = HashSet::new();
    // What is drawn that was found last: what else touches it goes along.
    let mut drawn: Vec<[f64; 4]> = Vec::new();
    loop {
        let goes = |p: &Painted| under(&p.rect, span) || p.size.is_none() && drawn.iter().any(|other| touching(other, &p.rect));
        let more: Vec<usize> = candidates.iter().copied().filter(|i| !moved.contains(i) && painted.get(*i).is_some_and(goes)).collect();
        if more.is_empty() {
            break;
        }
        drawn = more.iter().filter_map(|i| painted.get(*i)).filter(|p| p.size.is_none()).map(|p| p.rect).collect();
        for i in more {
            moved.insert(i);
            span = painted.get(i).map_or(span, |p| [span[0].min(p.rect[0]), span[1].max(p.rect[2])]);
        }
    }
    let stays: Vec<&Painted> = painted.iter().enumerate().filter(|(i, _)| !moved.contains(i)).map(|(_, p)| p).collect();
    let drawn: Vec<&[f64; 4]> = moved.iter().filter_map(|i| painted.get(*i)).filter(|p| p.size.is_none()).map(|p| &p.rect).collect();
    for p in &stays {
        let background = p.rect[2] - p.rect[0] > 0.9 * wide && p.rect[3] - p.rect[1] > 0.9 * high;
        let across = p.rect[3] > line + slack(p) && p.rect[1] < line - slack(p).max(3.0);
        let attached = || p.size.is_none() && drawn.iter().any(|other| touching(other, &p.rect));
        if across && !background && (under(&p.rect, span) || attached()) {
            return Err(refused("something on the page reaches from beside the paragraph to what is below it, so that can't be moved by itself"));
        }
    }
    // A column beside it would be torn apart where text of it stays right above some that moves.
    for p in moved.iter().filter_map(|i| painted.get(*i)).filter(|p| !under(&p.rect, own)) {
        let Some(size) = p.size else { continue };
        let above = |other: &&&Painted| other.size.is_some() && under(&other.rect, [p.rect[0], p.rect[2]]);
        if stays.iter().filter(above).any(|other| (-0.3 * size..0.9 * size).contains(&(other.rect[1] - p.rect[3]))) {
            return Err(refused("the text beside it goes on below, so what is below can't be moved by itself"));
        }
    }
    Ok(moved)
}

/// How far `by` down the page is where `ctm` holds.
fn local(ctm: &Matrix, by: f64) -> Result<(f64, f64), EditError> {
    let [a, b, c, d, _, _] = ctm.0;
    let back = Matrix([a, b, c, d, 0.0, 0.0]).invert().ok_or_else(|| refused("something in what is below has no area and can't be moved"))?;
    Ok(back.apply(0.0, -by))
}

/// Path operator `op` with its points `by` further down the page.
fn shifted(op: &Op, ctm: &Matrix, by: f64) -> Option<Op> {
    let (dx, dy) = local(ctm, by).ok()?;
    let nums: Vec<f64> = (0..op.operands.len()).filter_map(|i| op.num(i)).collect();
    let real = |values: Vec<f64>| values.into_iter().map(Object::Real).collect::<Vec<_>>();
    match (op.op.as_slice(), nums.as_slice()) {
        (b"re", [x, y, w, h]) => Some(Op::new("re", real(vec![x + dx, y + dy, *w, *h]))),
        (b"m" | b"l" | b"c" | b"v" | b"y", nums) => {
            let moved = nums.as_chunks::<2>().0.iter().flat_map(|[x, y]| [x + dx, y + dy]).collect();
            Some(Op { operands: real(moved), ..op.clone() })
        }
        _ => None,
    }
}

/// Moves the links, notes and fields of `page` that are below `line` between the sides `span` down by `by`.
fn move_annotations(doc: &mut Document, page: &Dict, line: f64, by: f64, span: [f64; 2]) -> Result<(), EditError> {
    let list = page.get(b"Annots").and_then(|a| doc.resolve(a).as_array().cloned()).unwrap_or_default();
    for item in list {
        let Some(own) = item.as_ref() else { continue };
        let Some(dict) = doc.dict(&item) else { continue };
        let numbers =
            |doc: &Document, value: &Object| -> Option<Vec<f64>> { doc.resolve(value).as_array()?.iter().map(|v| doc.resolve(v).as_f64()).collect() };
        let Some([x0, y0, x1, y1]) = dict.get(b"Rect").and_then(|r| numbers(doc, r)).and_then(|r| <[f64; 4]>::try_from(r).ok()) else { continue };
        if y0.max(y1) > line + 3.0 || x0.max(x1) < span[0] || x0.min(x1) > span[1] {
            continue;
        }
        let down = |doc: &Document, value: &Object| -> Option<Object> {
            let moved = |(i, v): (usize, f64)| Object::Real(if i % 2 == 1 { v - by } else { v });
            Some(Object::Array(numbers(doc, value)?.into_iter().enumerate().map(moved).collect()))
        };
        let mut changes: Vec<(&[u8], Object)> = Vec::new();
        for key in [b"Rect".as_slice(), b"QuadPoints", b"Vertices", b"L", b"CL"] {
            changes.extend(dict.get(key).and_then(|value| down(doc, value)).map(|value| (key, value)));
        }
        if let Some(strokes) = dict.get(b"InkList").and_then(|list| doc.resolve(list).as_array().cloned()) {
            changes.push((b"InkList", Object::Array(strokes.iter().filter_map(|stroke| down(doc, stroke)).collect())));
        }
        doc.update_dict(own, |d| changes.into_iter().for_each(|(key, value)| d.set(key.to_vec(), value)))?;
    }
    Ok(())
}
