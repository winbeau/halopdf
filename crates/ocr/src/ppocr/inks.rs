//! Reads a page on which inks cross: a watermark lies under its text or a seal was pressed over it. Each sheet of ink is read by
//! itself ([`crate::layers`]). Where nothing slanted crosses the text, the page is read as any other, and only the lines that
//! something crosses are looked at again.

use rten_imageproc::{PointF, RotatedRect};

use super::{Ends, PpOcr, arranged, turned, upright, whole_rows};
use crate::layers::{Layers, NONE};
use crate::marks::{ReadLine, Told, compared};
use crate::{Line, OcrError, OcrImage, directions};

/// So many pixels between strokes of another ink make it worth a look at the sheets by themselves.
const TANGLED: usize = 60;
/// How sure a line has to be (0–100) to count as text on a sheet.
const TEXT: f32 = 50.0;
/// And to take the place of what was read on the page as it is.
const CLEAR: f32 = 85.0;
/// Other ink crosses a line when at least this share of the line's own ink lies between strokes of it.
const CROSSED: f32 = 0.03;

/// The lines on a sheet as a first look finds them.
struct Glance {
    lines: Vec<RotatedRect>,
    /// The way most of them fall, when they are slanted (degrees).
    slant: Option<f32>,
}

/// How many pixels of `row`, the sheets the ink along a row of the page is on, lie between two strokes of another ink. Ink that
/// goes on for `long` pixels is no stroke but what the text is printed on.
fn between(row: &[u8], own: Option<u8>, long: usize) -> usize {
    let runs = row.split(|v| *v == NONE).filter(|run| run.len() <= long);
    runs.map(|run| {
        let crossed = |v: u8| {
            let other = |o: &u8| *o != v;
            let ends = run.iter().position(other).zip(run.iter().rposition(other));
            ends.map_or(0, |(from, to)| run[from..=to].iter().filter(|o| **o == v).count())
        };
        match own {
            Some(own) => crossed(own),
            // Of the ink there is less of.
            None => run.iter().min().zip(run.iter().max()).map_or(0, |(a, b)| if a == b { 0 } else { crossed(*a).min(run.len() - crossed(*a)) }),
        }
    })
    .sum()
}

/// How many pixels of the page lie between strokes of another ink.
fn tangle(whose: &[u8], w: usize) -> usize {
    let long = (w.min(whose.len() / w.max(1)) / 10).max(48);
    whose.chunks_exact(w).map(|row| between(row, None, long)).sum()
}

/// Whether other ink crosses the line of sheet `own` in `at`.
fn crossed(inks: &Layers, at: &RotatedRect, own: usize) -> bool {
    let (w, high) = (inks.width, at.height().min(at.width()));
    let (mut all, mut held) = (0, 0);
    // The rows of the page in the line, whichever way it lies.
    let pixels: Vec<usize> = inks.pixels(at).collect();
    for row in pixels.chunk_by(|a, b| a + 1 == *b && a / w == b / w) {
        let (Some(from), Some(to)) = (row.first(), row.last()) else { continue };
        let row = &inks.whose[*from..=*to];
        all += row.iter().filter(|v| usize::from(**v) == own).count();
        held += between(row, Some(own as u8), (1.2 * high) as usize);
    }
    held >= 12 && held as f32 > CROSSED * all as f32
}

