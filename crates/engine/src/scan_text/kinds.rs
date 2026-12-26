//! What each recognized row of a page is printed in, as it shows where no other row lies on it. Where rows cross, their inks can't
//! be told apart by how they look alone: a worn mark is grey in one place and nearly black in the next, and so are the soft edges of
//! black letters. Beside the crossing each row shows what it is.

use halopdf_geom::Tilted;

use super::fit::spread;
use super::layers::{SAME, another, hue};
use super::pixels::{length, percentile};
use super::sight::Sight;

/// How far around another row its ink may still be (heights of that row).
const ROOM: f64 = 0.15;
/// The least that is ink, and how many pixels of it say something.
const INK: f32 = 0.1;
const ENOUGH: usize = 40;

/// The ink of a row: what it usually takes from the paper along the middle of its strokes, and how much the darkest tenth of it does at
/// least. In a worn mark these are far apart.
#[derive(Clone, Copy, Debug)]
pub(super) struct Ink {
    pub taken: [f32; 3],
    pub most: f32,
    /// It is a slanted row's, as marks across a page are.
    pub mark: bool,
}

/// From this share of another ink on, what is strongest of one can be mistaken for it.
pub(super) const NEARLY_AS_DARK: f32 = 0.5;
/// How much darker than it usually is a worn mark is in places. An even one is darker by a tenth.
const WORN: f32 = 1.25;
/// How much darker than usual its darkest quarter is, then.
const GRADUALLY: f32 = 1.1;

/// Whether how the inks of a row, `own`, and of those that cross it, `others`, look alone doesn't tell them apart: a mark is worn and
/// as dark as text in places, or a seal is nearly as strong as what is written over it.
pub(super) fn mixed_up(own: Option<Ink>, others: &[Ink]) -> bool {
    confused(own, others, true)
}

/// The same for worn marks alone, whatever the colours are.
pub(super) fn worn(own: Option<Ink>, others: &[Ink]) -> bool {
    confused(own, others, false)
}

fn confused(own: Option<Ink>, others: &[Ink], by_colour: bool) -> bool {
    let strong = |ink: &Ink| length(ink.taken);
    own.is_some_and(|own| {
        others.iter().filter(|other| another(own.taken, other.taken)).any(|other| {
            let (light, dark) = if strong(&own) < strong(other) { (&own, other) } else { (other, &own) };
            // The letters of a seal run as the text over them does.
            let coloured = by_colour && !light.mark && hue(light.taken, dark.taken) < SAME;
            (coloured || (light.mark && light.most > WORN * strong(light))) && light.most.max(strong(light)) > NEARLY_AS_DARK * strong(dark)
        })
    })
}

/// Whether a row runs along a slant or turned, and not level on a page that was scanned a little askew.
pub(super) fn slanted(at: &Tilted) -> bool {
    at.along[1].abs() > 0.08 || at.along[0] < 0.0
}

/// Whether two slanted rows run the same way and are as high as each other, as the marks all over a page do.
pub(super) fn alike(a: &Tilted, b: &Tilted) -> bool {
    let same_way = (a.along[0] * b.along[1] - a.along[1] * b.along[0]).abs() < 0.01 && a.along[0] * b.along[0] + a.along[1] * b.along[1] > 0.0;
    slanted(a) && same_way && (a.size[1] / b.size[1].max(1e-6) - 1.0).abs() < 0.08
}

/// What the ink of each of the page's rows takes from the paper where it covers that. `None` where too little of it is seen by itself.
pub(super) fn inks(page: &Sight) -> Vec<Option<Ink>> {
    let boxes: Vec<Tilted> = page.rows.iter().map(|row| row.at.mapped(|p| p.map(|v| v * page.scale))).collect();
    page.prepare();
    let found: Vec<Option<Ink>> = spread(&(0..boxes.len()).collect::<Vec<_>>(), |k| Some(by_itself(page, &boxes, *k)));
    if found.len() != boxes.len() {
        return vec![None; boxes.len()];
    }
    // Slanted rows that look the same are marks: what one shows is so for all.
    let shared = |(k, own): (usize, &Option<Ink>)| {
        if !slanted(&boxes[k]) {
            return *own;
        }
        let mut all: Vec<Ink> = boxes.iter().zip(&found).filter(|(at, _)| alike(at, &boxes[k])).filter_map(|(_, ink)| *ink).collect();
        let mut middle = |of: &dyn Fn(&Ink) -> f32| {
            all.sort_by(|a, b| of(a).total_cmp(&of(b)));
            all.get(all.len() / 2).copied()
        };
        Some(Ink { most: middle(&|ink| ink.most)?.most, ..middle(&|ink| length(ink.taken))? })
    };
    found.iter().enumerate().map(shared).collect()
}

