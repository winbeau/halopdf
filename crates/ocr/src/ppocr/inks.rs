//! Reads a page on which inks cross: a watermark lies under its text or a seal was pressed over it. Each sheet of ink is read by
//! itself ([`crate::layers`]). Where nothing slanted crosses the text, the page is read as any other, and only the lines that
//! something crosses are looked at again.

use rten_imageproc::{PointF, RotatedRect};

use super::{DETECT_PIXELS, Ends, PpOcr, arranged, is_square, one_word, turned, upright, whole_rows};
use crate::layers::{Layers, NONE, layers};
use crate::marks::{ReadLine, Told, compared};
use crate::{Line, OcrError, OcrImage, Tilted, Word, directions};

/// A page of more pixels is taken apart at half its size, about 200 dpi and more on an A4 page. That takes less time and memory.
const LARGE: usize = 16_000_000;
/// So many pixels where inks cross make it worth a look at the sheets by themselves.
const TANGLED: usize = 60;
/// How sure a line has to be (0–100) to count as text on a sheet.
const TEXT: f32 = 50.0;
/// And to take the place of what was read on the page as it is.
const CLEAR: f32 = 85.0;

/// Whether a line on a sheet is text: a letter by itself may be a stroke of something else.
fn says(line: &ReadLine) -> bool {
    line.sure > if line.chars.len() > 1 { TEXT } else { 90.0 } && line.chars.iter().any(|c| c.0.is_alphanumeric())
}

/// How much a line says, and how surely.
fn said(line: &ReadLine) -> f32 {
    line.sure * line.chars.len() as f32
}

/// `lines` with each slanted one once: print whose colour isn't even may be found on two sheets.
fn once(mut lines: Vec<ReadLine>) -> Vec<ReadLine> {
    lines.sort_by(|a, b| b.copy.cmp(&a.copy).then(said(b).total_cmp(&said(a))));
    let mut out: Vec<ReadLine> = Vec::with_capacity(lines.len());
    for line in lines {
        let same = |other: &&ReadLine| {
            let apart = turned(directions::falls(&line.at), directions::falls(&other.at));
            is_slanted(&line) && apart < 3.0 && line.at.height() > 0.6 * other.at.height()
        };
        if directions::covered(&line.at, out.iter().filter(same).map(|other| &other.at)) < 0.6 {
            out.push(line);
        }
    }
    out
}

/// Whether a line lies askew, neither level nor turned by a quarter.
fn is_slanted(line: &ReadLine) -> bool {
    line.line.words.first().and_then(|word| word.tilt).is_some_and(|at| at.along.iter().all(|v| v.abs() > 0.05))
}

/// The lines on a sheet as a first look finds them.
struct Glance {
    lines: Vec<RotatedRect>,
    /// The way most of them fall, when they are slanted (degrees).
    slant: Option<f32>,
}

/// Where along `row`, which says the sheets the ink there is on, ink `own` and another cross, and in how many pixels: one of them
/// lies between two strokes of the other. Ink that goes on for `long` pixels is no stroke but what the text is printed on.
fn crossings(row: &[u8], own: u8, long: usize) -> impl Iterator<Item = (usize, usize)> {
    let runs = row.chunk_by(|a, b| (*a == NONE) == (*b == NONE)).scan(0, |at, run| {
        let from = *at;
        *at += run.len();
        Some((from, run))
    });
    runs.filter(move |(_, run)| run[0] != NONE && run.len() <= long).filter_map(move |(from, run)| {
        let held = |ours: bool| {
            let outer = |v: &u8| (*v == own) != ours;
            let ends = run.iter().position(outer).zip(run.iter().rposition(outer));
            ends.map_or(0, |(from, to)| run[from..=to].iter().filter(|v| !outer(v)).count())
        };
        let count = held(true) + held(false);
        (count > 0).then_some((from + run.len() / 2, count))
    })
}