impl PpOcr {
    /// The text on a page whose inks cross. `found`: the lines found on the page as it is.
    pub(super) fn recognize_inks(&self, image: &OcrImage, found: Vec<RotatedRect>, inks: &Layers) -> Result<Vec<Line>, OcrError> {
        let mut ends = Ends::default();
        if tangle(&inks.whose, inks.width) < TANGLED {
            return self.as_it_is(image, &found);
        }
        let mut others = Vec::with_capacity(inks.images.len());
        let mut slanted = false;
        for (own, sheet) in inks.images.iter().enumerate().skip(1) {
            let glance = self.glance(sheet)?;
            for (at, laid) in glance.lines.iter().zip(directions::settled(sheet, &glance.lines)) {
                if slanted || laid.is_none() || !crossed(inks, at, own) {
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
            for (at, laid) in boxes.iter().zip(directions::settled(sheet, &boxes)) {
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
            let read = self.as_the_page_lies(sheet, read)?;
            // Of level text a word that is there twice is no mark.
            let slanted = |line: &ReadLine| line.line.words.first().and_then(|word| word.tilt).is_some_and(|at| at.along.iter().all(|v| v.abs() > 0.05));
            let (slanted, level): (Vec<_>, Vec<_>) = read.into_iter().partition(slanted);
            let read: Vec<ReadLine> = level.into_iter().chain(compared(slanted, inks, own as u8)).collect();
            read.iter().for_each(|line| told[own].take(&line.at));
            lines.extend(read);
        }
        let known = |at: &RotatedRect| {
            let (taken, all) = told.iter().map(|told| told.count(at)).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
            2 * taken >= all
        };
        let rest: Vec<RotatedRect> = found.into_iter().filter(|at| !known(at)).collect();
        for (at, laid) in rest.iter().zip(directions::settled(image, &rest)) {
            lines.extend(self.line(image, at, laid, &mut ends)?.filter(|l| l.sure > TEXT));
        }
        Ok(arranged(lines))
    }

    /// The text of the page as it is, but for the lines that other ink crosses: those are read on their own sheet where that is
    /// clearer, and one that was missed or broken is put in.
    fn mended(&self, image: &OcrImage, found: &[RotatedRect], inks: &Layers, others: &[Glance]) -> Result<Vec<Line>, OcrError> {
        let mut ends = Ends::default();
        let mut lines = Vec::with_capacity(found.len());
        for (at, laid) in found.iter().zip(directions::settled(image, found)) {
            let Some(line) = self.line(image, at, laid, &mut ends)? else { continue };
            let count = |own: usize| inks.pixels(&line.at).filter(|i| usize::from(inks.whose[*i]) == own).count();
            let own = (0..inks.images.len()).max_by_key(|own| count(*own)).filter(|own| line.sure < 99.0 && line.chars.len() > 2 && crossed(inks, &line.at, *own));
            let clearer = own.map(|own| self.line(&inks.images[own], at, laid, &mut ends)).transpose()?.flatten();
            lines.push(clearer.filter(|again| again.sure > line.sure && again.chars.len() >= line.chars.len()).unwrap_or(line));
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

    /// Whether other ink crosses print where no line was found.
    fn missed(&self, found: &[RotatedRect], inks: &Layers) -> bool {
        let mut rest = inks.whose.clone();
        found.iter().flat_map(|at| inks.pixels(at)).for_each(|i| rest[i] = NONE);
        tangle(&rest, inks.width) >= TANGLED
    }

    /// Put the lines in `boxes` of sheet `own` that other ink crosses among `lines`, in the place of the pieces of them.
    fn put_in(&self, lines: &mut Vec<ReadLine>, boxes: &[RotatedRect], inks: &Layers, own: usize, ends: &mut Ends) -> Result<(), OcrError> {
        let said = |line: &ReadLine| line.sure * line.chars.len() as f32;
        let ink = |at: &RotatedRect| inks.pixels(at).filter(|i| usize::from(inks.whose[*i]) == own).collect::<Vec<_>>();
        for (at, laid) in boxes.iter().zip(directions::settled(&inks.images[own], boxes)) {
            if !crossed(inks, at, own) {
                continue;
            }
            // Found as well as this, if in pieces.
            let ink = ink(at);
            let w = inks.width;
            let known = |i: &&usize| lines.iter().any(|line| line.at.contains(PointF::from_yx((**i / w) as f32 + 0.5, (**i % w) as f32 + 0.5)));
            if 4 * ink.iter().filter(known).count() > 3 * ink.len() {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Word;
    use crate::tests::test_image::Page;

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
            at.degrees_to(&word.at()).abs() < 1.0 && (middle[1] - 0.5 * at.size[1]).abs() < 0.25 * at.size[1] && (0.0..at.size[0]).contains(&middle[0])
        })
    }

    /// Every row under a grey watermark that climbs across all of them is read as without it, and after the text each copy of
    /// the watermark, along its slant; one that runs off the page says what is on it.
    #[test]
    fn text_and_the_watermark_that_crosses_it_are_read_apart() {
        let mut page = page();
        let places = [[60.0, 420.0], [430.0, 470.0], [800.0, 520.0], [250.0, 640.0], [620.0, 690.0], [180.0, 180.0], [560.0, 230.0], [900.0, 260.0]];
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
            page.set(&format!("COPY NO {}", 341 + 17 * i), [60.0 + 370.0 * f64::from(i % 3), 330.0 + 280.0 * f64::from(i / 3)], -30.0, 50.0, [130, 130, 134], 1.0);
        }
        let texts: Vec<String> = read(&page).iter().map(Line::text).collect();
        assert_eq!(texts[..5], TEXT, "{texts:?}");
        let marks: std::collections::BTreeSet<&str> = texts[5..].iter().map(String::as_str).filter(|t| t.len() > 8).collect();
        assert_eq!(marks.into_iter().collect::<Vec<_>>(), ["COPY NO 341", "COPY NO 358", "COPY NO 375", "COPY NO 392", "COPY NO 409", "COPY NO 426"]);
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
