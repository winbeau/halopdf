//! Reads a page on which inks cross: a watermark lies under its text or a seal was pressed over it. Each sheet of ink is read by
//! itself ([`crate::layers`]). Where nothing slanted crosses the text, the page is read as any other, and only the lines that
//! something crosses are looked at again.

use std::cell::OnceCell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use rten_imageproc::{PointF, RotatedRect};

use super::{DETECT_PIXELS, Ends, Found, PpOcr, arranged, is_square, one_word, turned, upright, whole_rows};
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

/// How high most of `lines` are.
fn middle_height(lines: &[ReadLine]) -> Option<f32> {
    let mut heights: Vec<f32> = lines.iter().map(|line| line.at.height()).collect();
    heights.sort_by(f32::total_cmp);
    heights.get(heights.len() / 2).copied()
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
    line.line.words.first().is_some_and(|word| word.tilt.is_some()) && askew(directions::falls(&line.at))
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

/// Which of the sheets from `first` on most of the ink in `at` is on.
fn sheet_of(inks: &Layers, at: &RotatedRect, first: usize) -> Option<usize> {
    let mut counts = vec![0u32; inks.light.len()];
    for own in inks.pixels(at).map(|i| usize::from(inks.whose[i])) {
        if let Some(n) = counts.get_mut(own) {
            *n += 1;
        }
    }
    (first..counts.len()).max_by_key(|own| counts[*own]).filter(|own| counts[*own] > 0)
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

/// The picture of each sheet, made when it is first asked for.
struct Sheets<'a> {
    inks: &'a Layers,
    images: Vec<OnceLock<Option<OcrImage>>>,
}

impl Sheets<'_> {
    fn image(&self, own: usize) -> Result<&OcrImage, OcrError> {
        self.images.get(own).and_then(|image| image.get_or_init(|| self.inks.image(own)).as_ref()).ok_or(OcrError::EmptyImage)
    }
}

impl PpOcr {
    /// The text on a page whose inks cross, `None` for other pages.
    pub(super) fn recognize_inks(&self, image: &OcrImage, found: &Found) -> Result<Option<Vec<Line>>, OcrError> {
        let large = image.rgba().len() / 4 > LARGE;
        let Some(half) = large.then(|| halved(image)).flatten() else { return Ok(self.read_inks(image, found)?.map(|(lines, _)| lines)) };
        // Unless something else is read there, the page is better read as large as it is.
        let small = Found { ocr: self, image: &half, lines: OnceCell::new() };
        let Some((mut lines, true)) = self.read_inks(&half, &small)? else { return Ok(None) };
        for word in lines.iter_mut().flat_map(|line| &mut line.words) {
            word.rect = word.rect.map(|v| 2.0 * v);
            word.tilt = word.tilt.map(|at| Tilted { origin: at.origin.map(|v| 2.0 * v), size: at.size.map(|v| 2.0 * v), ..at });
        }
        Ok(Some(lines))
    }

    /// [`PpOcr::recognize_inks`], and whether it is anything else than the lines `found` say.
    fn read_inks(&self, image: &OcrImage, found: &Found) -> Result<Option<(Vec<Line>, bool)>, OcrError> {
        let Some(inks) = layers(image) else { return Ok(None) };
        let count = inks.light.len();
        let crosses = |own: usize| tangle(&inks.whose, inks.width, own) >= TANGLED;
        if !crosses(0) {
            return Ok(None);
        }
        let sheets = Sheets { inks: &inks, images: (0..count).map(|_| OnceLock::new()).collect() };
        // Letters that stand askew are looked for before anything else.
        let glance = if (1..count).any(|own| inks.leans(own) && crosses(own)) { Some(self.glance(&sheets)?) } else { None };
        if let Some(glance) = glance.as_ref().filter(|glance| glance.iter().any(|at| askew(directions::falls(at)))) {
            if self.slanted_across(&sheets, glance)? {
                return Ok(Some((self.each_sheet(image, found, &sheets, glance)?, true)));
            }
        }
        self.mended(image, found, &sheets, glance).map(Some)
    }

