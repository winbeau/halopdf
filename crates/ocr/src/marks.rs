//! A watermark says the same again and again. Where text hides a letter of one copy, the others tell what it is, and where
//! they stand in rows, one that was missed is where the others say.

use rten_imageproc::{PointF, RotatedRect};

use crate::layers::{Layers, NONE};
use crate::{Line, Word, directions};

/// A character, how sure it is (0–1), and from where to where along its line's box it is (pixels).
pub(crate) type Char = (char, f32, [f32; 2]);

/// A line, the box it was read in and how sure its characters are on average, 0–100.
#[derive(Clone)]
pub(crate) struct ReadLine {
    pub(crate) line: Line,
    pub(crate) at: RotatedRect,
    pub(crate) sure: f32,
    /// Its characters without the spaces.
    pub(crate) chars: Vec<Char>,
    /// It is one copy of a mark that is on the page several times.
    pub(crate) copy: bool,
}

/// Copies are held against the clearest one, which has at least so many characters.
const SHORTEST: usize = 3;
/// How much of a letter's ink has to be where the mark says for it to be that letter.
const SAME: f32 = 0.6;

/// The clearest copy of a mark.
struct Mark {
    line: ReadLine,
    /// Places in its ink, from the middle of its box, and the character each belongs to.
    ink: Vec<([f32; 2], usize)>,
    /// Places beside its ink, where there is none, and the character each is in.
    bare: Vec<([f32; 2], usize)>,
}

/// A copy of a mark: how far it is from the clearest one, and how much of each character is seen there: nothing when it is
/// hidden or off the page.
struct Found {
    shift: [f32; 2],
    seen: Vec<Seen>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Seen {
    /// So much of its ink is there, less what is there besides.
    Share(f32),
    Hidden,
    Off,
}

/// What a page says where its ink is on sheet `own`.
struct Sheet<'a> {
    inks: &'a Layers,
    own: u8,
}

impl Sheet<'_> {
    /// The sheet the ink at `p` is on; `None` off the page.
    fn at(&self, p: [f32; 2]) -> Option<u8> {
        let (x, y) = (p[0].floor(), p[1].floor());
        if x < 0.0 || y < 0.0 || x >= self.inks.width as f32 {
            return None;
        }
        self.inks.whose.get(y as usize * self.inks.width + x as usize).copied()
    }

    /// Whether the sheet's ink is at `p` or next to it: a copy is seldom a whole number of pixels away.
    fn near(&self, p: [f32; 2]) -> bool {
        [[0.0, 0.0], [1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]].iter().any(|d| self.at([p[0] + d[0], p[1] + d[1]]) == Some(self.own))
    }
}

/// Which ink of a sheet was read.
pub(crate) struct Told<'a> {
    inks: &'a Layers,
    own: u8,
    taken: Vec<bool>,
}

impl<'a> Told<'a> {
    pub(crate) fn new(inks: &'a Layers, own: u8) -> Self {
        Told { inks, own, taken: vec![false; inks.whose.len()] }
    }

    /// The ink in `at` was read.
    pub(crate) fn take(&mut self, at: &RotatedRect) {
        for i in self.inks.pixels(at) {
            self.taken[i] |= self.inks.whose[i] == self.own;
        }
    }

    /// How much of the sheet's ink in `at` was read.
    pub(crate) fn share(&self, at: &RotatedRect) -> f32 {
        let (taken, all) = self.count(at);
        taken as f32 / all.max(1) as f32
    }

    /// How many pixels of the sheet's ink in `at` were read, and how many there are.
    pub(crate) fn count(&self, at: &RotatedRect) -> (usize, usize) {
        let own = self.inks.pixels(at).filter(|i| self.inks.whose[*i] == self.own);
        own.fold((0, 0), |(taken, all), i| (taken + usize::from(self.taken[i]), all + 1))
    }
}

