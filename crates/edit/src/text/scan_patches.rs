//! Changing words of a scan again takes the place of the picture the last change laid over them,
//! instead of adding one more: the pictures are joined into one, of which only the parts the changes
//! cover are shown.

use halopdf_content::Op;
use halopdf_cos::{Dict, Document, Object};

use super::scanned::PATCH_TAG;
use crate::EditError;

/// The most pixels a joined picture may have, and parts it may show: as they were laid, and once they are cut so that none
/// is over another.
const MAX_PIXELS: usize = 40_000_000;
const MAX_PARTS: usize = 32;
const MAX_CUT: usize = 2048;

/// A picture that shows only in places is cut into squares with sides this long (pixels). When all start at whole ones on
/// the page's grid, the parts of several go together without splinters.
pub const PATCH_CELL: usize = 16;

/// What shows of a picture `width` pixels wide and `height` high, as boxes of its pixels: left, top, right, bottom. All of it
/// when `pixels` are RGB, and the squares with something in them that isn't transparent when they are RGBA.
pub fn patch_parts((width, height): (usize, usize), pixels: &[u8]) -> Vec<[usize; 4]> {
    if pixels.len() < width * height * 4 {
        return vec![[0, 0, width, height]];
    }
    let shows = |x: usize, y: usize| pixels.get((y * width + x) * 4 + 3).is_some_and(|alpha| *alpha > 0);
    let ends = |from: usize, most: usize| (from + PATCH_CELL).min(most);
    let square = |x: usize, y: usize| (y..ends(y, height)).any(|y| (x..ends(x, width)).any(|x| shows(x, y)));
    let squares = (0..height).step_by(PATCH_CELL).flat_map(|y| (0..width).step_by(PATCH_CELL).map(move |x| (x, y)));
    cut(&squares.filter(|(x, y)| square(*x, *y)).map(|(x, y)| [x, y, ends(x, width), ends(y, height)]).collect::<Vec<_>>())
}

/// A picture over a part of a scan.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Patch {
    pub(super) width: usize,
    pub(super) height: usize,
    /// Its pixels, from the top left.
    pub(super) rgb: Vec<u8>,
    /// Where its unit square is on the page (user space).
    pub(super) matrix: [f64; 6],
    pub(super) space: Object,
    /// What shows of it, in its pixels: left, top, right, bottom.
    pub(super) parts: Vec<[usize; 4]>,
}

impl Patch {
    /// The page's point at `x`, `y` in its pixels.
    fn at(&self, x: f64, y: f64) -> [f64; 2] {
        let [a, b, c, d, e, f] = self.matrix;
        let (x, y) = (x / self.width as f64, 1.0 - y / self.height as f64);
        [a * x + c * y + e, b * x + d * y + f]
    }

    /// Where the page's point `p` is in its pixels.
    fn pixel(&self, [x, y]: [f64; 2]) -> Option<[f64; 2]> {
        let (x, y) = halopdf_content::Matrix(self.matrix).invert()?.apply(x, y);
        let at = [x * self.width as f64, (1.0 - y) * self.height as f64];
        at.iter().all(|v| v.is_finite()).then_some(at)
    }