/// How many pixels of the page are where the ink of sheet `own` and another cross.
fn tangle(whose: &[u8], w: usize, own: usize) -> usize {
    let long = (w.min(whose.len() / w.max(1)) / 10).max(48);
    whose.chunks_exact(w).flat_map(|row| crossings(row, own as u8, long)).map(|(_, count)| count).sum()
}

/// Which sheet most of the ink in `at` is on.
fn sheet_of(inks: &Layers, at: &RotatedRect) -> Option<usize> {
    let mut counts = vec![0u32; inks.images.len()];
    for own in inks.pixels(at).map(|i| usize::from(inks.whose[i])) {
        if let Some(n) = counts.get_mut(own) {
            *n += 1;
        }
    }
    (0..counts.len()).max_by_key(|own| counts[*own]).filter(|own| counts[*own] > 0)
}

/// Whether other ink crosses the line of sheet `own` in `at`. With `beyond`, only what comes from above or from below the line
/// counts.
fn crossed(inks: &Layers, at: &RotatedRect, own: usize, beyond: bool) -> bool {
    let (w, long, high) = (inks.width, at.width(), at.height());
    let frame = directions::tilted(at);
    // Along the line, in pieces half as long as it is high.
    let mut held = vec![0usize; (2.0 * long / high.max(1.0)).ceil() as usize + 1];
    let rows: Vec<usize> = inks.pixels(at).collect();
    let mut columns = rows.clone();
    columns.sort_unstable_by_key(|i| (i % w, i / w));
    // The rows of the page in the line, and its columns, whichever way the line lies.
    for (pixels, step) in [(rows, 1), (columns, w)] {
        for row in pixels.chunk_by(|a, b| a + step == *b && (step == w || a / w == b / w)) {
            let ink: Vec<u8> = row.iter().map(|i| inks.whose[*i]).collect();
            for (at, count) in crossings(&ink, own as u8, (1.2 * high.min(long)) as usize) {
                let [along, _] = frame.own([(row[at] % w) as f64, (row[at] / w) as f64]);
                if let Some(n) = held.get_mut((2.0 * along.max(0.0) / f64::from(high.max(1.0))) as usize) {
                    *n += count;
                }
            }
        }
    }
    let other = |u: f64, v: f64| {
        let [x, y] = frame.point([u, v]);
        x >= 0.0 && y >= 0.0 && x < w as f64 && inks.whose.get(y as usize * w + x as usize).is_some_and(|v| *v != NONE && usize::from(*v) != own)
    };
    let high = f64::from(high);
    let comes = |piece: usize| {
        (-12..=16).any(|k| {
            let u = (piece as f64 / 2.0 + f64::from(k) / 12.0) * high;
            [0.15, 0.3, 0.45].iter().any(|out| other(u, -out * high) || other(u, (1.0 + out) * high))
        })
    };
    let crossing: usize = held.iter().enumerate().filter(|(piece, n)| **n > 0 && (!beyond || comes(*piece))).map(|(_, n)| n).sum();
    // At least one stroke of a letter.
    crossing as f64 >= (0.01 * high * high).max(12.0)
}

impl PpOcr {
    /// The text on a page whose inks cross, `None` for other pages. `found`: the lines found on the page as it is.
    pub(super) fn recognize_inks(&self, image: &OcrImage, found: &[RotatedRect]) -> Result<Option<Vec<Line>>, OcrError> {
        let large = image.rgba().len() / 4 > LARGE;
        let Some(half) = large.then(|| halved(image)).flatten() else { return Ok(self.read_inks(image, found)?.map(|(lines, _)| lines)) };
        let scaled = |at: &RotatedRect, by: f32| {
            RotatedRect::new(PointF::from_yx(at.center().y * by, at.center().x * by), at.up_axis(), at.width() * by, at.height() * by)
        };
        let found: Vec<RotatedRect> = found.iter().map(|at| scaled(at, 0.5)).collect();
        // Unless that found more, the page is better read as large as it is.
        let Some((mut lines, true)) = self.read_inks(&half, &found)? else { return Ok(None) };
        for word in lines.iter_mut().flat_map(|line| &mut line.words) {
            word.rect = word.rect.map(|v| 2.0 * v);
            word.tilt = word.tilt.map(|at| Tilted { origin: at.origin.map(|v| 2.0 * v), size: at.size.map(|v| 2.0 * v), ..at });
        }
        Ok(Some(lines))
    }

