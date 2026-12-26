//! How the lines of a page were found to be printed. Finding the typeface of a line, its size and its blur takes much longer
//! than anything else that is done to open it, and none of that changes while the line is on the page: it is found once.

use std::sync::{Arc, Mutex};

use halopdf_edit::text::OcrWord;

use super::Unread;
use super::faces::{Em, Face, Lens, Weight, thickened};
use super::fit::{Fit, Guise};
use super::layers::Colours;

/// The most phrases of a page that are remembered.
const MOST: usize = 600;

/// How a phrase is printed.
#[derive(Clone, Debug, Default)]
pub(super) struct Print {
    /// Which way its rows run, when that isn't level.
    pub along: Option<[f64; 2]>,
    /// How much its rows fall, when they are nearly level.
    pub slope: Option<f64>,
    pub rows: Vec<RowPrint>,
}

/// Characters and where each starts and ends along a row.
pub(super) type Places = Vec<(char, [f64; 2])>;

/// How a row is printed.
#[derive(Clone, Debug, Default)]
pub(super) struct RowPrint {
    /// Other ink crosses it: then its places are those on the part of the page around it.
    pub crossed: bool,
    /// How far outside their boxes its words' ink is looked for (heights of the row).
    pub off: f64,
    /// The row as it was drawn when its ink was last told from the others', and how the inks went together.
    pub told: Option<(Sketch, Colours)>,
    pub fit: Option<Fit>,
    /// How its colours show the ink, and how letters are drawn when the typeface isn't its own.
    pub look: Option<(Lens, Option<Guise>)>,
    /// Where its characters were read, when no typeface says it.
    pub chars: Option<super::CharBoxes>,
    /// The same as another row of its kind can use it: from where its box starts, in heights of that.
    pub places: Places,
}

/// A row drawn in its typeface: each letter with its origin, its em and its colour.
#[derive(Clone, Debug)]
pub(super) struct Sketch {
    pub face: Arc<Face>,
    pub weight: Weight,
    pub lens: Lens,
    pub letters: Vec<(char, [f64; 2], Em, [f32; 3])>,
    /// What its ink takes from the paper where it covers all of a pixel.
    pub solid: [f32; 3],
}

impl Sketch {
    /// What its letters take from bare paper on a picture `w` wide and `h` high.
    pub fn drawn(&self, w: usize, h: usize) -> Vec<[f32; 3]> {
        let mut out = vec![[0.0f32; 3]; w * h];
        for (c, pen, em, colour) in &self.letters {
            let Some(glyph) = self.face.glyph(*c).map(|g| thickened(&g, self.weight)) else { continue };
            for (channel, colour) in colour.iter().enumerate() {
                let stamp = self.lens.stamp(channel, &glyph, *em, *pen);
                for (i, v) in stamp.ink.v.iter().enumerate().filter(|(_, v)| **v > 0.0) {
                    let (x, y) = (stamp.x + (i % stamp.ink.w) as i64, stamp.y + (i / stamp.ink.w) as i64);
                    if let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y))
                        && x < w
                        && let Some(taken) = out.get_mut(y * w + x)
                    {
                        taken[channel] += colour * v;
                    }
                }
            }
        }
        out
    }
}

/// A phrase by its words by row, and how it is printed, or why it can't be read and whether it is a plain one.
type Known = (Vec<Vec<OcrWord>>, Result<Arc<Print>, (Unread, bool)>);

/// How the phrases of a page are printed, for all that look at it, before and after a change.
#[derive(Clone, Debug, Default)]
pub(super) struct Prints(Arc<Mutex<Vec<Known>>>);

impl Prints {
    pub fn of(&self, rows: &[Vec<OcrWord>]) -> Option<Result<Arc<Print>, (Unread, bool)>> {
        let known = self.0.lock().unwrap_or_else(|e| e.into_inner());
        known.iter().find(|(own, _)| own == rows).map(|(_, print)| print.clone())
    }

    /// The typeface of a phrase that is `like` another, when one was found that looks like its own.
    pub fn face_of(&self, like: impl Fn(&[Vec<OcrWord>]) -> bool, least: f64) -> Option<Arc<Face>> {
        let known = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let faces = known.iter().filter(|(rows, _)| like(rows)).filter_map(|(_, print)| print.as_ref().ok()?.rows.first()?.fit.as_ref());
        faces.max_by(|a, b| a.score.total_cmp(&b.score)).filter(|fit| fit.score >= least).map(|fit| fit.face.clone())
    }

    /// Which way the longest of the phrases that are `like` another runs, when that isn't level.
    pub fn along_of(&self, like: impl Fn(&[Vec<OcrWord>]) -> bool) -> Option<[f64; 2]> {
        let known = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let chars = |rows: &[Vec<OcrWord>]| rows.iter().flatten().map(|w| w.text.chars().count()).sum::<usize>();
        let ways = known.iter().filter(|(rows, _)| like(rows)).filter_map(|(rows, print)| Some((chars(rows), print.as_ref().ok()?.along?)));
        ways.max_by_key(|(long, _)| *long).map(|(_, along)| along)
    }

    /// Those of the phrases that `stay`.
    pub fn only(&self, stay: impl Fn(&[Vec<OcrWord>]) -> bool) -> Prints {
        let known = self.0.lock().unwrap_or_else(|e| e.into_inner()).clone();
        Prints(Arc::new(Mutex::new(known.into_iter().filter(|(rows, _)| stay(rows)).collect())))
    }

    pub fn keep(&self, rows: &[Vec<OcrWord>], print: Result<Arc<Print>, (Unread, bool)>) {
        let mut known = self.0.lock().unwrap_or_else(|e| e.into_inner());
        known.retain(|(own, _)| own != rows);
        if known.len() >= MOST {
            drop(known.remove(0));
        }
        known.push((rows.to_vec(), print));
    }
}
