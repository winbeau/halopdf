//! What each recognized row of a page is printed in, as it shows where no other row lies on it. Where rows cross, their inks can't
//! be told apart by how they look alone: a worn mark is grey in one place and nearly black in the next, and so are the soft edges of
//! black letters. Beside the crossing each row shows what it is.

use halopdf_geom::Tilted;

use super::fit::spread;
use super::sight::Sight;

/// How far around another row its ink may still be (heights of that row).
const ROOM: f64 = 0.15;
/// The least that is ink, and how many pixels of it say something.
const INK: f32 = 0.1;
const ENOUGH: usize = 40;

/// Whether two rows run the same way and are as high as each other, as the marks all over a page do.
pub(super) fn alike(a: &Tilted, b: &Tilted) -> bool {
    let same_way = (a.along[0] * b.along[1] - a.along[1] * b.along[0]).abs() < 0.01 && a.along[0] * b.along[0] + a.along[1] * b.along[1] > 0.0;
    same_way && (a.size[1] / b.size[1].max(1e-6) - 1.0).abs() < 0.08
}

/// What the ink of each of the page's rows takes from the paper where it covers that. `None` where too little of it is seen by itself.
pub(super) fn inks(page: &Sight) -> Vec<Option<[f32; 3]>> {
    let boxes: Vec<Tilted> = page.rows.iter().map(|row| row.at.mapped(|p| p.map(|v| v * page.scale))).collect();
    page.prepare();
    let found: Vec<Option<[f32; 3]>> = spread(&(0..boxes.len()).collect::<Vec<_>>(), |k| Some(by_itself(page, &boxes, *k)));
    if found.len() != boxes.len() {
        return vec![None; boxes.len()];
    }
    // Slanted rows that look the same are marks: what one shows is so for all.
    let shared = |(k, own): (usize, &Option<[f32; 3]>)| {
        if boxes[k].is_level() {
            return *own;
        }
        let mut all: Vec<[f32; 3]> = boxes.iter().zip(&found).filter(|(at, _)| alike(at, &boxes[k])).filter_map(|(_, ink)| *ink).collect();
        all.sort_by(|a, b| super::pixels::length(*a).total_cmp(&super::pixels::length(*b)));
        all.get(all.len() / 2).copied()
    };
    found.iter().enumerate().map(shared).collect()
}

/// The ink in `boxes[k]` where no other row is: that along the middle of its strokes, but for the faintest.
fn by_itself(page: &Sight, boxes: &[Tilted], k: usize) -> Option<[f32; 3]> {
    let at = &boxes[k];
    let others: Vec<Tilted> = boxes.iter().enumerate().filter(|(i, _)| *i != k).map(|(_, b)| b.grown(ROOM * b.size[1], ROOM * b.size[1])).collect();
    let others: Vec<Tilted> = others.into_iter().filter(|b| b.overlaps(at)).collect();
    let step = (at.size[1] / 48.0).max(1.0);
    let (columns, rows) = ((at.size[0] / step) as usize, (at.size[1] / step) as usize);
    let mut ink: Vec<(f32, [f32; 3])> = Vec::new();
    for p in (0..rows).flat_map(|j| (0..columns).map(move |i| [(i as f64 + 0.5) * step, (j as f64 + 0.5) * step])).map(|p| at.point(p)) {
        if !page.holds(p) || others.iter().any(|b| b.contains(p)) {
            continue;
        }
        let strong = page.ink(p);
        let crest = |way: [f64; 2]| [-1.5, 1.5].iter().all(|by| page.ink([p[0] + by * way[0], p[1] + by * way[1]]) <= strong);
        if strong > INK && (crest(at.along) || crest(at.down)) {
            ink.push((strong, page.taken_between(p)));
        }
    }
    if ink.len() < ENOUGH {
        return None;
    }
    // Specks of a worn mark are as dark as text is.
    let usual = super::pixels::percentile(ink.iter().map(|(strong, _)| *strong).collect(), 0.6);
    let whole: Vec<[f32; 3]> = ink.into_iter().filter(|(strong, _)| (0.75 * usual..=1.25 * usual).contains(strong)).map(|(_, c)| c).collect();
    let sum = whole.iter().fold([0.0f32; 3], |s, c| [s[0] + c[0], s[1] + c[1], s[2] + c[2]]);
    Some(sum.map(|v| v / whole.len().max(1) as f32))
}