    /// [`PpOcr::recognize_inks`], and whether it is anything else than the lines `found` say.
    fn read_inks(&self, image: &OcrImage, found: &[RotatedRect]) -> Result<Option<(Vec<Line>, bool)>, OcrError> {
        let Some(inks) = layers(image).filter(|inks| tangle(&inks.whose, inks.width, 0) >= TANGLED) else { return Ok(None) };
        let mut ends = Ends::default();
        let mut others = Vec::with_capacity(inks.images.len());
        let mut slanted = false;
        for (own, sheet) in inks.images.iter().enumerate().skip(1) {
            let crosses = tangle(&inks.whose, inks.width, own) >= TANGLED;
            let glance = if crosses { self.glance(sheet)? } else { Glance { lines: Vec::new(), slant: None } };
            for (at, laid) in glance.lines.iter().zip(directions::settled(sheet, &glance.lines)) {
                if slanted || laid.is_none() || !crossed(&inks, at, own, false) {
                    continue;
                }
                slanted = self.line(sheet, at, laid, &mut ends)?.is_some_and(|line| line.sure > 70.0 && line.chars.len() > 1);
            }
            others.push(glance);
        }
        let read = if slanted { (self.each_sheet(image, found, &inks, others)?, true) } else { self.mended(image, found, &inks, &others)? };
        Ok(Some(read))
    }

    /// The text of each sheet, and what else was `found` on the page as it is.
    fn each_sheet(&self, image: &OcrImage, found: &[RotatedRect], inks: &Layers, others: Vec<Glance>) -> Result<Vec<Line>, OcrError> {
        let mut ends = Ends::default();
        let mut lines: Vec<ReadLine> = Vec::new();
        let mut told: Vec<Told> = (0..inks.images.len()).map(|own| Told::new(inks, own as u8)).collect();
        let mut others = others.into_iter();
        for (own, sheet) in inks.images.iter().enumerate() {
            let boxes = match own.checked_sub(1).and_then(|_| others.next()) {
                Some(glance) => self.closer(sheet, glance)?,
                None => {
                    let lines = self.rows(sheet, 0.0, 1.0)?;
                    let slant = slant(&lines);
                    let lines = self.with_large(sheet, lines)?;
                    if slant.is_some() { self.closer(sheet, Glance { lines, slant })? } else { lines }
                }
            };
            let mut read = Vec::new();
            for (at, laid) in boxes.iter().zip(directions::settled(sheet, &boxes)) {
                let Some(line) = self.line(sheet, at, laid, &mut ends)? else { continue };
                // What crosses it may have taken a part of it along.
                let again = if own == 0 && (TEXT..97.0).contains(&line.sure) { self.line(image, at, laid, &mut ends)? } else { None };
                read.push(closed_up(again.filter(|again| again.sure > line.sure && again.chars.len() >= line.chars.len()).unwrap_or(line)));
            }
            let mut read = self.as_the_page_lies(sheet, read)?;
            read.retain(|line| {
                // What is left of dark print's thin strokes lies as that does, and under it.
                let same = lines.iter().map(|l| &l.at).filter(|l| turned(directions::falls(l), directions::falls(&line.at)) < 8.0);
                let remains = inks.light[own] && directions::covered(&line.at, same) > 0.6;
                says(line) && !remains
            });
            // Of level text a word that is there twice is no mark.
            let (slanted, mut level): (Vec<_>, Vec<_>) = read.into_iter().partition(is_slanted);
            let slanted = compared(slanted, inks, own as u8);
            slanted.iter().for_each(|line| told[own].take(&line.at));
            lines.extend(slanted);
            // What says most first: a part of it may have been found by itself, too.
            level.sort_by(|a, b| said(b).total_cmp(&said(a)));
            for line in level {
                if told[own].share(&line.at) < 0.5 {
                    told[own].take(&line.at);
                    lines.push(line);
                }
            }
        }
        let known = |at: &RotatedRect| {
            let (taken, all) = told.iter().map(|told| told.count(at)).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
            all > 0 && 2 * taken >= all
        };
        let rest: Vec<RotatedRect> = found.iter().filter(|at| !known(at)).copied().collect();
        for (at, laid) in rest.iter().zip(directions::settled(image, &rest)) {
            lines.extend(self.line(image, at, laid, &mut ends)?.filter(says));
        }
        Ok(arranged(once(lines)))
    }

