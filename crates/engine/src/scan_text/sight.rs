//! A page as its lines are read on it: its picture, its paper and where its recognized rows are. All of that is found once
//! for a page, not for each line that is opened, and after a change only the part that changed is taken anew.

use std::sync::{Arc, Mutex, OnceLock};

use halopdf_edit::text::{OcrWord, ScanOrigin};
use halopdf_geom::Tilted;
use halopdf_render::PageInfo;

use super::faces::Face;
use super::pixels::{length, sub};
use super::prints::Prints;
use super::slant::{Pixels, Scan};

/// A cell in which the paper is taken to be of one colour (pixels).
const CELL: usize = 32;
/// The most pixels of a page that is looked at whole.
const MAX_PAGE: f64 = 40_000_000.0;
/// The most typefaces that are remembered.
const FACES: usize = 12;

/// A recognized row of a page.
#[derive(Clone, Debug)]
pub(super) struct SeenRow {
    /// Its paragraph.
    pub block: usize,
    pub text: String,
    /// Where it is as the page is seen (points).
    pub at: Tilted,
    /// It is all of its paragraph.
    pub whole: bool,
}

#[derive(Debug)]
pub(crate) struct Sight {
    /// Pixels to the point.
    pub(super) scale: f64,
    pub(super) picture: Arc<Scan>,
    pub(super) rows: Vec<SeenRow>,
    /// The lines that were changed, and the page as it was scanned, without the pictures these changes laid over it.
    pub(super) origins: Vec<ScanOrigin>,
    first: OnceLock<Option<Arc<Scan>>>,
    /// The paper of each cell, and how many there are in a row; and what ink takes from it at each pixel, by strength.
    paper: OnceLock<Vec<[f32; 3]>>,
    ink: OnceLock<Vec<u8>>,
    /// What each of its rows is printed in ([`super::kinds::inks`]).
    row_inks: OnceLock<Vec<Option<super::kinds::Ink>>>,
    /// The typefaces its lines were found to be set in.
    faces: Mutex<Vec<Arc<Face>>>,
    /// How its phrases are printed, as far as they were read. A change of one leaves the others' as they are.
    pub(super) prints: Prints,
}

/// The strength of ink a step of [`Sight::ink`] stands for.
const STEP: f32 = 1.75 / 255.0;

impl Sight {
    /// Of `page`; `None` when it has no recognized text, is too large to be looked at whole, or can't be drawn.
    pub(super) fn of(cos: &halopdf_cos::Document, info: &PageInfo, page: usize, scale: f64) -> Option<Sight> {
        let size = [info.width, info.height].map(|v| (f64::from(v) * scale).round());
        if size[0] * size[1] > MAX_PAGE {
            return None;
        }
        let rows = rows(cos, info, page);
        if rows.is_empty() {
            return None;
        }
        let sight = Sight::with(scale, Arc::new(whole(cos, page, scale, size)?), rows, Vec::new());
        let origins = halopdf_edit::text::scan_origins(cos, page);
        if origins.is_empty() && halopdf_edit::text::scan_origins_are_whole(cos, page) {
            // Nothing on it was changed yet.
            sight.first.get_or_init(|| Some(sight.picture.clone()));
        }
        Some(Sight { origins, ..sight })
    }

    pub(super) fn with(scale: f64, picture: Arc<Scan>, rows: Vec<SeenRow>, faces: Vec<Arc<Face>>) -> Sight {
        let (paper, ink, faces) = (OnceLock::new(), OnceLock::new(), Mutex::new(faces));
        let (first, row_inks) = (OnceLock::new(), OnceLock::new());
        Sight { scale, picture, rows, origins: Vec::new(), first, paper, ink, row_inks, faces, prints: Prints::default() }
    }

    /// The page after something on it changed that leaves its paper as it was and how its phrases are printed.
    fn like(&self, picture: Arc<Scan>, rows: Vec<SeenRow>) -> Sight {
        let next = Sight { prints: self.prints.clone(), ..Sight::with(self.scale, picture, rows, self.faces()) };
        if let Some(paper) = self.paper.get() {
            next.paper.get_or_init(|| paper.clone());
        }
        next
    }

