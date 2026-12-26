//! Reads a page on which inks cross: a watermark lies under its text or a seal was pressed over it. Each sheet of ink is read by
//! itself ([`crate::layers`]). Where nothing slanted crosses the text, the page is read as any other, and only the lines that
//! something crosses are looked at again.

use rten_imageproc::RotatedRect;

use super::{Ends, PpOcr, arranged, turned, upright, whole_rows};
use crate::layers::{Layers, NONE};
use crate::marks::{ReadLine, Told, compared};
use crate::{Line, OcrError, OcrImage, directions};

/// How sure a line has to be (0–100) to count as text on a sheet.
const TEXT: f32 = 50.0;
/// And to take the place of what was read on the page as it is.
const CLEAR: f32 = 85.0;
/// What a line's box holds of other ink, at least, when that crosses it: a share of its own ink.
const CROSSED: f32 = 0.05;

/// The lines on a sheet as a first look finds them.
struct Glance {
    lines: Vec<RotatedRect>,
    /// The way most of them fall, when they are slanted (degrees).
    slant: Option<f32>,
}

/// The ink in the box of a line.
struct Held {
    /// Of the line's sheet, and of the others.
    own: usize,
    other: usize,
    /// All pixels there.
    all: usize,
}

impl Held {
    fn of(inks: &Layers, at: &RotatedRect, own: usize) -> Held {
        let mut held = Held { own: 0, other: 0, all: 0 };
        for i in inks.pixels(at) {
            held.all += 1;
            match inks.whose[i] {
                NONE => {}
                v if usize::from(v) == own => held.own += 1,
                _ => held.other += 1,
            }
        }
        held
    }

    /// Whether other ink crosses the line, and isn't what it is printed on.
    fn crossed(&self) -> bool {
        self.other as f32 > CROSSED * self.own as f32 && 4 * (self.all - self.own - self.other) > self.all
    }
}

impl PpOcr {
    /// The text on a page whose inks cross. `found`: the lines found on the page as it is.
    pub(super) fn recognize_inks(&self, image: &OcrImage, found: Vec<RotatedRect>, inks: &Layers) -> Result<Vec<Line>, OcrError> {
        let mut ends = Ends::default();
        let mut others = Vec::with_capacity(inks.images.len());
        let mut slanted = false;
        for (own, sheet) in inks.images.iter().enumerate().skip(1) {
            let glance = self.glance(sheet)?;
            for (at, laid) in glance.lines.iter().zip(directions::settled(&glance.lines)) {
                if slanted || laid.is_none() || !Held::of(inks, at, own).crossed() {
                    continue;
                }
                slanted = self.line(sheet, at, laid, &mut ends)?.is_some_and(|line| line.sure > 70.0 && line.chars.len() > 1);
            }
            others.push(glance);
        }
        if slanted { self.each_sheet(image, found, inks, others) } else { self.mended(image, &found, inks, &others) }
    }