    /// The text of the page as it is, but for the lines that other ink crosses: those are read on their own sheet where that is
    /// clearer, and one that was missed or broken is put in. Whether any was.
    fn mended(&self, image: &OcrImage, found: &[RotatedRect], inks: &Layers, others: &[Glance]) -> Result<(Vec<Line>, bool), OcrError> {
        let mut other = false;
        let mut ends = Ends::default();
        let mut lines = Vec::with_capacity(found.len());
        for (at, laid) in found.iter().zip(directions::settled(image, found)) {
            let Some(line) = self.line(image, at, laid, &mut ends)? else { continue };
            let own = sheet_of(inks, &line.at).filter(|own| line.chars.len() > 2 && crossed(inks, &line.at, *own, true));
            let clearer = own.map(|own| self.line(&inks.images[own], at, laid, &mut ends)).transpose()?.flatten();
            let as_good = |again: &ReadLine| {
                let same = again.chars.iter().map(|c| c.0).eq(line.chars.iter().map(|c| c.0));
                // Where a stroke stood between two words they may have been read as one, and a mark under it not at all.
                let parted = again.line.words.len().abs_diff(line.line.words.len());
                let as_sure = again.sure > line.sure - 0.5;
                match again.chars.len().cmp(&line.chars.len()) {
                    std::cmp::Ordering::Less => false,
                    std::cmp::Ordering::Greater => as_sure,
                    std::cmp::Ordering::Equal if same => as_sure && (1..=2).contains(&parted),
                    std::cmp::Ordering::Equal => again.sure > line.sure + 0.5,
                }
            };
            let clearer = clearer.map(closed_up).filter(as_good);
            other |= clearer.is_some();
            lines.push(clearer.unwrap_or(line));
        }
        if self.missed(found, inks) {
            let boxes = self.rows(&inks.images[0], 0.0, 1.0)?;
            other |= self.put_in(&mut lines, &boxes, inks, 0, &mut ends)?;
        }
        for (own, glance) in others.iter().enumerate() {
            other |= self.put_in(&mut lines, &glance.lines, inks, own + 1, &mut ends)?;
        }
        Ok((arranged(self.as_the_page_lies(image, lines)?), other))
    }

    /// Whether other ink crosses print where no line was found.
    fn missed(&self, found: &[RotatedRect], inks: &Layers) -> bool {
        let mut rest = inks.whose.clone();
        found.iter().flat_map(|at| inks.pixels(at)).for_each(|i| rest[i] = NONE);
        tangle(&rest, inks.width, 0) >= TANGLED
    }

