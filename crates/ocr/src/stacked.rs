//! Whether the text of a page is written from top to bottom, its characters standing upright one under the other, or lies on
//! its side. Both have boxes that are higher than wide, and the engine reads both. What tells them apart is a column with its
//! characters set side by side: read again, that says the same when they stand upright, and something else when they lie.

use crate::{Line, OcrImage, RecognizeOptions, Recognizer};

/// How many columns are read again at most.
const COLUMNS: usize = 3;
/// How much of a column reads the same both ways when its characters stand upright.
pub(crate) const SAME: f32 = 0.5;

/// Whether most of the text in `lines`, which `recognizer` read in `image`, stands in columns of upright characters.
pub fn stacked(recognizer: &dyn Recognizer, image: &OcrImage, lines: &[Line], options: &RecognizeOptions) -> bool {
    let mut columns: Vec<(Vec<char>, [f32; 4])> = Vec::new();
    let mut across = 0;
    for line in lines {
        let text = characters(std::slice::from_ref(line));
        let Some(rect) = bounds(line) else { continue };
        // A line whose words say which way they lie was read that way.
        let high = rect[3] - rect[1] >= 2.0 * (rect[2] - rect[0]) && line.words.iter().all(|word| word.tilt.is_none());
        if high && text.iter().filter(|c| square(**c)).count() * 2 > text.len() {
            columns.push((text, rect));
        } else {
            across += text.len();
        }
    }
    if columns.iter().map(|(text, _)| text.len()).sum::<usize>() <= across {
        return false;
    }
    columns.sort_by_key(|(text, _)| std::cmp::Reverse(text.len()));
    columns.truncate(COLUMNS);
    let of = columns.len();
    let upright = columns.into_iter().filter(|(text, rect)| same(recognizer, image, *rect, text, options) >= SAME).count();
    upright * 2 > of
}

/// The text of `lines` without its spaces.
pub(crate) fn characters(lines: &[Line]) -> Vec<char> {
    lines.iter().flat_map(|line| &line.words).flat_map(|word| word.text.chars()).filter(|c| !c.is_whitespace()).collect()
}

/// Whether `c` fills a square, as Chinese characters and kana do.
fn square(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}')
}

pub(crate) fn bounds(line: &Line) -> Option<[f32; 4]> {
    line.words.iter().map(|word| word.rect).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])
}

/// How much of the column `rect` of `image`, which was read as `text`, `recognizer` reads again with its characters side by
/// side, from 0 to 1.
fn same(recognizer: &dyn Recognizer, image: &OcrImage, rect: [f32; 4], text: &[char], options: &RecognizeOptions) -> f32 {
    let Some(row) = side_by_side(image, rect, text.len()) else { return 0.0 };
    let Ok(lines) = recognizer.recognize(&row, options) else { return 0.0 };
    in_both(text, &characters(&lines)) as f32 / text.len() as f32
}

/// How many characters `a` and `b` have in common, in the same order.
pub(crate) fn in_both(a: &[char], b: &[char]) -> usize {
    let mut row = vec![0; b.len() + 1];
    for x in a {
        let mut before = 0;
        for (at, y) in b.iter().enumerate() {
            let here = row[at + 1];
            row[at + 1] = if x == y { before + 1 } else { row[at + 1].max(row[at]) };
            before = here;
        }
    }
    row.last().copied().unwrap_or(0)
}