    /// Its box on the page.
    fn rect(&self) -> [f64; 4] {
        let (w, h) = (self.width as f64, self.height as f64);
        [[0.0, 0.0], [w, 0.0], [0.0, h], [w, h]]
            .map(|[x, y]| self.at(x, y))
            .iter()
            .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])])
    }

    /// Where the top left pixel of `other` is in this one's, when both have their pixels in the same places.
    fn offset_of(&self, other: &Patch) -> Option<[isize; 2]> {
        let (w, h) = (other.width as f64, other.height as f64);
        let from = self.pixel(other.at(0.0, 0.0))?;
        let whole = from.map(f64::round);
        let near = |p: [f64; 2], x: f64, y: f64| (p[0] - whole[0] - x).abs() < 0.01 && (p[1] - whole[1] - y).abs() < 0.01;
        let same = near(from, 0.0, 0.0) && near(self.pixel(other.at(w, 0.0))?, w, 0.0) && near(self.pixel(other.at(0.0, h))?, 0.0, h);
        (same && whole.iter().all(|v| v.abs() < 1e6)).then_some([whole[0] as isize, whole[1] as isize])
    }

    /// This picture laid over `under`, as one. `None` when their pixels aren't in the same places.
    fn over(&self, under: &Patch) -> Option<Patch> {
        if self.space != under.space {
            return None;
        }
        let [dx, dy] = self.offset_of(under)?;
        // Both in the pixels of the whole.
        let (left, top) = (dx.min(0).unsigned_abs(), dy.min(0).unsigned_abs());
        let below = [left.checked_add_signed(dx)?, top.checked_add_signed(dy)?];
        let (width, height) = ((left + self.width).max(below[0] + under.width), (top + self.height).max(below[1] + under.height));
        if width.checked_mul(height)? > MAX_PIXELS {
            return None;
        }
        let shifted = |parts: &[[usize; 4]], [x, y]: [usize; 2]| parts.iter().map(|p| [p[0] + x, p[1] + y, p[2] + x, p[3] + y]).collect::<Vec<_>>();
        let (new, old) = (shifted(&self.parts, [left, top]), shifted(&under.parts, below));
        let mut rgb = vec![0; width * height * 3];
        let mut set = vec![false; width * height];
        for (patch, parts, [x0, y0]) in [(under, &old, below), (self, &new, [left, top])] {
            for [l, t, r, b] in parts {
                for y in *t..*b {
                    let from = ((y - y0) * patch.width + l - x0) * 3;
                    let (len, at) = (r - l, y * width + l);
                    rgb.get_mut(at * 3..(at + len) * 3)?.copy_from_slice(patch.rgb.get(from..from + len * 3)?);
                    set.get_mut(at..at + len)?.fill(true);
                }
            }
        }
        spread(&mut rgb, &set, width);
        let mut parts = new;
        parts.extend(old);
        let whole = apart(&parts);
        let parts = if whole.len() <= MAX_PARTS { whole } else { cut(&parts) };
        let (corner, w, h) = ([-(left as f64), -(top as f64)], width as f64, height as f64);
        let user = |x: f64, y: f64| self.at(corner[0] + x, corner[1] + y);
        let (origin, right, up) = (user(0.0, h), user(w, h), user(0.0, 0.0));
        let matrix = [right[0] - origin[0], right[1] - origin[1], up[0] - origin[0], up[1] - origin[1], origin[0], origin[1]];
        (parts.len() <= MAX_CUT).then_some(Patch { width, height, rgb, matrix, space: self.space.clone(), parts })
    }

    /// Gives what doesn't show of it the colours beside it, so that nothing of what is there is kept, and it takes little room.
    pub(super) fn plain_where_hidden(&mut self) {
        if self.parts == [[0, 0, self.width, self.height]] {
            return;
        }
        let mut set = vec![false; self.width * self.height];
        for [l, t, r, b] in &self.parts {
            (*t..*b).for_each(|y| set[y * self.width + l..y * self.width + r].fill(true));
        }
        spread(&mut self.rgb, &set, self.width);
        // A row in which nothing shows is as the one above it.
        let row = self.width * 3;
        for y in (1..self.height).filter(|y| !set[y * self.width..(y + 1) * self.width].contains(&true)) {
            self.rgb.copy_within((y - 1) * row..y * row, y * row);
        }
    }

    /// Whether it hides all of `other`.
    fn hides(&self, other: &Patch) -> bool {
        let within = |part: &[usize; 4]| {
            let [l, t, r, b] = part.map(|v| v as f64);
            let corners = [[l, t], [r, t], [l, b], [r, b]].map(|[x, y]| self.pixel(other.at(x, y)));
            let inside = |[l, t, r, b]: &[usize; 4]| {
                let (l, t, r, b) = (*l as f64 - 0.01, *t as f64 - 0.01, *r as f64 + 0.01, *b as f64 + 0.01);
                corners.iter().all(|p| p.is_some_and(|[x, y]| l <= x && x <= r && t <= y && y <= b))
            };
            self.parts.iter().any(inside)
        };
        other.parts.iter().all(within)
    }

    /// The operators that show it as the image `name`.
    pub(super) fn ops(&self, name: &str) -> Vec<Op> {
        let n = halopdf_content::num;
        let mut ops = vec![Op::new("q", vec![]), Op::new("cm", self.matrix.iter().map(|v| n(*v)).collect())];
        if self.parts != [[0, 0, self.width, self.height]] {
            let (w, h) = (self.width as f64, self.height as f64);
            for [l, t, r, b] in self.parts.iter().map(|p| p.map(|v| v as f64)) {
                ops.push(Op::new("re", [l / w, 1.0 - b / h, (r - l) / w, (b - t) / h].map(Object::Real).to_vec()));
            }
            ops.extend([Op::new("W", vec![]), Op::new("n", vec![])]);
        }
        ops.extend([Op::new("Do", vec![Object::name(name)]), Op::new("Q", vec![])]);
        ops
    }
}

