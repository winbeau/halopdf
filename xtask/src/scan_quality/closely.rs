//! A closer look at a changed word than one number gives: what is left of the old one, what the change did to the ink that
//! crosses it, and whether the new one is as dark and of the same colour as the print beside it.

use super::print::Page;
use super::sheet::{Cover, Sheet};

/// The ink around a change, on the sheet.
pub struct Scene<'a> {
    pub sheet: &'a Sheet,
    /// The row as it was and as it should be.
    pub before: Cover,
    pub now: Cover,
    /// The ink of other layers.
    pub crossers: Vec<Cover>,
    /// The row and those printed like it, as they should be.
    pub alike: Vec<Cover>,
    /// The row lies under the ink that crosses it, which hides it.
    pub beneath: bool,
    /// The page is a scan, a file of whose pixels no two are the same all over.
    pub scanned: bool,
}

/// The page before and after, as it should be, that on another sheet of the paper, and as it should be without the row and
/// those of its layer.
pub struct Views<'a> {
    pub was: &'a Page,
    pub after: &'a Page,
    pub want: &'a Page,
    pub again: &'a Page,
    pub under: &'a Page,
}

/// How many pixels are off, and the most one of them is (levels).
pub type Off = (usize, u32);

#[derive(Clone, Debug, Default)]
pub struct Closely {
    /// Where the old word had ink and the new one has none: darker than it should be, lighter, and of another colour, each by
    /// more than two sheets of the same paper differ there.
    pub left: Off,
    pub pale: Off,
    pub tint: Off,
    /// Where the leftovers are, as places on the page with how many pixels there are off, most first.
    pub places: Vec<([usize; 2], usize)>,
    /// Pixels of other ink that changed though nothing about them should.
    pub above: Off,
    /// How dark the new word is beside the print like it, 1 as dark; and how far its colour is off (levels).
    pub tone: Option<(f64, f64)>,
}

/// More than this a pixel is off by itself (levels).
const NOTICED: i32 = 3;
/// Two scans of one page differ by this much where nothing changed: they were compressed apart (levels).
const COMPRESSED: i32 = 6;
/// Fewer pixels than this say nothing about a colour.
const TELLING: usize = 40;

fn off(a: [u8; 3], b: [u8; 3]) -> [i32; 3] {
    [0, 1, 2].map(|c| i32::from(a[c]) - i32::from(b[c]))
}

fn most(d: [i32; 3]) -> i32 {
    d.into_iter().map(i32::abs).max().unwrap_or(0)
}

/// How differently the channels are off.
fn tinted(d: [i32; 3]) -> i32 {
    d.into_iter().max().unwrap_or(0) - d.into_iter().min().unwrap_or(0)
}

fn count(values: impl Iterator<Item = i32>, limit: i32) -> Off {
    values.filter(|v| *v > limit).fold((0, 0), |(n, worst), v| (n + 1, worst.max(v.unsigned_abs())))
}