/// The ink in `boxes[k]` where no other row is: that along the middle of its strokes, but for the faintest.
fn by_itself(page: &Sight, boxes: &[Tilted], k: usize) -> Option<Ink> {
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
    let strength = |share: f32| percentile(ink.iter().map(|(strong, _)| *strong).collect(), share);
    let usual = strength(0.6);
    // A worn mark is darker by and by. What is far darker all at once is something else that runs through it, such as a table's rule.
    let most = if strength(0.75) > GRADUALLY * usual { strength(0.9) } else { strength(0.75) };
    let whole: Vec<[f32; 3]> = ink.into_iter().filter(|(strong, _)| (0.75 * usual..=1.25 * usual).contains(strong)).map(|(_, c)| c).collect();
    let sum = whole.iter().fold([0.0f32; 3], |s, c| [s[0] + c[0], s[1] + c[1], s[2] + c[2]]);
    Some(Ink { taken: sum.map(|v| v / whole.len().max(1) as f32), most, mark: slanted(at) })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::sight::SeenRow;
    use super::super::slant::Scan;
    use super::*;

    /// A page of bars: a black row, grey marks that cross it and a row in red that it reaches into.
    #[test]
    fn a_row_shows_its_own_ink_beside_what_crosses_it() {
        let (w, h) = (600, 400);
        let slant = |x: f64, y: f64| {
            let (sin, cos) = (-35f64).to_radians().sin_cos();
            Tilted { origin: [x, y], along: [cos, sin], down: [-sin, cos], size: [260.0, 30.0] }
        };
        let rows = [
            (Tilted::level([60.0, 180.0, 540.0, 230.0]), [20u8, 20, 24]),
            (Tilted::level([200.0, 222.0, 400.0, 270.0]), [200, 40, 40]),
            (slant(80.0, 330.0), [170, 168, 172]),
            (slant(330.0, 380.0), [170, 168, 172]),
        ];
        let mut px = vec![[242u8, 240, 232]; w * h];
        for (at, colour) in rows.iter().rev() {
            for (i, px) in px.iter_mut().enumerate() {
                let own = at.own([(i % w) as f64 + 0.5, (i / w) as f64 + 0.5]);
                let inside = (0.0..at.size[0]).contains(&own[0]) && (0.0..at.size[1]).contains(&own[1]);
                if inside && own[0].rem_euclid(16.0) < 6.0 {
                    *px = *colour;
                }
            }
        }
        let seen = rows.iter().enumerate().map(|(block, (at, _))| SeenRow { block, text: "bars".into(), at: *at, whole: true }).collect();
        let page = Sight::with(1.0, Arc::new(Scan { w, h, px }), seen, Vec::new());
        for ((_, colour), found) in rows.iter().zip(inks(&page)) {
            let wanted = [242.0, 240.0, 232.0].iter().zip(colour).map(|(paper, ink)| (paper - f32::from(*ink)) / 255.0);
            let found = found.unwrap().taken;
            assert!(wanted.zip(found).all(|(a, b)| (a - b).abs() < 0.08), "{found:?} for {colour:?}");
        }
    }

    #[test]
    fn only_a_worn_mark_or_a_strong_colour_is_mixed_up_with_text() {
        let (ink, mark) =
            (|taken: [f32; 3], most: f32| Ink { taken, most, mark: false }, |taken: [f32; 3], most: f32| Ink { taken, most, mark: true });
        let text = ink([0.86, 0.86, 0.84], 1.55);
        let old = mark([0.34, 0.34, 0.33], 1.05);
        let seal = ink([0.15, 0.7, 0.68], 1.05);
        assert!(mixed_up(Some(text), &[old]) && mixed_up(Some(old), &[text]) && worn(Some(text), &[old]), "a worn mark");
        assert!(mixed_up(Some(text), &[seal]) && !worn(Some(text), &[seal]), "a seal");
        let others = [
            ("pale", mark([0.2, 0.2, 0.19], 0.36)),
            ("half as dark", mark([0.45, 0.45, 0.44], 0.85)),
            ("red, faint", mark([0.06, 0.27, 0.26], 0.4)),
            ("a strong red across the page", mark([0.1, 0.57, 0.56], 0.82)),
        ];
        for (name, other) in others {
            assert!(!mixed_up(Some(text), &[other]), "{name}");
        }
        assert!(!mixed_up(Some(text), &[text]) && !mixed_up(None, &[text]));
    }

    /// Dark rules through an even mark don't make it a worn one.
    #[test]
    fn a_mark_with_rules_through_it_is_not_worn() {
        let (w, h) = (500, 400);
        let (sin, cos) = (-35f64).to_radians().sin_cos();
        let at = Tilted { origin: [60.0, 330.0], along: [cos, sin], down: [-sin, cos], size: [400.0, 34.0] };
        let page = |uneven: bool| {
            let mut px = vec![[242u8, 240, 232]; w * h];
            for (i, px) in px.iter_mut().enumerate() {
                let (x, y) = (i % w, i / w);
                let own = at.own([x as f64 + 0.5, y as f64 + 0.5]);
                if (0.0..at.size[0]).contains(&own[0]) && (0.0..at.size[1]).contains(&own[1]) && own[0].rem_euclid(16.0) < 5.0 {
                    let dark = if uneven { 200 - (x * 7 + y * 13) % 170 } else { 170 };
                    *px = [dark as u8; 3];
                }
                if !uneven && (x % 90 < 3 || y % 60 < 3) {
                    *px = [40, 40, 44];
                }
            }
            let row = SeenRow { block: 0, text: "bars".into(), at, whole: true };
            inks(&Sight::with(1.0, Arc::new(Scan { w, h, px }), vec![row], Vec::new()))[0].unwrap()
        };
        let text = Ink { taken: [0.86, 0.86, 0.84], most: 1.55, mark: false };
        assert!(!worn(Some(text), &[page(false)]) && worn(Some(text), &[page(true)]), "{:?} {:?}", page(false), page(true));
    }
}