    /// Put the lines in `boxes` of sheet `own` that other ink crosses among `lines`, in the place of the pieces of them.
    /// Whether there were any.
    fn put_in(&self, lines: &mut Vec<ReadLine>, boxes: &[RotatedRect], inks: &Layers, own: usize, ends: &mut Ends) -> Result<bool, OcrError> {
        let mut any = false;
        let ink = |at: &RotatedRect| inks.pixels(at).filter(|i| usize::from(inks.whose[*i]) == own).collect::<Vec<_>>();
        for (at, laid) in boxes.iter().zip(directions::settled(&inks.images[own], boxes)) {
            if !crossed(inks, at, own, true) {
                continue;
            }
            // Found as well as this, if in pieces.
            let ink = ink(at);
            let w = inks.width;
            let known = |i: &&usize| lines.iter().any(|line| line.at.contains(PointF::from_yx((**i / w) as f32 + 0.5, (**i % w) as f32 + 0.5)));
            if 4 * ink.iter().filter(known).count() > 3 * ink.len() {
                continue;
            }
            let clear = |line: &ReadLine| line.sure > CLEAR && line.chars.len() > 2 || line.sure > 95.0 && line.chars.len() == 2;
            let Some(line) = self.line(&inks.images[own], at, laid, ends)?.filter(clear) else { continue };
            let piece = |other: &ReadLine| directions::covered(&other.at, std::iter::once(at)) > 0.6 && sheet_of(inks, &other.at) == Some(own);
            if said(&line) > lines.iter().filter(|other| piece(other)).map(said).sum() {
                lines.retain(|other| !piece(other));
                lines.push(closed_up(line));
                any = true;
            }
        }
        Ok(any)
    }

    fn rows(&self, image: &OcrImage, falls: f32, scale: f64) -> Result<Vec<RotatedRect>, OcrError> {
        Ok(whole_rows(self.detect(image, falls, scale)?.iter().map(upright).collect()))
    }

    /// A look at a sheet from twice as far away, which takes a quarter of the time and shows which way its lines run.
    fn glance(&self, sheet: &OcrImage) -> Result<Glance, OcrError> {
        let lines = self.rows(sheet, 0.0, 0.5 * whole(sheet))?;
        Ok(Glance { slant: slant(&lines), lines: self.with_large(sheet, lines)? })
    }

    /// The lines on a sheet that was glanced at. When most are slanted, they are looked for with the page turned as they lie,
    /// which finds them whole.
    fn closer(&self, sheet: &OcrImage, glance: Glance) -> Result<Vec<RotatedRect>, OcrError> {
        let Some(falls) = glance.slant else {
            // Large enough to be seen well from there.
            if !glance.lines.is_empty() && glance.lines.iter().all(|at| at.height() > 48.0) {
                return Ok(glance.lines);
            }
            let lines = self.rows(sheet, 0.0, 1.0)?;
            return self.with_large(sheet, lines);
        };
        let mut heights: Vec<f32> = glance.lines.iter().map(RotatedRect::height).collect();
        heights.sort_by(f32::total_cmp);
        let small = heights.get(heights.len() / 4).copied().unwrap_or(0.0);
        let near = self.rows(sheet, falls, f64::from(48.0 / small.max(1.0)).clamp(0.4, 1.0))?;
        let aside = |at: &RotatedRect| ((directions::falls(at) - falls + 45.0).rem_euclid(90.0) - 45.0).abs() > 8.0;
        let (other, alike): (Vec<_>, Vec<_>) = glance.lines.into_iter().partition(|at| at.width() >= 3.0 * at.height() && aside(at));
        let mut lines: Vec<RotatedRect> = near.into_iter().filter(|at| directions::covered(at, other.iter()) < 0.5).collect();
        let missed: Vec<RotatedRect> = alike.into_iter().filter(|at| directions::covered(at, lines.iter()) < 0.5).collect();
        lines.extend(other);
        lines.extend(missed);
        Ok(lines)
    }

    /// `lines` and those of large letters, which look like text only from further away.
    fn with_large(&self, sheet: &OcrImage, mut lines: Vec<RotatedRect>) -> Result<Vec<RotatedRect>, OcrError> {
        for scale in [1.0 / 3.0, 1.0 / 9.0].map(|scale| scale * whole(sheet)) {
            for large in self.rows(sheet, 0.0, scale)?.into_iter().filter(|at| f64::from(at.height()) * scale > 32.0) {
                // Its letters may have been found one by one.
                let part = |at: &&RotatedRect| directions::covered(at, std::iter::once(&large)) > 0.7;
                let letters = lines.iter().filter(part).all(|at| at.height() > 0.6 * large.height() && at.width() < 0.8 * large.width());
                if letters && directions::covered(&large, lines.iter().filter(|at| !part(at))) < 0.5 {
                    lines.retain(|at| !part(&at));
                    lines.push(large);
                }
            }
        }
        Ok(lines)
    }
}