impl Scene<'_> {
    /// Where pixel `i` of a page `w` wide is on the sheet.
    fn point(&self, i: usize, w: usize) -> (usize, usize) {
        let times = self.sheet.grown.unwrap_or(1.0);
        (((i % w) as f64 / times) as usize, ((i / w) as f64 / times) as usize)
    }

    /// How far the blur carries ink (pixels of the sheet).
    fn reach(&self) -> usize {
        (2.5 * self.sheet.blur).ceil() as usize + 1
    }

    /// Look at the pixels `whole` around the change.
    pub fn look(&self, views: &Views, whole: &[usize]) -> Closely {
        let Views { was, after, want, again, .. } = views;
        let (w, reach) = (was.w, self.reach());
        let mut out = Closely::default();
        let gone = |i: &&usize| {
            let (x, y) = self.point(**i, w);
            self.before.most(x, y, 1) > 0.3 && self.now.most(x, y, reach) < 0.02
        };
        let gone: Vec<usize> = whole.iter().filter(gone).copied().collect();
        let usual = |of: fn([i32; 3]) -> i32| gone.iter().map(|i| of(off(again.px[*i], want.px[*i]))).max().unwrap_or(0) + NOTICED;
        let (level, colour) = (usual(most), usual(tinted));
        let by = |i: &usize| off(after.px[*i], want.px[*i]);
        let darker = |i: &usize| -by(i).into_iter().min().unwrap_or(0);
        out.left = count(gone.iter().map(darker), level);
        out.pale = count(gone.iter().map(|i| by(i).into_iter().max().unwrap_or(0)), level);
        out.tint = count(gone.iter().map(|i| tinted(by(i))), colour);
        out.places = places(gone.iter().filter(|i| darker(i) > level || tinted(by(i)) > colour).map(|i| [i % w, i / w]));
        // Ink that hides the row may not change at all; where other ink meets it, no more than the page as it should be says.
        let still = if self.scanned { COMPRESSED } else { 0 };
        let above = |i: &usize| {
            let (x, y) = self.point(*i, w);
            let changed = most(off(after.px[*i], was.px[*i]));
            let hidden = self.beneath && self.crossers.iter().any(|c| c.least(x, y, reach) > 0.98);
            let meets = || self.crossers.iter().any(|c| c.at(x, y) > 0.5) && most(off(want.px[*i], was.px[*i])) <= still;
            if hidden || changed > 2 * still && meets() { changed } else { 0 }
        };
        out.above = count(whole.iter().map(above), 0);
        out.tone = self.tone(views, whole);
        out
    }

    /// How dark and of what colour the changed letters are beside the print like them, as shares of what they should be.
    fn tone(&self, views: &Views, whole: &[usize]) -> Option<(f64, f64)> {
        let Views { was, after, want, under, .. } = views;
        let (w, blur) = (was.w, self.sheet.blur);
        let clear = |x: usize, y: usize| self.crossers.iter().all(|c| c.most(x, y, self.reach()) < 0.02);
        let mut near = vec![false; was.px.len()];
        whole.iter().for_each(|i| near[*i] = true);
        // What a whole pixel of ink takes from the paper, from all pixels it covers more or less of.
        let ink = |page: &Page, covers: &[Cover], changed: bool| -> Option<[f64; 3]> {
            let (mut sum, mut weight, mut seen) = ([0.0; 3], 0.0, 0);
            for i in (0..near.len()).filter(|i| near[*i] == changed) {
                let (x, y) = self.point(i, w);
                let share = covers.iter().map(|c| f64::from(c.at(x, y))).fold(0.0, f64::max);
                if share < 0.2 || !clear(x, y) {
                    continue;
                }
                let taken = off(under.px[i], page.px[i]);
                sum = [0, 1, 2].map(|c| sum[c] + share * f64::from(taken[c]));
                (weight, seen) = (weight + share * share, seen + 1);
            }
            (seen >= TELLING).then(|| sum.map(|v| v / weight))
        };
        let new = [self.now.soft(blur)];
        let alike: Vec<Cover> = self.alike.iter().map(|c| c.soft(blur)).collect();
        let beside = [ink(after, &alike, false)?, ink(want, &alike, false)?];
        let made = [ink(after, &new, true)?, ink(want, &new, true)?];
        let mean = |v: [f64; 3]| v.iter().sum::<f64>() / 3.0;
        // Letters of other shapes measure a little differently: what counts is how far from the page as it should be.
        let dark = [0, 1].map(|k: usize| mean(made[k]) / mean(beside[k]).max(1.0));
        let shade = |k: usize| [0, 1, 2].map(|c| made[k][c] / mean(made[k]).max(1.0) - beside[k][c] / mean(beside[k]).max(1.0));
        let (is, should) = (shade(0), shade(1));
        let colour = [0, 1, 2].map(|c| (is[c] - should[c]).abs() * mean(beside[0])).into_iter().fold(0.0, f64::max);
        Some((dark[0] / dark[1].max(1e-6), colour))
    }
}

/// The places where most of `points` are: the middle of those that lie in one small square, and how many.
fn places(points: impl Iterator<Item = [usize; 2]>) -> Vec<([usize; 2], usize)> {
    const SQUARE: usize = 24;
    let mut squares = std::collections::BTreeMap::<[usize; 2], ([usize; 2], usize)>::new();
    for p in points {
        let (sum, n) = squares.entry(p.map(|v| v / SQUARE)).or_default();
        (*sum, *n) = ([sum[0] + p[0], sum[1] + p[1]], *n + 1);
    }
    let mut out: Vec<_> = squares.into_values().map(|(sum, n)| (sum.map(|v| v / n), n)).collect();
    out.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    out.truncate(6);
    out
}

#[cfg(test)]
mod tests {
    use super::super::sheet::{Kind, Paper, Shape};
    use super::*;

    const INK: [u8; 3] = [120; 3];