/// Gives the pixels nothing covers the colour of the nearest one in their row that is covered, so that a
/// smaller view of the picture doesn't mix another in at the edge of what shows.
fn spread(rgb: &mut [u8], set: &[bool], width: usize) {
    for (row, set) in rgb.chunks_exact_mut(width * 3).zip(set.chunks_exact(width)) {
        let covered: Vec<usize> = set.iter().enumerate().filter(|(_, s)| **s).map(|(x, _)| x).collect();
        for x in (0..width).filter(|x| !set.get(*x).copied().unwrap_or(true)) {
            let next = covered.partition_point(|c| *c < x);
            let near = [next.checked_sub(1).and_then(|i| covered.get(i)), covered.get(next)];
            if let Some(from) = near.into_iter().flatten().min_by_key(|c| c.abs_diff(x)) {
                row.copy_within(from * 3..from * 3 + 3, x * 3);
            }
        }
    }
}

/// `parts` without those another covers.
fn apart(parts: &[[usize; 4]]) -> Vec<[usize; 4]> {
    let mut out: Vec<[usize; 4]> = Vec::new();
    let within = |a: &[usize; 4], b: &[usize; 4]| b[0] <= a[0] && b[1] <= a[1] && a[2] <= b[2] && a[3] <= b[3];
    for part in parts {
        if !out.iter().any(|o| within(part, o)) {
            out.retain(|o| !within(o, part));
            out.push(*part);
        }
    }
    out
}

/// What `parts` cover together, as few boxes that aren't over one another.
fn cut(parts: &[[usize; 4]]) -> Vec<[usize; 4]> {
    let mut edges: Vec<usize> = parts.iter().flat_map(|p| [p[1], p[3]]).collect();
    edges.sort_unstable();
    edges.dedup();
    let mut out: Vec<[usize; 4]> = Vec::new();
    // The boxes that reach down to the band looked at.
    let mut open: Vec<[usize; 4]> = Vec::new();
    for (top, bottom) in edges.iter().zip(edges.iter().skip(1)) {
        let mut runs: Vec<[usize; 2]> = parts.iter().filter(|p| p[1] <= *top && *bottom <= p[3]).map(|p| [p[0], p[2]]).collect();
        runs.sort_unstable();
        runs.dedup_by(|next, last| {
            let goes_on = next[0] <= last[1];
            if goes_on {
                last[1] = last[1].max(next[1]);
            }
            goes_on
        });
        let above = std::mem::take(&mut open);
        for [left, right] in runs {
            let from = above.iter().find(|b| b[0] == left && b[2] == right).map_or(*top, |b| b[1]);
            open.push([left, from, right, *bottom]);
        }
        out.extend(above.into_iter().filter(|b| !open.iter().any(|o| o[0] == b[0] && o[2] == b[2])));
    }
    out.extend(open);
    out
}