/// How large the detector sees all of `image` at most.
fn whole(image: &OcrImage) -> f64 {
    (DETECT_PIXELS / (image.rgba().len() as f64 / 4.0)).sqrt().min(1.0)
}

/// `line` with the words of square characters put together that a stroke taken off between them seems to part: a real space is
/// wider.
fn closed_up(mut line: ReadLine) -> ReadLine {
    let middles: Vec<(char, f32)> = line.chars.iter().map(|(c, _, [from, to])| (*c, 0.5 * (from + to))).collect();
    let mut apart: Vec<f32> = middles.windows(2).filter(|p| is_square(p[0].0) && is_square(p[1].0)).map(|p| p[1].1 - p[0].1).collect();
    apart.sort_by(f32::total_cmp);
    let Some(usual) = apart.get(apart.len() / 2).copied() else { return line };
    let mut words: Vec<Word> = Vec::with_capacity(line.line.words.len());
    let mut at = 0usize;
    for word in line.line.words {
        let pair = at.checked_sub(1).and_then(|before| Some((middles.get(before)?, middles.get(at)?)));
        let near = pair.is_some_and(|(a, b)| is_square(a.0) && is_square(b.0) && b.1 - a.1 < 1.45 * usual);
        at += word.text.chars().count();
        match words.last_mut().filter(|_| near) {
            Some(last) => *last = one_word(last, &word),
            None => words.push(word),
        }
    }
    line.line.words = words;
    line
}

/// `image` at half its size.
fn halved(image: &OcrImage) -> Option<OcrImage> {
    let (w, h) = (image.width() as usize / 2, image.height() as usize / 2);
    let pixels = image.rgba().as_chunks::<4>().0;
    let wide = image.width() as usize;
    let mut out = Vec::with_capacity(4 * w * h);
    for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (2 * x, 2 * y))) {
        let four = [y * wide + x, y * wide + x + 1, (y + 1) * wide + x, (y + 1) * wide + x + 1].map(|i| pixels.get(i).copied().unwrap_or([255; 4]));
        out.extend([0, 1, 2, 3].map(|c| (four.iter().map(|p| u16::from(p[c])).sum::<u16>() / 4) as u8));
    }
    OcrImage::new(w as u32, h as u32, out).ok()
}