/// The column `rect` of `image` cut into its `count` characters, and those set side by side on paper of the same colour;
/// `None` when so many don't fit it, as where text hanging upside down on its side was hardly read.
pub(crate) fn side_by_side(image: &OcrImage, rect: [f32; 4], count: usize) -> Option<OcrImage> {
    let (width, height) = (image.width() as usize, image.height() as usize);
    let clamp = |v: f32, most: usize| (v.max(0.0) as usize).min(most);
    let (left, right) = (clamp(rect[0], width), clamp(rect[2].ceil(), width));
    let (top, bottom) = (clamp(rect[1], height), clamp(rect[3].ceil(), height));
    let wide = right.checked_sub(left).filter(|wide| *wide >= 8)?;
    let light = |x: usize, y: usize| {
        let at = 4 * (y * width + x);
        image.rgba().get(at..at + 3).map_or(0, |p| p.iter().map(|v| usize::from(*v)).sum::<usize>())
    };
    // The brightest place of the column is its paper; the characters go from its first dark row to the last.
    let (px, py) = (top..bottom).flat_map(|y| (left..right).map(move |x| (x, y))).max_by_key(|(x, y)| light(*x, *y))?;
    let paper = image.rgba().get(4 * (py * width + px)..)?.first_chunk::<4>().copied()?;
    let dark = |y: &usize| (left..right).any(|x| 2 * light(x, *y) < light(px, py));
    let (top, bottom) = ((top..bottom).find(dark)?, (top..bottom).rfind(dark)? + 1);
    let high = bottom - top;
    if count < 3 || 10 * high < 7 * wide * count || high > 2 * wide * count {
        return None;
    }
    let (pitch, step) = (high.div_ceil(count), wide + wide / 8);
    let (w, h) = (count * step + 2 * wide, pitch + 2 * wide);
    let mut row: Vec<u8> = paper.iter().copied().cycle().take(w.checked_mul(h)?.checked_mul(4)?).collect();
    for at in 0..count {
        let from = top + at * high / count;
        for y in 0..pitch.min(bottom - from) {
            let source = 4 * ((from + y) * width + left);
            let to = 4 * ((wide + y) * w + wide + at * step);
            if let (Some(source), Some(to)) = (image.rgba().get(source..source + 4 * wide), row.get_mut(to..to + 4 * wide)) {
                to.copy_from_slice(source);
            }
        }
    }
    OcrImage::new(w as u32, h as u32, row).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PpOcr;

    /// A character of straight strokes in a square of 16: from and to, each across or down.
    type Strokes = &'static [[f32; 4]];

    /// None of them looks like itself on its side, as 田 and 中 do.
    const CHARACTERS: [(char, Strokes); 9] = [
        ('上', &[[8.0, 2.0, 8.0, 14.0], [8.0, 7.5, 13.0, 7.5], [1.5, 14.0, 14.5, 14.0]]),
        ('下', &[[1.5, 3.0, 14.5, 3.0], [8.0, 3.0, 8.0, 15.0], [8.0, 8.0, 12.5, 8.0]]),
        ('山', &[[8.0, 2.0, 8.0, 13.5], [2.5, 6.0, 2.5, 13.5], [13.5, 6.0, 13.5, 14.5], [2.5, 13.5, 13.5, 13.5]]),
        (
            '古',
            &[
                [1.5, 5.0, 14.5, 5.0],
                [8.0, 1.5, 8.0, 9.0],
                [3.5, 9.0, 12.5, 9.0],
                [3.5, 14.0, 12.5, 14.0],
                [3.5, 9.0, 3.5, 15.0],
                [12.5, 9.0, 12.5, 15.0],
            ],
        ),
        (
            '早',
            &[
                [4.0, 1.5, 12.0, 1.5],
                [4.0, 5.0, 12.0, 5.0],
                [4.0, 8.5, 12.0, 8.5],
                [4.0, 1.5, 4.0, 8.5],
                [12.0, 1.5, 12.0, 8.5],
                [1.5, 11.5, 14.5, 11.5],
                [8.0, 8.5, 8.0, 15.5],
            ],
        ),
        (
            '由',
            &[
                [2.5, 5.0, 13.5, 5.0],
                [2.5, 9.5, 13.5, 9.5],
                [2.5, 14.0, 13.5, 14.0],
                [2.5, 5.0, 2.5, 15.0],
                [13.5, 5.0, 13.5, 15.0],
                [8.0, 1.5, 8.0, 14.0],
            ],
        ),
        (
            '甲',
            &[
                [2.5, 2.0, 13.5, 2.0],
                [2.5, 6.0, 13.5, 6.0],
                [2.5, 10.0, 13.5, 10.0],
                [2.5, 2.0, 2.5, 10.5],
                [13.5, 2.0, 13.5, 10.5],
                [8.0, 2.0, 8.0, 15.5],
            ],
        ),
        (
            '旦',
            &[
                [4.0, 1.5, 12.0, 1.5],
                [4.0, 5.5, 12.0, 5.5],
                [4.0, 9.5, 12.0, 9.5],
                [4.0, 1.5, 4.0, 10.0],
                [12.0, 1.5, 12.0, 10.0],
                [1.5, 14.0, 14.5, 14.0],
            ],
        ),
        (
            '吉',
            &[
                [1.5, 3.5, 14.5, 3.5],
                [3.5, 7.0, 12.5, 7.0],
                [8.0, 1.0, 8.0, 7.0],
                [3.5, 10.0, 12.5, 10.0],
                [3.5, 14.5, 12.5, 14.5],
                [3.5, 10.0, 3.5, 15.0],
                [12.5, 10.0, 12.5, 15.0],
            ],
        ),
    ];

    const SIDE: usize = 520;

    /// `texts` as columns from the right, their characters upright; `turned` a quarter turn clockwise so many times.
    fn page(texts: &[&str], columns: bool, turned: usize) -> OcrImage {
        const EM: f32 = 2.6;
        let mut ink = vec![false; SIDE * SIDE];
        for (line, text) in texts.iter().enumerate() {
            for (at, c) in text.chars().enumerate() {
                let (_, strokes) = CHARACTERS.iter().find(|(known, _)| *known == c).expect("a character of the test");
                let (along, aside) = (40 + at * 45, 60 + line * 80);
                let (left, top) = if columns { (SIDE - 40 - aside, along) } else { (along, aside) };
                for [x0, y0, x1, y1] in *strokes {
                    let (x0, y0, x1, y1) = (x0 * EM - 1.6, y0 * EM - 1.6, x1 * EM + 1.6, y1 * EM + 1.6);
                    for y in y0 as usize..y1 as usize {
                        for x in x0.max(0.0) as usize..x1 as usize {
                            ink[(top + y) * SIDE + left + x] = true;
                        }
                    }
                }
            }
        }
        for _ in 0..turned {
            ink = (0..SIDE * SIDE).map(|i| ink[(SIDE - 1 - i % SIDE) * SIDE + i / SIDE]).collect();
        }
        let rgba = ink.iter().flat_map(|ink| if *ink { [30, 30, 34, 255] } else { [250, 248, 240, 255] }).collect();
        OcrImage::new(SIDE as u32, SIDE as u32, rgba).unwrap()
    }

    /// Columns of upright characters are vertical writing; the same text across, or lying on either side, is not.
    #[test]
    fn upright_columns_are_told_from_text_on_its_side() {
        let texts = ["上下山古早由甲旦", "古由吉上旦甲山下", "甲早下吉由山上古"];
        let engine: &dyn Recognizer = &PpOcr::find().unwrap();
        let options = RecognizeOptions::default();
        for (how, columns, turned, expected) in
            [("columns", true, 0, true), ("across", false, 0, false), ("turned right", false, 1, false), ("turned left", false, 3, false)]
        {
            let image = page(&texts, columns, turned);
            let lines = engine.recognize(&image, &options).unwrap();
            let read: Vec<String> = lines.iter().map(Line::text).collect();
            assert_eq!(stacked(engine, &image, &lines, &options), expected, "{how}: {read:?}");
        }
    }
}