    /// The page with what is known of it from `before`, how it was in another state of the document: a phrase is printed as it was
    /// where the page is what it was then, or what it was scanned as.
    pub(super) fn known_from(self, before: &Sight, info: &PageInfo) -> Sight {
        if self.scale != before.scale || (self.picture.w, self.picture.h) != (before.picture.w, before.picture.h) {
            return self;
        }
        if self.picture.px == before.picture.px {
            return before.with_rows(self.rows, self.origins);
        }
        let first = before.first.get().and_then(Option::as_ref);
        let same = |rows: &[Vec<OcrWord>]| {
            let place = |w: &OcrWord| w.at.mapped(|[x, y]| info.user_to_view_f64(x, y).map(|v| v * self.scale));
            let Some(stale) = Stale::around(&rows.iter().flatten().map(place).collect::<Vec<_>>(), (self.picture.w, self.picture.h)) else {
                return false;
            };
            let [x0, y0, x1, y1] = stale.at;
            let as_in =
                |page: &Scan| (y0..y1).all(|y| self.picture.px[y * page.w + x0..y * page.w + x1] == page.px[y * page.w + x0..y * page.w + x1]);
            as_in(&before.picture) || first.is_some_and(|first| as_in(first))
        };
        Sight { prints: before.prints.only(same), faces: Mutex::new(before.faces()), ..self }
    }

    /// The page as it was scanned.
    fn first(&self, cos: &halopdf_cos::Document, page: usize) -> Option<&Scan> {
        let first = self.first.get_or_init(|| {
            let mut bare = cos.clone();
            halopdf_edit::text::lift_scan_patches(&mut bare, page).ok().filter(|lifted| *lifted)?;
            whole(&bare, page, self.scale, [self.picture.w as f64, self.picture.h as f64]).map(Arc::new)
        });
        first.as_deref().filter(|first| (first.w, first.h) == (self.picture.w, self.picture.h))
    }

    /// The page as it would be had the line `origin` not been changed yet, and which pixels that changes. `None` when there is no
    /// telling.
    pub(super) fn before(&self, cos: &halopdf_cos::Document, info: &PageInfo, page: usize, origin: &ScanOrigin) -> Option<(Sight, Stale)> {
        let first = self.first(cos, page)?;
        let mut picture = Scan::clone(&self.picture);
        let boxes = |line: &ScanOrigin| -> Vec<Tilted> {
            let place = |at: &Tilted| at.mapped(|[x, y]| info.user_to_view_f64(x, y).map(|v| v * self.scale));
            line.was.iter().chain(&line.now).flatten().map(|w| place(&w.at)).map(|at| at.grown(0.45 * at.size[1], 0.45 * at.size[1])).collect()
        };
        let own = boxes(origin);
        let (w, h) = (picture.w, picture.h);
        let mut stale = Stale::around(&own, (w, h))?;
        for i in stale.pixels(&own, w) {
            picture.px[i] = first.px[i];
        }
        // Another changed line that lies over this one is changed again on what is there now.
        for other in self.origins.iter().filter(|other| *other != origin) {
            let theirs = boxes(other);
            if !theirs.iter().any(|a| own.iter().any(|b| a.overlaps(b))) {
                continue;
            }
            let around = self.like(Arc::new(picture.clone()), self.rows.clone());
            let set = super::ScanText::again(&super::On { cos, info, page, sight: Some(&around), copies: true }, other)?;
            let (corner, size) = super::on_grid(&set.patch, info, self.scale)?;
            let changed = around.patched(corner, size, &set.patch.rgb);
            for i in stale.pixels(&own, w) {
                picture.px[i] = changed.picture.px[i];
            }
        }
        stale.note(|i| picture.px[i] != self.picture.px[i], w);
        let before = self.like(Arc::new(picture), self.rows.clone());
        Some((before, stale))
    }

    /// The same page with these rows.
    pub(super) fn with_rows(&self, rows: Vec<SeenRow>, origins: Vec<ScanOrigin>) -> Sight {
        let next = self.like(self.picture.clone(), rows);
        if let Some(first) = self.first.get() {
            next.first.get_or_init(|| first.clone());
        }
        if let Some(ink) = self.ink.get() {
            next.ink.get_or_init(|| ink.clone());
        }
        Sight { origins, ..next }
    }

    /// Find what isn't yet known of its paper and ink.
    pub(super) fn prepare(&self) {
        self.inks();
    }

    /// The part `[left, top, right, bottom]` of the picture.
    pub(super) fn part(&self, [x0, y0, x1, y1]: [usize; 4]) -> Option<Scan> {
        let page = &self.picture;
        let (x1, y1) = (x1.min(page.w), y1.min(page.h));
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let px = (y0..y1).flat_map(|y| page.px[y * page.w + x0..y * page.w + x1].iter().copied()).collect();
        Some(Scan { w: x1 - x0, h: y1 - y0, px })
    }