/// Hold the lines read on sheet `own` against one another, and give the lines there are.
pub(crate) fn compared(lines: Vec<ReadLine>, inks: &Layers, own: u8) -> Vec<ReadLine> {
    /// The most lines that are compared, and the most different marks looked for: a page of more isn't one with a watermark.
    const LINES: usize = 400;
    const MARKS: usize = 20;
    if lines.len() > LINES {
        return lines;
    }
    let sheet = Sheet { inks, own };
    let mut told = Told::new(inks, own);
    let mut rest = lines;
    let mut out = Vec::new();
    for _ in 0..MARKS {
        let Some(clearest) = clearest(&rest, &sheet) else { break };
        let mark = Mark::of(rest[clearest].clone(), &sheet);
        let alike: Vec<usize> = (0..rest.len()).filter(|i| *i == clearest || mark.is_like(&rest[*i])).collect();
        let mut copies: Vec<Found> = alike.iter().filter_map(|i| mark.found(mark.away(&rest[*i])?, 0.35, &sheet)).collect();
        mark.look_on(&mut copies, &sheet);
        let whole: Vec<ReadLine> = copies.iter().filter_map(|found| mark.copy(found, &rest)).filter(|line| told.share(&line.at) < 0.5).collect();
        if whole.len() < 2 {
            // It is on the page once after all.
            let line = rest.swap_remove(clearest);
            told.take(&line.at);
            out.push(line);
            continue;
        }
        // What the copies say was read there before.
        whole.iter().for_each(|line| told.take(&line.at));
        rest.swap_remove(clearest);
        rest.retain(|line| told.share(&line.at) < 0.5);
        out.extend(whole);
    }
    // What was found twice is there once.
    rest.sort_by(|a, b| (b.sure * b.chars.len() as f32).total_cmp(&(a.sure * a.chars.len() as f32)));
    for line in rest {
        if told.share(&line.at) < 0.5 {
            told.take(&line.at);
            out.push(line);
        }
    }
    out
}

/// The clearest line of the text that is there most often: word for word, or if there is none, give or take a letter or a number
/// that counts the copies.
fn clearest(lines: &[ReadLine], sheet: &Sheet) -> Option<usize> {
    let fit = |line: &&ReadLine| line.chars.len() >= SHORTEST && line.sure > 85.0 && !line.copy;
    let same = |a: &ReadLine, b: &ReadLine| a.chars.iter().map(|c| c.0).eq(b.chars.iter().map(|c| c.0));
    let alike = |a: &ReadLine, b: &ReadLine| {
        let (long, short) = (a.chars.len().max(b.chars.len()), a.chars.len().min(b.chars.len()));
        3 * short >= 2 * long && 3 * in_both(&a.chars, &b.chars).len() >= 2 * long
    };
    let count = |other: &dyn Fn(&ReadLine, &ReadLine) -> bool| -> Vec<usize> {
        let of = |line: &ReadLine| lines.iter().filter(fit).filter(|own| other(line, own)).count();
        lines.iter().map(|line| if fit(&line) { of(line) } else { 0 }).collect()
    };
    let counts = Some(count(&same)).filter(|counts| counts.iter().any(|n| *n > 1)).unwrap_or_else(|| count(&alike));
    let open = |line: &ReadLine| {
        let tilted = directions::tilted(&line.at);
        let within = tilted.corners().iter().all(|[x, y]| sheet.at([*x as f32, *y as f32]).is_some());
        let (mut own, mut other) = (0, 0);
        let [w, h] = [line.at.width(), line.at.height()];
        for k in 0..400 {
            let place = |i: usize| (i as f32 + 0.5) / 20.0 - 0.5;
            let p = directions::point(&line.at, place(k % 20) * w, place(k / 20) * h);
            match sheet.at([p.x, p.y]) {
                Some(v) if v == sheet.own => own += 1,
                Some(NONE) | None => {}
                Some(_) => other += 1,
            }
        }
        f32::from(u8::from(within)) + own as f32 / (own + 4 * other).max(1) as f32
    };
    // The longest that are there twice: a part of a mark is there often, too.
    let candidates = (0..lines.len()).filter(|i| counts[*i] >= 2);
    let weight = |i: usize| counts[i] * lines[i].chars.len();
    let best = candidates.clone().map(weight).max()?;
    candidates
        .filter(|i| 2 * weight(*i) >= best)
        .map(|i| (i, lines[i].chars.len(), open(&lines[i]) + lines[i].sure / 100.0))
        .max_by(|a, b| a.1.cmp(&b.1).then(a.2.total_cmp(&b.2)))
        .map(|(i, ..)| i)
}