    /// The text of each sheet, and what else was `found` on the page as it is.
    fn each_sheet(&self, image: &OcrImage, found: Vec<RotatedRect>, inks: &Layers, others: Vec<Glance>) -> Result<Vec<Line>, OcrError> {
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
            for (at, laid) in boxes.iter().zip(directions::settled(&boxes)) {
                let Some(line) = self.line(sheet, at, laid, &mut ends)?.filter(|l| l.sure > TEXT) else { continue };
                // What is left of dark print's thin strokes lies as that does, and under it.
                let remains = inks.light[own] && {
                    let same = lines.iter().map(|l| &l.at).filter(|l| turned(directions::falls(l), directions::falls(&line.at)) < 8.0);
                    directions::covered(&line.at, same) > 0.6
                };
                if !remains {
                    read.push(line);
                }
            }
            let read = compared(read, inks, own as u8);
            read.iter().for_each(|line| told[own].take(&line.at));
            lines.extend(read);
        }
        let known = |at: &RotatedRect| {
            let (taken, all) = told.iter().map(|told| told.count(at)).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
            2 * taken >= all
        };
        let rest: Vec<RotatedRect> = found.into_iter().filter(|at| !known(at)).collect();
        for (at, laid) in rest.iter().zip(directions::settled(&rest)) {
            lines.extend(self.line(image, at, laid, &mut ends)?.filter(|l| l.sure > TEXT));
        }
        Ok(arranged(lines))
    }

    /// The text of the page as it is, but for the lines that other ink crosses: those are read on their own sheet where that is
    /// clearer, and one that was missed or broken is put in.
    fn mended(&self, image: &OcrImage, found: &[RotatedRect], inks: &Layers, others: &[Glance]) -> Result<Vec<Line>, OcrError> {
        let mut ends = Ends::default();
        let mut lines = Vec::with_capacity(found.len());
        for (at, laid) in found.iter().zip(directions::settled(found)) {
            let Some(line) = self.line(image, at, laid, &mut ends)? else { continue };
            let sheets = inks.images.iter().enumerate().map(|(own, sheet)| (Held::of(inks, &line.at, own), sheet));
            let own = sheets.max_by_key(|(held, _)| held.own).filter(|(held, _)| line.sure < 97.0 && held.crossed());
            let clearer = own.map(|(_, sheet)| self.line(sheet, at, laid, &mut ends)).transpose()?.flatten();
            lines.push(clearer.filter(|again| again.sure > line.sure + 2.0 && again.chars.len() >= line.chars.len()).unwrap_or(line));
        }
        if self.missed(found, inks) {
            let boxes = self.rows(&inks.images[0], 0.0, 1.0)?;
            self.put_in(&mut lines, &boxes, inks, 0, &mut ends)?;
        }
        for (own, glance) in others.iter().enumerate() {
            self.put_in(&mut lines, &glance.lines, inks, own + 1, &mut ends)?;
        }
        Ok(arranged(lines))
    }

    /// Whether other ink crosses print of the first sheet where no line was found.
    fn missed(&self, found: &[RotatedRect], inks: &Layers) -> bool {
        const REACH: usize = 4;
        let mut seen = vec![false; inks.whose.len()];
        found.iter().flat_map(|at| inks.pixels(at)).for_each(|i| seen[i] = true);
        let w = inks.width;
        let crosses = |i: usize| {
            let beside = [i.checked_sub(REACH), Some(i + REACH), i.checked_sub(REACH * w), Some(i + REACH * w)];
            beside.into_iter().flatten().filter_map(|k| inks.whose.get(k)).any(|v| *v != NONE && *v != 0)
        };
        (0..seen.len()).filter(|i| !seen[*i] && inks.whose[*i] == 0 && crosses(*i)).nth(300).is_some()
    }

    /// Put the lines in `boxes` of sheet `own` that other ink crosses among `lines`, in the place of the pieces of them.
    fn put_in(&self, lines: &mut Vec<ReadLine>, boxes: &[RotatedRect], inks: &Layers, own: usize, ends: &mut Ends) -> Result<(), OcrError> {
        let said = |line: &ReadLine| line.sure * line.chars.len() as f32;
        for (at, laid) in boxes.iter().zip(directions::settled(boxes)) {
            // Found as well as this, or as a part of a longer one.
            let whole = lines.iter().any(|line| directions::covered(at, std::iter::once(&line.at)) > 0.7);
            if whole || !Held::of(inks, at, own).crossed() {
                continue;
            }
            let Some(line) = self.line(&inks.images[own], at, laid, ends)?.filter(|l| l.sure > CLEAR && l.chars.len() > 2) else { continue };
            let piece = |other: &ReadLine| directions::covered(&other.at, std::iter::once(at)) > 0.6;
            if said(&line) > lines.iter().filter(|other| piece(other)).map(said).sum() {
                lines.retain(|other| !piece(other));
                lines.push(line);
            }
        }
        Ok(())
    }

    fn rows(&self, image: &OcrImage, falls: f32, scale: f64) -> Result<Vec<RotatedRect>, OcrError> {
        Ok(whole_rows(self.detect(image, falls, scale)?.iter().map(upright).collect()))
    }

    /// A look at a sheet from twice as far away, which takes a quarter of the time and shows which way its lines run.
    fn glance(&self, sheet: &OcrImage) -> Result<Glance, OcrError> {
        let lines = self.rows(sheet, 0.0, 0.5)?;
        Ok(Glance { slant: slant(&lines), lines: self.with_large(sheet, lines)? })
    }

    /// The lines on a sheet that was glanced at. When most are slanted, they are looked for with the page turned as they lie,
    /// which finds them whole.
    fn closer(&self, sheet: &OcrImage, glance: Glance) -> Result<Vec<RotatedRect>, OcrError> {
        let Some(falls) = glance.slant else {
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
        for scale in [1.0 / 3.0, 1.0 / 9.0] {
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

/// The way most of `lines` fall, when they are slanted.
fn slant(lines: &[RotatedRect]) -> Option<f32> {
    directions::directions(lines).into_iter().next().filter(|falls| falls.abs() > 5.0)
}