    pub(super) fn faces(&self) -> Vec<Arc<Face>> {
        self.faces.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub(super) fn remember(&self, face: &Arc<Face>) {
        let mut faces = self.faces.lock().unwrap_or_else(|e| e.into_inner());
        if faces.len() < FACES && !faces.iter().any(|f| Arc::ptr_eq(f, face) || f.name == face.name) {
            faces.push(face.clone());
        }
    }

    pub(super) fn holds(&self, [x, y]: [f64; 2]) -> bool {
        x >= 1.0 && y >= 1.0 && x < self.picture.w as f64 - 1.0 && y < self.picture.h as f64 - 1.0
    }

    fn cells(&self) -> usize {
        self.picture.w.div_ceil(CELL).max(1)
    }

    fn papers(&self) -> &[[f32; 3]] {
        self.paper.get_or_init(|| {
            let page = &self.picture;
            let cells = self.cells();
            let rows = page.h.div_ceil(CELL).max(1);
            let paper = |k: usize| {
                let (x, y) = (k % cells * CELL, k / cells * CELL);
                let near = (y.saturating_sub(CELL)..(y + 2 * CELL).min(page.h)).step_by(5);
                let near = near.flat_map(|y| (x.saturating_sub(CELL)..(x + 2 * CELL).min(page.w)).step_by(5).map(move |x| (x, y)));
                let mut all: Vec<[u8; 3]> = near.map(|(x, y)| page.px[y * page.w + x]).collect();
                // Most of what is lightest is bare.
                all.sort_unstable_by_key(|p| p.iter().map(|v| u32::from(*v)).sum::<u32>());
                let part = &all[all.len() * 6 / 10..all.len() - all.len() / 20];
                [0, 1, 2].map(|c: usize| part.iter().map(|p| f32::from(p[c])).sum::<f32>() / part.len().max(1) as f32 / 255.0)
            };
            (0..cells * rows).map(paper).collect()
        })
    }

    /// The paper at a point of the picture.
    pub(super) fn paper(&self, [x, y]: [f64; 2]) -> [f32; 3] {
        let (papers, cells) = (self.papers(), self.cells());
        // Between the middles of four cells.
        let (x, y) = ((x / CELL as f64 - 0.5).max(0.0), (y / CELL as f64 - 0.5).max(0.0));
        let rows = papers.len() / cells;
        let (fx, fy) = (x.fract() as f32, y.fract() as f32);
        let at = |i: usize, j: usize| papers[(y as usize + j).min(rows - 1) * cells + (x as usize + i).min(cells - 1)];
        let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
        [0, 1, 2].map(|k: usize| (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy)
    }

    /// What ink takes from the paper at the pixel at `p`.
    pub(super) fn taken(&self, p: [f64; 2]) -> [f32; 3] {
        sub(self.paper(p), self.picture.colour(p[1] as usize * self.picture.w + p[0] as usize))
    }

    /// The same between the four pixels nearest to `p`.
    pub(super) fn taken_between(&self, p: [f64; 2]) -> [f32; 3] {
        let (page, w, h) = (&self.picture, self.picture.w, self.picture.h);
        let (x, y) = ((p[0] - 0.5).max(0.0), (p[1] - 0.5).max(0.0));
        let (fx, fy) = (x.fract() as f32, y.fract() as f32);
        let at = |i: usize, j: usize| page.colour((y as usize + j).min(h - 1) * w + (x as usize + i).min(w - 1));
        let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
        let there = [0, 1, 2].map(|k: usize| (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy);
        sub(self.paper(p), there)
    }

    fn inks(&self) -> &[u8] {
        self.ink.get_or_init(|| {
            let (w, h) = (self.picture.w, self.picture.h);
            self.papers();
            let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
            let mut out = vec![0u8; w * h];
            let band = h.div_ceil(threads).max(1);
            std::thread::scope(|scope| {
                for (part, rows) in out.chunks_mut(band * w.max(1)).enumerate() {
                    scope.spawn(move || {
                        for (i, v) in rows.iter_mut().enumerate() {
                            let (x, y) = (i % w, part * band + i / w);
                            *v = (length(self.taken([x as f64 + 0.5, y as f64 + 0.5])) / STEP).min(255.0) as u8;
                        }
                    });
                }
            });
            out
        })
    }

    /// What the ink of each row takes from the paper, where that is seen by itself.
    pub(super) fn row_inks(&self) -> &[Option<super::kinds::Ink>] {
        self.row_inks.get_or_init(|| super::kinds::inks(self))
    }

    /// How strong the ink is at a point of the picture, between its four nearest pixels.
    pub(super) fn ink(&self, [x, y]: [f64; 2]) -> f32 {
        let (inks, w, h) = (self.inks(), self.picture.w, self.picture.h);
        let (x, y) = ((x - 0.5).max(0.0), (y - 0.5).max(0.0));
        let (fx, fy) = (x.fract() as f32, y.fract() as f32);
        let at = |i: usize, j: usize| f32::from(inks[(y as usize + j).min(h - 1) * w + (x as usize + i).min(w - 1)]);
        ((at(0, 0) * (1.0 - fx) + at(1, 0) * fx) * (1.0 - fy) + (at(0, 1) * (1.0 - fx) + at(1, 1) * fx) * fy) * STEP
    }

    /// The page after `patch`, RGB or RGBA pixels `size` wide and high, was laid over it from `corner` on. Its rows are the ones it
    /// had.
    pub(super) fn patched(&self, corner: [usize; 2], size: [usize; 2], patch: &[u8]) -> Sight {
        let mut picture = Scan::clone(&self.picture);
        let channels = if patch.len() >= size[0] * size[1] * 4 { 4 } else { 3 };
        for (y, row) in patch.chunks_exact((size[0] * channels).max(1)).enumerate() {
            for (x, pixel) in row.chunks_exact(channels).enumerate() {
                let (x, y) = (corner[0] + x, corner[1] + y);
                if x < picture.w && y < picture.h && (channels == 3 || pixel[3] > 0) {
                    picture.px[y * picture.w + x] = [pixel[0], pixel[1], pixel[2]];
                }
            }
        }
        let next = self.like(Arc::new(picture), self.rows.clone());
        if let Some(first) = self.first.get() {
            next.first.get_or_init(|| first.clone());
        }
        next
    }
}

/// All of `page` in pixels, `size` of them across and down.
fn whole(cos: &halopdf_cos::Document, page: usize, scale: f64, size: [f64; 2]) -> Option<Scan> {
    let shot = super::shot(cos, page, scale, [0, 0, size[0] as u32, size[1] as u32])?;
    let px = shot.rgba.as_chunks::<4>().0.iter().map(|p| [p[0], p[1], p[2]]).collect();
    Some(Scan { w: shot.width as usize, h: shot.height as usize, px })
}

/// Pixels of a page that show a line's last change and have to show something else.
#[derive(Clone, Debug)]
pub(super) struct Stale {
    /// The box they are in: left, top, right, bottom.
    pub at: [usize; 4],
    pub set: Vec<bool>,
}

impl Stale {
    /// None yet, in the box around `boxes`.
    fn around(boxes: &[Tilted], (w, h): (usize, usize)) -> Option<Stale> {
        let b = boxes.iter().map(Tilted::bounds).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])?;
        let within = |v: f64, max: usize| v.clamp(0.0, max as f64) as usize;
        let at = [within(b[0].floor(), w), within(b[1].floor(), h), within(b[2].ceil(), w), within(b[3].ceil(), h)];
        (at[2] > at[0] && at[3] > at[1]).then(|| Stale { at, set: vec![false; (at[2] - at[0]) * (at[3] - at[1])] })
    }

    /// The pixels in `boxes` of a page `w` wide.
    fn pixels(&self, boxes: &[Tilted], w: usize) -> Vec<usize> {
        let [x0, y0, x1, y1] = self.at;
        let inside = |x: usize, y: usize| boxes.iter().any(|at| at.contains([x as f64 + 0.5, y as f64 + 0.5]));
        (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|(x, y)| inside(*x, *y)).map(|(x, y)| y * w + x).collect()
    }

    /// Set those that `differ`.
    fn note(&mut self, differ: impl Fn(usize) -> bool, w: usize) {
        let [x0, y0, x1, _] = self.at;
        for (k, set) in self.set.iter_mut().enumerate() {
            *set = differ((y0 + k / (x1 - x0)) * w + x0 + k % (x1 - x0));
        }
    }

    /// Those that are set, by column and row.
    pub(super) fn points(&self) -> impl Iterator<Item = (usize, usize)> {
        let [x0, y0, x1, _] = self.at;
        self.set.iter().enumerate().filter(|(_, set)| **set).map(move |(k, _)| (x0 + k % (x1 - x0), y0 + k / (x1 - x0)))
    }
}

/// The recognized rows of `page`.
pub(super) fn rows(cos: &halopdf_cos::Document, info: &PageInfo, page: usize) -> Vec<SeenRow> {
    let blocks = halopdf_edit::text_blocks(cos, page).unwrap_or_default();
    let seen = blocks.into_iter().enumerate().filter(|(_, b)| b.invisible).map(|(block, b)| SeenRow {
        block,
        at: b.frame.mapped(|[x, y]| info.user_to_view_f64(x, y)),
        whole: b.rows.len() == 1,
        text: b.editor_text,
    });
    seen.collect()
}