/// The way most of `lines` fall, when they are slanted.
fn slant(lines: &[RotatedRect]) -> Option<f32> {
    directions::directions(lines).into_iter().next().filter(|falls| falls.abs() > 5.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_page::Page;

    const BLACK: [u8; 3] = [20, 20, 24];
    const TEXT: [&str; 5] = [
        "The meeting starts at nine in the large hall",
        "Bring the signed papers and a second copy",
        "Rooms are on the third floor behind the stairs",
        "Lunch is served from twelve until half past one",
        "The last train to the city leaves at seven",
    ];

    fn page() -> Page {
        let mut page = Page::new(1200, 640);
        TEXT.iter().enumerate().for_each(|(i, text)| _ = page.set(text, [90.0, 120.0 + 105.0 * i as f64], 0.0, 40.0, BLACK, 1.0));
        page
    }

    fn read(page: &Page) -> Vec<Line> {
        PpOcr::find().unwrap().recognize(&page.image()).unwrap()
    }

    fn falls(word: &Word) -> f64 {
        let along = word.at().along;
        along[1].atan2(along[0]).to_degrees()
    }

    /// Whether `line` lies as `at` does: within a degree, and its middle within a quarter of its height across.
    fn lies(line: &Line, at: &crate::Tilted) -> bool {
        line.words.iter().all(|word| {
            let middle = at.own(word.at().centre());
            at.degrees_to(&word.at()).abs() < 1.0
                && (middle[1] - 0.5 * at.size[1]).abs() < 0.25 * at.size[1]
                && (0.0..at.size[0]).contains(&middle[0])
        })
    }

    /// Strokes on both sides of a letter cross it; one beside it doesn't, nor does what it is printed on.
    #[test]
    fn a_stroke_goes_on_past_what_it_crosses() {
        let n = NONE;
        let between = |row: &[u8], own: u8, long: usize| crossings(row, own, long).map(|(_, count)| count).sum::<usize>();
        assert_eq!(between(&[n, 1, 1, 0, 0, 0, 1, n], 0, 10), 3);
        assert_eq!(between(&[n, 1, 1, 0, 0, 0, 1, n], 1, 10), 3, "whichever is asked for");
        assert_eq!(between(&[n, 1, 1, 0, 0, 0, n, 1, n], 0, 10), 0);
        assert_eq!(between(&[1, 1, 1, 1, 0, 0, 1, 1, 1, 1, 1, 1], 0, 10), 0);
    }

    /// Four characters an em apart, a little more after the first and a space after the third.
    #[test]
    fn square_characters_a_little_apart_are_one_word() {
        let word = |text: &str, left: f32, right: f32| Word::new(text, [left, 0.0, right, 20.0], "ppocr").with_confidence(90.0);
        let chars = [('一', 10.0), ('二', 34.0), ('三', 54.0), ('四', 84.0), ('五', 104.0), ('六', 124.0)];
        let line = ReadLine {
            line: Line { words: vec![word("一", 0.0, 20.0), word("二三", 24.0, 64.0), word("四五六", 74.0, 134.0)] },
            at: RotatedRect::new(PointF::from_yx(10.0, 67.0), rten_imageproc::Vec2::from_yx(-1.0, 0.0), 134.0, 20.0),
            sure: 90.0,
            chars: chars.map(|(c, x)| (c, 0.9, [x - 10.0, x + 10.0])).to_vec(),
            copy: false,
        };
        let line = closed_up(line).line;
        assert_eq!((line.text().as_str(), line.words[0].rect), ("一二三 四五六", [0.0, 0.0, 64.0, 20.0]));
    }

    /// Every row under a grey watermark that climbs across all of them is read as without it, and after the text each copy of
    /// the watermark, along its slant; one that runs off the page says what is on it.
    #[test]
    fn text_and_the_watermark_that_crosses_it_are_read_apart() {
        let mut page = page();
        let places = [[60.0, 420.0], [430.0, 440.0], [800.0, 460.0], [250.0, 630.0], [640.0, 720.0], [140.0, 170.0], [540.0, 190.0], [930.0, 230.0]];
        let marks: Vec<_> = places.iter().map(|at| page.set("SAMPLE 2026", *at, -35.0, 52.0, [120, 120, 126], 1.0)).collect();
        let lines = read(&page);
        let texts: Vec<String> = lines.iter().map(Line::text).collect();
        assert_eq!(texts[..5], TEXT, "{texts:?}");
        assert!(lines[..5].iter().flat_map(|l| &l.words).all(|w| w.tilt.is_none()));
        for mark in &marks {
            let own = lines[5..].iter().find(|line| lies(line, mark)).unwrap_or_else(|| panic!("no line at {mark:?}: {texts:?}"));
            let inside = mark.corners().iter().all(|[x, y]| (0.0..1200.0).contains(x) && (0.0..640.0).contains(y));
            assert!(if inside { own.text() == "SAMPLE 2026" } else { "SAMPLE 2026".contains(&own.text()) }, "{texts:?}");
        }
        assert!(lines.iter().flat_map(|l| &l.words).all(|w| w.confidence.is_some()));
    }

    /// The copies of a watermark may be numbered: a figure that is seen is not made that of another copy.
    #[test]
    fn a_number_that_is_another_in_each_copy_stays() {
        let mut page = page();
        for i in 0..6 {
            page.set(
                &format!("COPY NO {}", 341 + 17 * i),
                [60.0 + 370.0 * f64::from(i % 3), 310.0 + 262.0 * f64::from(i / 3)],
                -30.0,
                50.0,
                [130, 130, 134],
                1.0,
            );
        }
        let texts: Vec<String> = read(&page).iter().map(Line::text).collect();
        assert_eq!(texts[..5], TEXT, "{texts:?}");
        // Of the one at the left below, text hides much of the first figure.
        for own in ["COPY NO 341", "COPY NO 358", "COPY NO 375", "COPY NO 409", "COPY NO 426"] {
            assert_eq!(texts[5..].iter().filter(|text| *text == own).count(), 1, "{own}: {texts:?}");
        }
    }

    /// A watermark in colour, seen through, and one word so large that it crosses all rows.
    #[test]
    fn coloured_and_very_large_watermarks_are_read_too() {
        let mut page = page();
        page.set("DRAFT", [230.0, 610.0], -30.0, 290.0, [230, 90, 90], 0.6);
        let lines = read(&page);
        let texts: Vec<String> = lines.iter().map(Line::text).collect();
        assert_eq!(texts, [&TEXT[..], &["DRAFT"]].concat());
        assert!((falls(&lines[5].words[0]) + 30.0).abs() < 1.0, "{:?}", lines[5]);
    }

    /// A watermark may be as level as the text it crosses.
    #[test]
    fn a_level_watermark_is_read_beside_its_text() {
        let mut page = page();
        let mark = page.set("DRAFT", [180.0, 440.0], 0.0, 250.0, [176, 176, 182], 1.0);
        let lines = read(&page);
        let texts: Vec<String> = lines.iter().map(Line::text).filter(|text| text != "DRAFT").collect();
        assert_eq!(texts, TEXT);
        assert!(lines.iter().any(|line| line.text() == "DRAFT" && lies(line, &mark)), "{lines:?}");
    }

    /// A page scanned so finely that it is taken apart at half its size has its words where they are.
    #[test]
    fn a_very_large_page_has_its_words_where_they_are() {
        let mut page = Page::new(4200, 4000);
        page.set(TEXT[0], [300.0, 1200.0], 0.0, 130.0, BLACK, 1.0);
        page.set(TEXT[1], [300.0, 1600.0], 0.0, 130.0, BLACK, 1.0);
        let mark = page.set("SAMPLE 2026", [900.0, 1900.0], -35.0, 220.0, [130, 130, 134], 1.0);
        let lines = read(&page);
        assert_eq!(lines.iter().map(Line::text).collect::<Vec<_>>(), [TEXT[0], TEXT[1], "SAMPLE 2026"]);
        assert!(lies(&lines[2], &mark), "{:?}", lines[2]);
        let [left, top, _, bottom] = lines[0].words[0].rect;
        assert!((left - 316.0).abs() < 12.0 && (top - 1105.0).abs() < 12.0 && (bottom - 1200.0).abs() < 12.0, "{:?}", lines[0].words[0]);
    }

    /// A red ring over two rows, as a seal's: they are read as without it, and nothing is made of the ring.
    #[test]
    fn rows_a_seal_was_pressed_on_are_read() {
        let mut page = page();
        page.ring([700.0, 290.0], 130.0, 12.0, [214, 40, 44]);
        let lines = read(&page);
        assert_eq!(lines.iter().map(Line::text).collect::<Vec<_>>(), TEXT);
        assert!(lines.iter().flat_map(|l| &l.words).all(|w| w.tilt.is_none()));
    }

    /// Other colours and lighter print beside the text don't make it a page of several inks, and nothing is read but once.
    #[test]
    fn inks_that_do_not_cross_are_no_layers() {
        let mut page = page();
        page.set("A heading in blue", [90.0, 60.0], 0.0, 34.0, [40, 70, 200], 1.0);
        page.set("and a remark in grey below", [600.0, 610.0], 0.0, 30.0, [150, 150, 150], 1.0);
        assert!(crate::layers::layers(&page.image()).is_none());
        let texts: Vec<String> = read(&page).iter().map(Line::text).collect();
        assert_eq!(texts, [&["A heading in blue"], &TEXT[..], &["and a remark in grey below"]].concat());
    }
}