    fn sheet() -> Sheet {
        let paper = Paper { colour: [240.0; 3], shade: 0.0, web: 0.0, grain: 0.0 };
        Sheet {
            size: (200, 100),
            paper,
            shapes: Vec::new(),
            rows: Vec::new(),
            over: false,
            turned: 0.0,
            blur: 0.0,
            quality: 100,
            grown: None,
            grain: 0,
            worn: 0.0,
            sharp: 0.0,
        }
    }

    fn bar(from: f64, to: f64) -> Shape {
        Shape::Line { from: [from, 50.0], to: [to, 50.0], width: 12.0 }
    }

    /// The page with a mark from `from` to `to`, one like it further on, and text down across it.
    fn page(from: f64, to: f64) -> Page {
        let text = Shape::Line { from: [50.0, 10.0], to: [50.0, 90.0], width: 10.0 };
        let shapes = vec![(bar(from, to), Kind::Mark, INK), (bar(150.0, 190.0), Kind::Mark, INK), (text, Kind::Body, [20; 3])];
        Sheet { shapes, ..sheet() }.scanned(&[]).unwrap()
    }

    fn looked(after: &Page) -> Closely {
        let sheet = sheet();
        let text = Shape::Line { from: [50.0, 10.0], to: [50.0, 90.0], width: 10.0 };
        let (was, want) = (page(20.0, 80.0), page(20.0, 120.0));
        let under = Sheet { shapes: vec![(text, Kind::Body, [20; 3])], ..sheet.clone() }.scanned(&[]).unwrap();
        let [before, now, like] = [bar(20.0, 80.0), bar(20.0, 120.0), bar(150.0, 190.0)].map(|b| sheet.shape(b));
        let scene = Scene {
            sheet: &sheet,
            before,
            now: now.clone(),
            crossers: vec![sheet.shape(text)],
            alike: vec![now, like],
            beneath: true,
            scanned: true,
        };
        let whole: Vec<usize> = (0..200 * 100).filter(|i| i % 200 < 140).collect();
        scene.look(&Views { was: &was, after, want: &want, again: &want, under: &under }, &whole)
    }

    #[test]
    fn a_change_as_it_should_be_leaves_nothing_and_is_as_dark_as_its_like() {
        let good = looked(&page(20.0, 120.0));
        assert_eq!((good.left, good.pale, good.tint, good.above), ((0, 0), (0, 0), (0, 0), (0, 0)), "{good:?}");
        let (dark, colour) = good.tone.unwrap();
        assert!((dark - 1.0).abs() < 0.01 && colour < 1.0, "{good:?}");
    }

    #[test]
    fn text_that_changes_over_a_mark_and_a_paler_mark_are_told() {
        let mut after = page(20.0, 120.0);
        // The middle of the text, over the mark, gets lighter.
        (48..52).for_each(|y| after.px[y * 200 + 50] = [90; 3]);
        assert_eq!(looked(&after).above, (4, 70));
        let mut after = page(20.0, 120.0);
        for (_, p) in after.px.iter_mut().enumerate().filter(|(i, p)| (60..125).contains(&(i % 200)) && p[0] < 200) {
            *p = [180, 180, 190];
        }
        let (dark, colour) = looked(&after).tone.unwrap();
        assert!(dark < 0.75 && colour > 2.0, "{dark} and {colour}");
    }

    #[test]
    fn what_is_left_of_a_word_is_counted_where_it_is() {
        let sheet = sheet();
        let (was, want) = (page(20.0, 120.0), page(20.0, 80.0));
        let mut after = want.clone();
        [(100, 48), (101, 48), (102, 49)].iter().for_each(|(x, y)| after.px[y * 200 + x] = [200; 3]);
        after.px[52 * 200 + 110] = [240, 240, 180];
        let [before, now] = [bar(20.0, 120.0), bar(20.0, 80.0)].map(|b| sheet.shape(b));
        let scene = Scene { sheet: &sheet, before, now, crossers: Vec::new(), alike: Vec::new(), beneath: false, scanned: true };
        let whole: Vec<usize> = (0..200 * 100).collect();
        let close = scene.look(&Views { was: &was, after: &after, want: &want, again: &want, under: &want }, &whole);
        assert_eq!((close.left.0, close.tint, close.pale), (4, (1, 60), (0, 0)), "{close:?}");
        assert_eq!(close.places.iter().map(|(_, n)| n).sum::<usize>(), 4, "{close:?}");
    }
}