    /// Whether some of the `lines` of the sheets are text that lies askew across that of another.
    fn slanted_across(&self, sheets: &Sheets, lines: &[RotatedRect]) -> Result<bool, OcrError> {
        for own in 1..sheets.images.len() {
            let lines: Vec<RotatedRect> = lines.iter().filter(|at| sheet_of(sheets.inks, at, 1) == Some(own)).copied().collect();
            if lines.is_empty() {
                continue;
            }
            let sheet = sheets.image(own)?;
            for (at, laid) in lines.iter().zip(directions::settled(sheet, &lines)) {
                if !laid.as_ref().is_some_and(|at| askew(directions::falls(at))) || !crossed(sheets.inks, at, own, false) {
                    continue;
                }
                let line = self.line(sheet, at, laid, &mut Ends::default())?;
                if line.is_some_and(|line| line.sure > 80.0 && line.chars.len() > 2 || line.sure > 95.0 && line.chars.len() == 2) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// The text of each sheet. `glance`: the lines seen on all but the first from further away.
    fn each_sheet(&self, image: &OcrImage, found: &Found, sheets: &Sheets, glance: &[RotatedRect]) -> Result<Vec<Line>, OcrError> {
        let inks = sheets.inks;
        let mut lines: Vec<ReadLine> = Vec::new();
        let mut told: Vec<Told> = (0..sheets.images.len()).map(|own| Told::new(inks, own as u8)).collect();
        for own in 0..sheets.images.len() {
            let sheet = sheets.image(own)?;
            let seen = if own == 0 { Vec::new() } else { glance.iter().filter(|at| sheet_of(inks, at, 1) == Some(own)).copied().collect() };
            let boxes = self.closer(sheets, own, seen)?;
            let read = self.lines_with(sheet, &boxes, |_, line| {
                let Some(line) = line else { return Ok(None) };
                // What crosses a line may have taken a part of it along, which the page still has.
                let doubtful = own == 0 && (TEXT..97.0).contains(&line.sure);
                let slanted = line.line.words.iter().any(|word| word.tilt.is_some());
                let both = if doubtful { Some(self.reading_in(&[sheet, image], line.at, slanted)?) } else { None };
                Ok(Some(closed_up(both.filter(|both| both.chars.len() >= line.chars.len()).unwrap_or(line))))
            })?;
            let mut read = self.as_the_page_lies(sheet, read.into_iter().flatten().collect())?;
            read.retain(|line| {
                // What is left of dark print's thin strokes lies as that does, and under it.
                let same = lines.iter().map(|l| &l.at).filter(|l| turned(directions::falls(l), directions::falls(&line.at)) < 8.0);
                let remains = inks.light[own] && directions::covered(&line.at, same) > 0.6;
                says(line) && !remains
            });
            // Of level text a word that is there twice is no mark.
            let (slanted, mut level): (Vec<_>, Vec<_>) = read.into_iter().partition(is_slanted);
            if let Some(usual) = middle_height(&level) {
                level.retain(|line| line.chars.len() > 3 || line.sure > 90.0 || line.at.height() > 0.5 * usual);
            }
            if own > 0
                && let Some(usual) = middle_height(&slanted)
            {
                // Among slanted text a few small level letters are bits of it that other ink cut off.
                level.retain(|line| line.chars.len() > 3 || line.at.height() > 0.6 * usual);
            }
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
        // Text on a panel is on no sheet.
        if inks.panels {
            let known = |at: &RotatedRect| {
                let (taken, all) = told.iter().map(|told| told.count(at)).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
                all > 0 && 2 * taken >= all
            };
            let rest: Vec<RotatedRect> = found.lines()?.iter().filter(|at| !known(at)).copied().collect();
            lines.extend(self.lines(image, &rest)?.into_iter().flatten().filter(says));
        }
        Ok(arranged(once(lines)))
    }

    /// The text of the page as it is, but for the lines that other ink crosses: those are read on their own sheet where that is
    /// clearer, and one that was missed or broken is put in. Whether any was.
    fn mended(&self, image: &OcrImage, found: &Found, sheets: &Sheets, glance: Option<Vec<RotatedRect>>) -> Result<(Vec<Line>, bool), OcrError> {
        let (inks, found) = (sheets.inks, found.lines()?);
        let (again, across) = (AtomicBool::new(false), AtomicBool::new(false));
        let lines = self.lines_with(image, found, |(at, laid), line| {
            let Some(line) = line else { return Ok(None) };
            if line.chars.len() < 3 {
                return Ok(Some(line));
            }
            let Some(own) = sheet_of(inks, &line.at, 0).filter(|own| crossed(inks, &line.at, *own, true)) else { return Ok(Some(line)) };
            across.store(true, Ordering::Relaxed);
            let clearer = self.line(sheets.image(own)?, at, laid, &mut Ends::default())?.map(closed_up);
            let as_good = |again: &ReadLine| {
                let same = again.chars.iter().map(|c| c.0).eq(line.chars.iter().map(|c| c.0));
                // Where a stroke stood between two words they may have been read as one, and a mark under it not at all.
                let more = again.line.words.len().saturating_sub(line.line.words.len());
                let scattered = |line: &ReadLine| 2 * line.line.words.len() > line.chars.len();
                let as_sure = again.sure > line.sure - 0.5;
                match again.chars.len().cmp(&line.chars.len()) {
                    std::cmp::Ordering::Less => false,
                    std::cmp::Ordering::Greater => as_sure,
                    std::cmp::Ordering::Equal if same => as_sure && !scattered(again) && (scattered(&line) || (1..=2).contains(&more)),
                    std::cmp::Ordering::Equal => again.sure > line.sure + 0.5,
                }
            };
            let clearer = clearer.filter(as_good);
            again.fetch_or(clearer.is_some(), Ordering::Relaxed);
            Ok(clearer.or(Some(line)))
        })?;
        let mut lines: Vec<ReadLine> = lines.into_iter().flatten().collect();
        let mut other = again.into_inner();
        // Only what comes across text is worth another look: a seal, or what crosses a line that was found.
        let across = across.into_inner() || glance.is_some();
        if across && missed(found, inks) {
            let boxes = self.rows(sheets.image(0)?, inks.around(0..1, 0.0).as_ref(), 1.0)?;
            other |= self.put_in(&mut lines, &boxes, sheets, 0)?;
        }
        if across {
            let glance = glance.map_or_else(|| self.glance(sheets), Ok)?;
            for own in 1..sheets.images.len() {
                let boxes: Vec<RotatedRect> = glance.iter().filter(|at| sheet_of(inks, at, 1) == Some(own)).copied().collect();
                other |= self.put_in(&mut lines, &boxes, sheets, own)?;
            }
        }
        Ok((arranged(self.as_the_page_lies(image, lines)?), other))
    }

    /// Put the lines in `boxes` of sheet `own` that other ink crosses among `lines`, in the place of the pieces of them.
    /// Whether there were any.
    fn put_in(&self, lines: &mut Vec<ReadLine>, boxes: &[RotatedRect], sheets: &Sheets, own: usize) -> Result<bool, OcrError> {
        let (inks, w) = (sheets.inks, sheets.inks.width);
        // Not those that were found as well, if in pieces.
        let unknown = |at: &&RotatedRect| {
            let ink: Vec<usize> = inks.pixels(at).filter(|i| usize::from(inks.whose[*i]) == own).collect();
            let place = |i: usize| PointF::from_yx((i / w) as f32 + 0.5, (i % w) as f32 + 0.5);
            let known = ink.iter().filter(|i| lines.iter().any(|line| line.at.contains(place(**i)))).count();
            4 * known <= 3 * ink.len()
        };
        let boxes: Vec<RotatedRect> = boxes.iter().filter(|at| crossed(inks, at, own, true)).filter(unknown).copied().collect();
        if boxes.is_empty() {
            return Ok(false);
        }
        let mut any = false;
        let clear = |line: &ReadLine| line.sure > CLEAR && line.chars.len() > 2 || line.sure > 95.0 && line.chars.len() == 2;
        let read = self.lines(sheets.image(own)?, &boxes)?;
        for (at, line) in boxes.iter().zip(read) {
            let Some(line) = line.filter(clear) else { continue };
            let piece = |other: &ReadLine| directions::covered(&other.at, std::iter::once(at)) > 0.6 && sheet_of(inks, &other.at, 0) == Some(own);
            if said(&line) > lines.iter().filter(|other| piece(other)).map(said).sum() {
                lines.retain(|other| !piece(other));
                lines.push(closed_up(line));
                any = true;
            }
        }
        Ok(any)
    }

    fn rows(&self, image: &OcrImage, part: Option<&RotatedRect>, scale: f64) -> Result<Vec<RotatedRect>, OcrError> {
        Ok(whole_rows(self.detect(image, part, scale)?.iter().map(upright).collect()))
    }

    /// The lines on all sheets but the first together, seen from twice as far away, which takes a quarter of the time and shows
    /// which way they run.
    fn glance(&self, sheets: &Sheets) -> Result<Vec<RotatedRect>, OcrError> {
        let mut rgba = sheets.image(1)?.rgba().to_vec();
        for own in 2..sheets.images.len() {
            rgba.iter_mut().zip(sheets.image(own)?.rgba()).for_each(|(all, own)| *all = (*all).min(*own));
        }
        let first = sheets.image(1)?;
        let all = OcrImage::new(first.width(), first.height(), rgba)?;
        let Some(part) = sheets.inks.around(1..sheets.images.len(), 0.0) else { return Ok(Vec::new()) };
        let lines = self.rows(&all, Some(&part), 0.5 * fitting(&part))?;
        self.with_large(&all, &part, lines)
    }

    /// The lines on sheet `own`, of which `seen` were seen from further away. When most are slanted, they are looked for with the
    /// page turned as they lie, which finds them whole.
    fn closer(&self, sheets: &Sheets, own: usize, seen: Vec<RotatedRect>) -> Result<Vec<RotatedRect>, OcrError> {
        let sheet = sheets.image(own)?;
        let Some(part) = sheets.inks.around(own..own + 1, 0.0) else { return Ok(seen) };
        let mut lines = seen;
        if slant(&lines).is_none() {
            let near = self.rows(sheet, Some(&part), 1.0)?;
            lines = self.with_large(sheet, &part, near)?;
        }
        let Some(falls) = slant(&lines) else { return Ok(lines) };
        let mut heights: Vec<f32> = lines.iter().map(RotatedRect::height).collect();
        heights.sort_by(f32::total_cmp);
        let small = heights.get(heights.len() / 4).copied().unwrap_or(0.0);
        let near = self.rows(sheet, sheets.inks.around(own..own + 1, falls).as_ref(), f64::from(48.0 / small.max(1.0)).clamp(0.4, 1.0))?;
        let aside = |at: &RotatedRect| ((directions::falls(at) - falls + 45.0).rem_euclid(90.0) - 45.0).abs() > 8.0;
        let (other, alike): (Vec<_>, Vec<_>) = lines.into_iter().partition(|at| at.width() >= 3.0 * at.height() && aside(at));
        let mut lines: Vec<RotatedRect> = near.into_iter().filter(|at| directions::covered(at, other.iter()) < 0.5).collect();
        let missed: Vec<RotatedRect> = alike.into_iter().filter(|at| directions::covered(at, lines.iter()) < 0.5).collect();
        lines.extend(other);
        lines.extend(missed);
        Ok(lines)
    }

    /// `lines` and those of large letters in `part`, which look like text only from further away.
    fn with_large(&self, sheet: &OcrImage, part: &RotatedRect, mut lines: Vec<RotatedRect>) -> Result<Vec<RotatedRect>, OcrError> {
        for scale in [1.0 / 3.0, 1.0 / 9.0].map(|scale| scale * fitting(part)) {
            for large in self.rows(sheet, Some(part), scale)?.into_iter().filter(|at| f64::from(at.height()) * scale > 32.0) {
                // Its letters may have been found one by one.
                let within = |at: &&RotatedRect| directions::covered(at, std::iter::once(&large)) > 0.7;
                let letters = lines.iter().filter(within).all(|at| at.height() > 0.6 * large.height() && at.width() < 0.8 * large.width());
                if letters && directions::covered(&large, lines.iter().filter(|at| !within(at))) < 0.5 {
                    lines.retain(|at| !within(&at));
                    lines.push(large);
                }
            }
        }
        Ok(lines)
    }
}

/// Whether other ink crosses print of the first sheet where no line was found.
fn missed(found: &[RotatedRect], inks: &Layers) -> bool {
    let mut rest = inks.whose.clone();
    found.iter().flat_map(|at| inks.pixels(at)).for_each(|i| rest[i] = NONE);
    tangle(&rest, inks.width, 0) >= TANGLED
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

/// How large the detector sees all of `part` at most.
fn fitting(part: &RotatedRect) -> f64 {
    (DETECT_PIXELS / f64::from(part.width() * part.height())).sqrt().min(1.0)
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

/// Whether what falls by so many degrees is neither about level nor about turned by a quarter.
fn askew(falls: f32) -> bool {
    ((falls + 45.0).rem_euclid(90.0) - 45.0).abs() > 3.0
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
            at.degrees_to(&word.at()).abs() < 0.5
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
        // Of the two at the left below, text hides much of the first figure.
        for own in ["COPY NO 341", "COPY NO 358", "COPY NO 375", "COPY NO 426"] {
            assert_eq!(texts[5..].iter().filter(|text| *text == own).count(), 1, "{own}: {texts:?}");
        }
    }

    /// A watermark in colour, seen through, and one word so large that it crosses all rows.
    #[test]
    fn coloured_and_very_large_watermarks_are_read_too() {
        for (word, at, size, ink, strength) in
            [("DRAFT", [230.0, 610.0], 290.0, [230, 90, 90], 0.6), ("NO", [360.0, 660.0], 440.0, [204, 204, 208], 1.0)]
        {
            let mut page = page();
            page.set(word, at, -30.0, size, ink, strength);
            let lines = read(&page);
            let texts: Vec<String> = lines.iter().map(Line::text).collect();
            assert_eq!(texts, [&TEXT[..], &[word]].concat());
            assert!((falls(&lines[5].words[0]) + 30.0).abs() < 0.5, "{:?}", lines[5]);
        }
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