fn overlap(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// Whether a change laid a picture over the scan of `page`.
pub(super) fn has_scan_patches(doc: &Document, page: usize) -> bool {
    let Ok(p) = super::lines::page_dict(doc, page) else { return false };
    let entries = p.dict.get(b"Contents").map(|entry| doc.resolve(entry));
    let entries: Vec<Object> = match entries.as_deref() {
        Some(Object::Array(all)) => all.clone(),
        _ => p.dict.get(b"Contents").cloned().into_iter().collect(),
    };
    entries.iter().any(|entry| crate::place::stream_tag(doc, entry).as_deref() == Some(PATCH_TAG))
}

/// Take the pictures that changes laid over the scan off `page`, so that it shows the scan as it was. Whether there were any.
pub fn lift_scan_patches(doc: &mut Document, page: usize) -> Result<bool, EditError> {
    let p = super::lines::page_dict(doc, page)?;
    let mut list = crate::place::contents(doc, &p)?;
    let all = list.len();
    list.retain(|entry| crate::place::stream_tag(doc, entry).as_deref() != Some(PATCH_TAG));
    if list.len() == all {
        return Ok(false);
    }
    doc.update_dict(p.obj, |d| d.set(b"Contents".to_vec(), Object::Array(list)))?;
    Ok(true)
}

/// The patch the content stream `entry` shows, and the name of its image: only one written here, by
/// itself in its stream.
fn read(doc: &Document, images: &Dict, entry: &Object) -> Option<(Vec<u8>, Patch)> {
    if crate::place::stream_tag(doc, entry).as_deref() != Some(PATCH_TAG) {
        return None;
    }
    let Object::Stream(stream) = &*doc.resolve(entry) else { return None };
    let ops = halopdf_content::parse(&stream.decoded_strict_within(1 << 20).ok()?).ops;
    let [open, place, clip @ .., draw, close] = ops.as_slice() else { return None };
    let numbers =
        |op: &Op, count: usize| (op.operands.len() == count).then(|| op.operands.iter().map(Object::as_f64).collect::<Option<Vec<_>>>()).flatten();
    if !open.is("q") || !place.is("cm") || !draw.is("Do") || !close.is("Q") {
        return None;
    }
    let matrix: [f64; 6] = numbers(place, 6)?.try_into().ok()?;
    let name = draw.name(0)?.to_vec();
    let object = doc.resolve(images.get(&name)?);
    let Object::Stream(image) = &*object else { return None };
    let plain = ["SMask", "Mask", "Decode", "ImageMask"].iter().all(|key| !image.dict.contains(key.as_bytes()));
    let size = |key: &[u8]| image.dict.int(key).and_then(|v| usize::try_from(v).ok()).filter(|v| *v > 0);
    let (width, height) = (size(b"Width")?, size(b"Height")?);
    let len = width.checked_mul(height).filter(|n| *n <= MAX_PIXELS)?.checked_mul(3)?;
    if !plain || image.dict.int(b"BitsPerComponent") != Some(8) {
        return None;
    }
    let rgb = image.decoded_strict_within(len).ok().filter(|rgb| rgb.len() == len)?;
    let parts = match clip {
        [] => vec![[0, 0, width, height]],
        [boxes @ .., clip, end] if clip.is("W") && end.is("n") => {
            let part = |op: &Op| {
                let [x, y, w, h]: [f64; 4] = numbers(op, 4).filter(|_| op.is("re"))?.try_into().ok()?;
                let (x, y) = ([x, x + w].map(|v| (v * width as f64).round()), [1.0 - y - h, 1.0 - y].map(|v| (v * height as f64).round()));
                let inside = 0.0 <= x[0] && x[0] < x[1] && x[1] <= width as f64 && 0.0 <= y[0] && y[0] < y[1] && y[1] <= height as f64;
                inside.then_some([x[0] as usize, y[0] as usize, x[1] as usize, y[1] as usize])
            };
            boxes.iter().map(part).collect::<Option<Vec<_>>>().filter(|parts| !parts.is_empty())?
        }
        _ => return None,
    };
    let space = image.dict.get(b"ColorSpace")?.clone();
    Some((name, Patch { width, height, rgb, matrix, space, parts }))
}

/// Joins `new` with the patches it lies over, which leave the page, so that it can be laid on top in
/// their place. One stays where it is, under the new one, if its pixels are elsewhere or something else
/// is drawn over it.
pub(super) fn take_earlier(doc: &mut Document, page: usize, mut new: Patch) -> Result<Patch, EditError> {
    let p = super::lines::page_dict(doc, page)?;
    let mut list = crate::place::contents(doc, &p)?;
    let mut res = p.dict.get(b"Resources").and_then(|r| doc.resolve(r).as_dict().cloned()).unwrap_or_default();
    let mut images = res.get(b"XObject").and_then(|x| doc.resolve(x).as_dict().cloned()).unwrap_or_default();
    let mut earlier: Vec<(usize, Vec<u8>, Patch)> =
        list.iter().enumerate().filter_map(|(i, entry)| read(doc, &images, entry).map(|(name, patch)| (i, name, patch))).collect();
    // Those with nothing but patches after them.
    let top = list.iter().rposition(|entry| crate::place::stream_tag(doc, entry).as_deref() != Some(PATCH_TAG)).map_or(0, |i| i + 1);
    let mut gone: Vec<(usize, Vec<u8>)> = Vec::new();
    loop {
        let before = earlier.len();
        // What stays above the one looked at.
        let mut above: Vec<[f64; 4]> = Vec::new();
        for (i, name, patch) in std::mem::take(&mut earlier).into_iter().rev() {
            let rect = patch.rect();
            let hidden = new.hides(&patch);
            let joined =
                if hidden || i < top || !overlap(rect, new.rect()) || above.iter().any(|a| overlap(*a, rect)) { None } else { new.over(&patch) };
            if hidden || joined.is_some() {
                gone.push((i, name));
                new = joined.unwrap_or(new);
            } else {
                above.push(rect);
                earlier.push((i, name, patch));
            }
        }
        earlier.reverse();
        // Joined, it can reach others.
        if earlier.len() == before {
            break;
        }
    }
    if gone.is_empty() {
        return Ok(new);
    }
    let mut at = 0..list.len();
    list.retain(|_| at.next().is_none_or(|i| !gone.iter().any(|(g, _)| *g == i)));
    // An image the page draws elsewhere, too, stays.
    let still = |name: &[u8], doc: &Document| {
        list.iter().any(|entry| match &*doc.resolve(entry) {
            Object::Stream(s) => {
                s.decoded().map_or(true, |data| data.windows(name.len() + 1).any(|w| w.first() == Some(&b'/') && w.get(1..) == Some(name)))
            }
            _ => false,
        })
    };
    for (_, name) in &gone {
        if !still(name, doc) {
            images.remove(name);
        }
    }
    res.set(b"XObject".to_vec(), Object::Dict(images));
    doc.update_dict(p.obj, |d| {
        d.set(b"Contents".to_vec(), Object::Array(list));
        d.set(b"Resources".to_vec(), Object::Dict(res));
    })?;
    Ok(new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_nothing_covers_take_the_nearest_colour_of_their_row() {
        let mut rgb: Vec<u8> = [0, 9, 0, 0, 5, 0].into_iter().flat_map(|v| [v; 3]).collect();
        spread(&mut rgb, &[false, true, false, false, true, false], 6);
        assert_eq!(rgb.chunks(3).map(|p| p[0]).collect::<Vec<_>>(), [9, 9, 9, 5, 5, 5]);
    }

    #[test]
    fn a_part_another_covers_is_left_out() {
        assert_eq!(apart(&[[2, 2, 4, 4], [0, 0, 8, 4], [6, 0, 9, 9], [0, 0, 8, 4]]), [[0, 0, 8, 4], [6, 0, 9, 9]]);
    }

    /// Boxes over one another are cut into ones that cover the same and aren't.
    #[test]
    fn parts_are_cut_so_that_none_is_over_another() {
        let parts = [[0, 0, 32, 16], [16, 16, 48, 32], [16, 32, 48, 48], [40, 0, 64, 32], [20, 20, 30, 28]];
        let cut = cut(&parts);
        let covers = |parts: &[[usize; 4]], x: usize, y: usize| parts.iter().filter(|p| p[0] <= x && x < p[2] && p[1] <= y && y < p[3]).count();
        for (x, y) in (0..50).flat_map(|y| (0..70).map(move |x| (x, y))) {
            assert_eq!(covers(&cut, x, y), covers(&parts, x, y).min(1), "{x}, {y} in {cut:?}");
        }
        assert!(cut.len() <= 5, "{cut:?}");
    }

    #[test]
    fn a_picture_shows_in_the_squares_that_have_something() {
        let mut pixels = vec![0; 40 * 20 * 4];
        assert_eq!(patch_parts((40, 20), &pixels[..40 * 20 * 3]), [[0, 0, 40, 20]]);
        assert!(patch_parts((40, 20), &pixels).is_empty());
        for (x, y) in [(3, 3), (17, 2), (39, 19)] {
            pixels[(y * 40 + x) * 4 + 3] = 255;
        }
        assert_eq!(patch_parts((40, 20), &pixels), [[0, 0, 32, 16], [32, 16, 40, 20]]);
    }
}