/// The characters `a` and `b` have in common, in order: which each is of the two.
fn in_both(a: &[Char], b: &[Char]) -> Vec<(usize, usize)> {
    let mut best = vec![vec![0u16; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for k in (0..b.len()).rev() {
            best[i][k] = if a[i].0 == b[k].0 { best[i + 1][k + 1] + 1 } else { best[i + 1][k].max(best[i][k + 1]) };
        }
    }
    let (mut i, mut k, mut out) = (0, 0, Vec::new());
    while i < a.len() && k < b.len() {
        if a[i].0 == b[k].0 {
            out.push((i, k));
            (i, k) = (i + 1, k + 1);
        } else if best[i + 1][k] >= best[i][k + 1] {
            i += 1;
        } else {
            k += 1;
        }
    }
    out
}

impl Mark {
    fn of(line: ReadLine, sheet: &Sheet) -> Mark {
        let (w, h) = (line.at.width(), line.at.height());
        let of = |u: f32| line.chars.iter().position(|(_, _, [from, to])| (*from..*to).contains(&(u + 0.5 * w)));
        let step = ((w * h) / 9000.0).sqrt().max(1.0);
        let (mut ink, mut bare) = (Vec::new(), Vec::new());
        let (columns, rows) = ((w / step) as usize, (h / step) as usize);
        for k in 0..columns * rows {
            let (u, v) = (((k % columns) as f32 + 0.5) * step - 0.5 * w, ((k / columns) as f32 + 0.5) * step - 0.5 * h);
            let p = directions::point(&line.at, u, v);
            let place = [p.x - line.at.center().x, p.y - line.at.center().y];
            let Some(char) = of(u) else { continue };
            if sheet.at([p.x, p.y]) == Some(sheet.own) {
                ink.push((place, char));
            } else if !sheet.near([p.x, p.y]) {
                bare.push((place, char));
            }
        }
        Mark { line, ink, bare }
    }

    /// Whether `other` lies as the mark does, is as large and says some of the same.
    fn is_like(&self, other: &ReadLine) -> bool {
        let turned = ((directions::falls(&self.line.at) - directions::falls(&other.at) + 180.0).rem_euclid(360.0) - 180.0).abs();
        let high = other.at.height() / self.line.at.height();
        turned < 2.0 && (0.6..1.6).contains(&high) && in_both(&self.line.chars, &other.chars).len() * 2 >= other.chars.len().max(2)
    }

    /// How far `other` is from the mark, by the characters they have in common.
    fn away(&self, other: &ReadLine) -> Option<[f32; 2]> {
        let middle = |line: &ReadLine, i: usize| line.chars.get(i).map(|(_, _, [a, b])| 0.5 * (a + b) - 0.5 * line.at.width());
        let mut along: Vec<f32> =
            in_both(&self.line.chars, &other.chars).into_iter().filter_map(|(i, k)| Some(middle(other, k)? - middle(&self.line, i)?)).collect();
        along.sort_by(f32::total_cmp);
        let along = along.get(along.len() / 2)?;
        let to = directions::point(&other.at, *along, 0.0);
        let from = self.line.at.center();
        Some([to.x - from.x, to.y - from.y])
    }

    /// How well the mark is where `shift` takes it: the share of its ink that is there, less that of its bare places that has ink.
    fn fits(&self, shift: [f32; 2], sheet: &Sheet, every: usize) -> f32 {
        let moved = |p: &[f32; 2]| [p[0] + self.line.at.center().x + shift[0], p[1] + self.line.at.center().y + shift[1]];
        let share = |places: &mut dyn Iterator<Item = [f32; 2]>| {
            let (mut own, mut all) = (0, 0);
            for v in places.filter_map(|p| sheet.at(p)) {
                own += usize::from(v == sheet.own);
                all += usize::from(v == sheet.own || v == NONE);
            }
            if all < 12 { 0.0 } else { own as f32 / all as f32 }
        };
        let ink = share(&mut self.ink.iter().step_by(every).map(|(p, _)| moved(p)));
        ink - share(&mut self.bare.iter().step_by(every).map(|(p, _)| moved(p)))
    }

    /// The copy that is about `shift` away, within `room` of the mark's height.
    fn found(&self, shift: [f32; 2], room: f32, sheet: &Sheet) -> Option<Found> {
        let high = self.line.at.height();
        let mut best = (self.fits(shift, sheet, 1), shift);
        let mut step = (0.05 * high).max(2.0);
        let mut reach = room * high;
        let mut every = (self.ink.len() / 250).max(1);
        while step >= 1.0 {
            let n = (reach / step).ceil() as i32;
            let from = best.1;
            let mut round = (self.fits(from, sheet, every), from);
            for (i, k) in (-n..=n).flat_map(|i| (-n..=n).map(move |k| (i, k))) {
                let to = [from[0] + i as f32 * step, from[1] + k as f32 * step];
                let fit = self.fits(to, sheet, every);
                if fit > round.0 {
                    round = (fit, to);
                }
            }
            best = round;
            (reach, step, every) = (step, if step > 2.0 { (0.25 * step).max(2.0) } else { 0.5 * step }, 1);
        }
        let shift = best.1;
        let moved = |p: &[f32; 2]| [p[0] + self.line.at.center().x + shift[0], p[1] + self.line.at.center().y + shift[1]];
        let mut counts = vec![[0usize; 4]; self.line.chars.len()];
        for (p, char) in &self.ink {
            let seen = match sheet.at(moved(p)) {
                None => 3,
                _ if sheet.near(moved(p)) => 0,
                Some(NONE) => 1,
                Some(_) => 2,
            };
            counts[*char][seen] += 1;
        }
        // Where a letter has none: how much ink is there, of all that is seen.
        let mut besides = vec![[0usize; 2]; self.line.chars.len()];
        for (p, char) in &self.bare {
            match sheet.at(moved(p)) {
                Some(v) if v == sheet.own => besides[*char][0] += 1,
                Some(NONE) => besides[*char][1] += 1,
                _ => {}
            }
        }
        let seen = counts.iter().zip(&besides).map(|([own, none, hidden, off], [ink, bare])| {
            let (seen, all) = (own + none, own + none + hidden + off);
            match () {
                // Of a letter that runs off the page most has to be there.
                () if 10 * off > 3 * all => Seen::Off,
                () if all == 0 || 4 * seen < all || seen < 4 => Seen::Hidden,
                () => Seen::Share((*own as f32 / seen as f32 - 1.5 * *ink as f32 / (ink + bare).max(1) as f32).max(0.0)),
            }
        });
        let found = Found { shift, seen: seen.collect() };
        let clear = |bar: f32| found.seen.iter().filter(|s| matches!(s, Seen::Share(v) if *v >= bar)).count();
        let read = found.seen.iter().filter(|s| matches!(s, Seen::Share(_))).count();
        (clear(SAME) >= 1 && 3 * clear(SAME) >= 2 * read && best.0 > 0.35).then_some(found)
    }

    /// Look for copies as far from those there are as two others are from each other.
    fn look_on(&self, copies: &mut Vec<Found>, sheet: &Sheet) {
        let near = |a: [f32; 2], b: [f32; 2], room: f32| (a[0] - b[0]).hypot(a[1] - b[1]) < room;
        let (high, wide) = (self.line.at.height(), self.line.at.width());
        let mut only: Vec<Found> = Vec::new();
        for found in copies.drain(..) {
            if !only.iter().any(|other| near(other.shift, found.shift, 0.5 * high)) {
                only.push(found);
            }
        }
        *copies = only;
        // The steps that are there twice, the shortest first.
        let mut steps: Vec<([f32; 2], usize)> = Vec::new();
        let shifts: Vec<[f32; 2]> = copies.iter().take(60).map(|f| f.shift).collect();
        for (a, b) in shifts.iter().flat_map(|a| shifts.iter().map(move |b| (a, b))) {
            let step = [b[0] - a[0], b[1] - a[1]];
            if near(step, [0.0; 2], 0.5 * high) || !near(step, [0.0; 2], 4.0 * wide) {
                continue;
            }
            match steps.iter_mut().find(|(known, _)| near(*known, step, 0.25 * high)) {
                Some((_, count)) => *count += 1,
                None => steps.push((step, 1)),
            }
        }
        steps.retain(|(_, count)| *count >= 2);
        steps.sort_by(|a, b| a.0[0].hypot(a.0[1]).total_cmp(&b.0[0].hypot(b.0[1])));
        steps.truncate(8);
        let mut tried: Vec<[f32; 2]> = Vec::new();
        let mut at = 0;
        while at < copies.len() && copies.len() < 400 {
            let from = copies[at].shift;
            at += 1;
            for (step, _) in &steps {
                let to = [from[0] + step[0], from[1] + step[1]];
                if copies.iter().any(|c| near(c.shift, to, 0.5 * high)) || tried.iter().any(|t| near(*t, to, 0.25 * high)) {
                    continue;
                }
                tried.push(to);
                copies.extend(self.found(to, 0.2, sheet));
            }
        }
    }

    /// The line at `found`. `read`: the lines read before, which know a letter that isn't the mark's.
    fn copy(&self, found: &Found, read: &[ReadLine]) -> Option<ReadLine> {
        let centre = self.line.at.center();
        let moved = |p: PointF| PointF::from_yx(p.y + found.shift[1], p.x + found.shift[0]);
        let here = read.iter().find(|line| {
            let off = self.away(line).filter(|_| self.is_like(line)).map(|away| (away[0] - found.shift[0]).hypot(away[1] - found.shift[1]));
            off.is_some_and(|off| off < 0.4 * self.line.at.height())
        });
        // What was read in the place of the mark's character `i`.
        let own = |i: usize| {
            let middle = 0.5 * (self.line.chars[i].2[0] + self.line.chars[i].2[1]) - 0.5 * self.line.at.width();
            let line = here?;
            let place = |c: &Char| {
                let p = directions::point(&line.at, 0.5 * (c.2[0] + c.2[1]) - 0.5 * line.at.width(), 0.0);
                let q = directions::point(&self.line.at, middle, 0.0);
                (p.x - q.x - found.shift[0]).hypot(p.y - q.y - found.shift[1])
            };
            let nearest = line.chars.iter().min_by(|a, b| place(a).total_cmp(&place(b)))?;
            (place(nearest) < 0.3 * line.at.height()).then_some((nearest.0, nearest.1))
        };
        let says = |i: usize| {
            let (char, sure, _) = self.line.chars[i];
            match (found.seen[i], own(i)) {
                (Seen::Off, _) => None,
                (Seen::Hidden, _) => Some((char, sure.min(0.7))),
                // A number that counts the copies is another in each.
                (Seen::Share(v), Some((other, clear)))
                    if other != char && (v < SAME || v < 0.9 && clear > v && char.is_ascii_alphanumeric() && other.is_ascii_alphanumeric()) =>
                {
                    Some((other, clear))
                }
                (Seen::Share(v), Some(_)) => Some((char, sure.min(v.max(0.7)))),
                (Seen::Share(v), None) => (v >= 0.4).then_some((char, sure.min(v.max(0.5)))),
            }
        };
        let says: Vec<Option<(char, f32)>> = (0..self.line.chars.len()).map(says).collect();
        // The longest stretch of letters on the page that starts and ends with one that is there, seen or hidden. One or two in it
        // may be hard to make out.
        let mut best = 0..0;
        for from in (0..says.len()).filter(|i| says[*i].is_some()) {
            let mut end = from + 1;
            while let Some(next) = (end..(end + 3).min(says.len())).take_while(|i| found.seen[*i] != Seen::Off).find(|i| says[*i].is_some()) {
                end = next + 1;
            }
            if end - from > best.len() {
                best = from..end;
            }
        }
        let clear = best.clone().filter(|i| matches!(found.seen[*i], Seen::Share(v) if v >= SAME)).count();
        if clear == 0 || 3 * clear < best.len() {
            return None;
        }
        let start = self.line.chars.get(best.start)?.2[0];
        let chars = best.clone().map(|i| {
            let (char, _, [from, to]) = self.line.chars[i];
            let (char, sure) = says[i].unwrap_or((char, 0.3));
            (char, sure, [from - start, to - start])
        });
        let chars: Vec<Char> = chars.collect();
        let mut line = Vec::new();
        let mut at = 0;
        for word in &self.line.line.words {
            let count = word.text.chars().count();
            let own = at.max(best.start)..(at + count).min(best.end);
            let all = at..at + count;
            at += count;
            if own.is_empty() {
                continue;
            }
            let frame = word.at();
            // The part of the word that is on the page.
            let edge = |i: usize, end: usize| f64::from(self.line.chars[i].2[end] - self.line.chars[all.start].2[0]);
            let whole = edge(all.end - 1, 1).max(1e-3);
            let (from, to) = (
                if own.start == all.start { 0.0 } else { edge(own.start, 0) / whole },
                if own.end == all.end { 1.0 } else { edge(own.end - 1, 1) / whole },
            );
            let part = frame.part([from * frame.size[0], 0.0, to * frame.size[0], frame.size[1]]);
            let part =
                halopdf_geom::Tilted { origin: [part.origin[0] + f64::from(found.shift[0]), part.origin[1] + f64::from(found.shift[1])], ..part };
            let letters = &chars[own.start - best.start..own.end - best.start];
            let sure = letters.iter().map(|c| c.1).sum::<f32>() / letters.len() as f32;
            line.push(Word::tilted(letters.iter().map(|c| c.0).collect::<String>(), part, &word.source).with_confidence(100.0 * sure));
        }
        let to = chars.last()?.2[1];
        let whole = best == (0..self.line.chars.len());
        let middle = if whole { centre } else { directions::point(&self.line.at, start + 0.5 * to - 0.5 * self.line.at.width(), 0.0) };
        let long = if whole { self.line.at.width() } else { to };
        // A whole one keeps the room before its first character.
        let chars = if whole { chars.into_iter().map(|(c, sure, [a, b])| (c, sure, [a + start, b + start])).collect() } else { chars };
        let at = RotatedRect::new(moved(middle), self.line.at.up_axis(), long, self.line.at.height());
        let sure = 100.0 * chars.iter().map(|c| c.1).sum::<f32>() / chars.len() as f32;
        Some(ReadLine { line: Line { words: line }, at, sure, chars, copy: true })
    }
}
