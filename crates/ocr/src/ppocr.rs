//! The built-in engine: PP-OCRv6 small (PaddlePaddle, Apache-2.0; see ATTRIBUTION.toml), a text
//! detector and a line recogniser run by rten. It reads Chinese, Japanese and the Latin alphabet
//! with its accents, and says how sure it is of each character and where along the line it saw it.
//!
//! The detector gives each pixel a probability of lying in the core of a text line; the cores are
//! grown back to whole lines. Each line is cut out along the way it lies, scaled to the recogniser's
//! height and read as a row of steps, a character (or none) at each ("CTC"). A page where one ink
//! crosses another, such as a watermark or a seal its text, is read ink by ink (`inks`).

use std::cell::{OnceCell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use rten_imageproc::{PointF, RetrievalMode, RotatedRect, Vec2, convex_hull, find_contours};
use rten_tensor::prelude::*;
use rten_tensor::{NdTensor, NdTensorView, Tensor};

use super::{LANGUAGES, Line, OcrError, OcrImage, RecognizeOptions, Recognizer, Tilted, Word};
use crate::marks::{Char, ReadLine};
use crate::{directions, stacked};

mod inks;

/// The files, as ATTRIBUTION.toml names them, each with its SHA-256: nothing else is loaded.
const DETECTION: (&str, &str) = ("ppocrv6-small-det.onnx", "d73e0058b7a8086bbd57f3d10b8bcd4ff95363f67e06e2762b5e814fe9c9410e");
const RECOGNITION: (&str, &str) = ("ppocrv6-small-rec.onnx", "5435fd747c9e0efe15a96d0b378d5bd157e9492ed8fd80edf08f30d02fa24634");
/// The recogniser's settings, which list the characters it knows.
const CHARACTERS: (&str, &str) = ("ppocrv6-small-rec.yml", "ab078671bb49f06228eadccd34f1bb501e157f7a047095ffb943ba81512c77d1");

/// The name its words carry.
const ID: &str = "ppocr";

pub(crate) const FILES: [(&str, &str); 3] = [DETECTION, RECOGNITION, CHARACTERS];

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Where the release packages have the models, for a program in `exe_dir`.
pub(crate) fn dirs_beside_exe(exe_dir: &Path) -> [PathBuf; 3] {
    [exe_dir.join("models"), exe_dir.join("../Resources/models"), exe_dir.join("../share/halopdf/models")]
}

/// The directories looked in, in order: `$HALOPDF_MODELS`, those of a release package, and the
/// source tree's `assets/models/`.
fn search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(d) = std::env::var_os("HALOPDF_MODELS") {
        dirs.push(PathBuf::from(d));
    }
    if let Some(exe) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        dirs.extend(dirs_beside_exe(&exe));
    }
    dirs.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models"));
    dirs
}

/// The first of `dirs` that has all the files. One that lacks some, as after a download that was cut
/// off, is passed over.
pub(crate) fn complete(dirs: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    dirs.into_iter().find(|d| FILES.iter().all(|(f, _)| d.join(f).is_file()))
}

/// A pixel this likely to be text is part of a line's core, and a core this likely on average is a
/// line; a core is grown on every side by its area over its perimeter times [`GROW`]. The model's
/// own settings.
const TEXT: f32 = 0.2;
const LINE: f32 = 0.45;
const GROW: f32 = 1.4;
/// The most lines read from one page.
const MAX_LINES: usize = 3000;
/// The detector reads whole pages at their own size, up to this many pixels: about 200 dpi on a
/// letter page, where 6 pt print is still 16 pixels tall.
const DETECT_PIXELS: f64 = 4.0e6;
/// Its input's sides are multiples of this.
const STRIDE: usize = 32;
/// The recogniser reads lines this tall, no narrower than [`MIN_WIDTH`] and no wider than
/// [`MAX_WIDTH`].
const HEIGHT: usize = 48;
const MIN_WIDTH: usize = 320;
const MAX_WIDTH: usize = 3200;

/// What a model takes for each colour, blue first: less its `mean` and over its `deviation`.
struct Scale {
    mean: [f32; 3],
    deviation: [f32; 3],
}

const DETECTOR: Scale = Scale { mean: [0.406, 0.456, 0.485], deviation: [0.225, 0.224, 0.229] };
const READER: Scale = Scale { mean: [0.5; 3], deviation: [0.5; 3] };

/// A character read: how sure (0–1), and where along the line (0–1) its first and last step end.
#[derive(Clone, Copy, Debug)]
struct Read {
    char: char,
    sure: f32,
    from: f32,
    to: f32,
}

impl Read {
    fn middle(&self) -> f32 {
        0.5 * (self.from + self.to)
    }
}

/// The loaded models.
pub struct PpOcr {
    detection: rten::Model,
    recognition: rten::Model,
    /// The character of each class; class 0 is none.
    classes: Vec<Option<char>>,
}

impl PpOcr {
    /// Whether the models are installed.
    pub fn installed() -> bool {
        complete(search_dirs()).is_some()
    }

    /// Load the installed models.
    pub fn find() -> Result<PpOcr, OcrError> {
        Self::load(&complete(search_dirs()).ok_or(OcrError::NoModels)?)
    }

    /// Load the models in `dir`.
    pub fn load(dir: &Path) -> Result<PpOcr, OcrError> {
        let read = |(file, sha256): (&str, &str)| {
            let path = dir.join(file);
            let failed = |why: String| OcrError::Load(path.display().to_string(), why);
            let bytes = std::fs::read(&path).map_err(|e| failed(e.to_string()))?;
            if sha256_hex(&bytes) != sha256 {
                return Err(failed("not the expected model file (SHA-256 differs)".into()));
            }
            Ok(bytes)
        };
        let model = |file: (&str, &str)| rten::Model::load(read(file)?).map_err(|e| OcrError::Load(file.0.into(), e.to_string()));
        let classes = classes(&String::from_utf8_lossy(&read(CHARACTERS)?));
        Ok(PpOcr { detection: model(DETECTION)?, recognition: model(RECOGNITION)?, classes })
    }

    /// Every character it can read.
    pub fn characters(&self) -> impl Iterator<Item = char> + '_ {
        self.classes.iter().flatten().copied()
    }

    /// The lines of text on `image`, unordered: their boxes, as they lie. With a `view`, only those in it, which it has turned so
    /// that lines that fall as it does are level; beyond the page it is white. At `scale` at most of its size. Then the places that
    /// have something of text, but not as a line has it.
    fn detect(&self, image: &OcrImage, part: Option<&RotatedRect>, scale: f64) -> Result<[Vec<RotatedRect>; 2], OcrError> {
        let (w, h) = (image.width() as usize, image.height() as usize);
        let whole = RotatedRect::new(PointF::from_yx(h as f32 / 2.0, w as f32 / 2.0), Vec2::from_yx(-1.0, 0.0), w as f32, h as f32);
        let view = part.copied().unwrap_or(whole);
        let shrink = (DETECT_PIXELS / (f64::from(view.width()) * f64::from(view.height()))).sqrt().min(scale);
        let side = |v: f32| ((f64::from(v) * shrink / STRIDE as f64).round() as usize).max(1) * STRIDE;
        let (dw, dh) = (side(view.width()), side(view.height()));
        let input = sample(image, &view, (dw, dh), dw, &DETECTOR, part.is_some());
        let map = run(&self.detection, input)?;
        let &[_, _, mh, mw] = map.shape() else { return Err(OcrError::Recognize("unexpected detector output".into())) };
        let map = map.into_shape([mh, mw]);
        let (sx, sy) = (view.width() / mw as f32, view.height() / mh as f32);
        let core = map.map(|p| *p > TEXT);
        let (mut found, mut doubtful) = (Vec::new(), Vec::new());
        for outline in find_contours(core.view(), RetrievalMode::External).iter() {
            let points: Vec<PointF> = outline.iter().map(|p| p.to_f32()).collect();
            let Some(rect) = least_rect(&points) else { continue };
            if rect.width().min(rect.height()) < 2.0 {
                continue;
            }
            let line = mean_inside(map.view(), &rect) >= LINE;
            let (a, b) = (rect.width() + 1.0, rect.height() + 1.0);
            let grow = 2.0 * GROW * a * b / (2.0 * (a + b));
            let at = on_page(&rect, a + grow, b + grow, sx, sy);
            if line { &mut found } else { &mut doubtful }.push(if part.is_some() { turned_back(&at, &view) } else { at });
            if found.len() == MAX_LINES {
                break;
            }
        }
        Ok([found, doubtful])
    }

    /// The characters of the line in `at`, and its picture.
    fn read(&self, image: &OcrImage, at: &RotatedRect) -> Result<(Vec<Read>, Strip), OcrError> {
        self.read_in(&[image], at)
    }

    /// The characters of the line in `at`, which each of `images` shows in its own way: at each step what they say together. And
    /// its picture in the first.
    fn read_in(&self, images: &[&OcrImage], at: &RotatedRect) -> Result<(Vec<Read>, Strip), OcrError> {
        let wide = (at.width() / at.height().max(1.0) * HEIGHT as f32).ceil() as usize;
        let wide = wide.clamp(8, MAX_WIDTH);
        let padded = wide.max(MIN_WIDTH).next_multiple_of(8);
        let mut all: Option<(NdTensor<f32, 2>, Strip)> = None;
        for image in images {
            let input = sample(image, at, (wide, HEIGHT), padded, &READER, false);
            let strip = Strip::of(input.view(), wide);
            let out = run(&self.recognition, input)?;
            let &[_, steps, classes] = out.shape() else { return Err(OcrError::Recognize("unexpected recogniser output".into())) };
            let out = out.into_shape([steps, classes]);
            match &mut all {
                Some((sum, _)) => sum.iter_mut().zip(out.iter()).for_each(|(sum, p)| *sum += p),
                None => all = Some((out, strip)),
            }
        }
        let Some((mut out, strip)) = all else { return Err(OcrError::EmptyImage) };
        if images.len() > 1 {
            out.iter_mut().for_each(|p| *p /= images.len() as f32);
        }
        let stretch = padded as f32 / wide as f32;
        let mut read = self.decode(out.view(), stretch);
        self.fill(&mut read, out.view(), stretch, &strip);
        widen_marks(&mut read);
        // The model writes the zero of Han figures with the ring that marks list items.
        for i in 1..read.len() {
            if read[i].char == '○' && is_square(read[i - 1].char) {
                read[i].char = '〇';
            }
        }
        Ok((read, strip))
    }

    /// The characters a row of steps spells: the likeliest class at each, a repeated one once.
    /// `padded` is how many times wider than the line the row is.
    fn decode(&self, steps: NdTensorView<f32, 2>, padded: f32) -> Vec<Read> {
        let mut read: Vec<Read> = Vec::new();
        let (n, mut last) = (steps.size(0) as f32, 0);
        for (i, step) in steps.axis_iter(0).enumerate() {
            let (class, sure) = step.iter().enumerate().fold((0, 0.0), |best, (c, p)| if *p > best.1 { (c, *p) } else { best });
            // A character shows a little after its middle (measured on printed lines).
            let place = |i: f32| ((i - 0.3) / n * padded).clamp(0.0, 1.0);
            if let Some(char) = self.classes.get(class).copied().flatten() {
                match read.last_mut().filter(|_| class == last) {
                    Some(r) => (r.to, r.sure) = (place(i as f32 + 1.0), r.sure.max(sure)),
                    None => read.push(Read { char, sure, from: place(i as f32), to: place(i as f32 + 1.0) }),
                }
            }
            last = class;
        }
        read
    }

    /// Put in what was passed over between two square characters: where they stand two apart with
    /// ink between them, the likeliest character there, however unsure.
    fn fill(&self, read: &mut Vec<Read>, steps: NdTensorView<f32, 2>, padded: f32, strip: &Strip) {
        let Some(em) = square_em(read) else { return };
        let n = steps.size(0) as f32;
        let mut i = 1;
        while i < read.len() {
            let (a, b) = (read[i - 1], read[i]);
            let middle = 0.5 * (a.middle() + b.middle());
            let (from, to) = (middle - 0.35 * em, middle + 0.35 * em);
            let apart = (b.middle() - a.middle()) / em;
            if is_square(a.char) && is_square(b.char) && (1.65..2.4).contains(&apart) && strip.ink_box(from, to).is_some() {
                let step = |t: f32| (t / padded * n + 0.3).round().clamp(0.0, n - 1.0) as usize;
                let likely = (step(from)..=step(to))
                    .flat_map(|t| self.classes.iter().enumerate().filter_map(move |(c, char)| Some((char.filter(|c| *c != ' ')?, steps[[t, c]]))))
                    .max_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((char, sure)) = likely.filter(|(_, sure)| *sure > 0.01) {
                    read.insert(i, Read { char, sure, from: middle - 0.05 * em, to: middle + 0.05 * em });
                    i += 1;
                }
            }
            i += 1;
        }
    }

    /// The text on `image`, line by line in reading order.
    pub fn recognize(&self, image: &OcrImage) -> Result<Vec<Line>, OcrError> {
        let found = Found { ocr: self, image, lines: OnceCell::new() };
        match self.recognize_inks(image, &found)? {
            Some(lines) => Ok(lines),
            // The page as it is.
            None => {
                let lines = self.lines(image, &found.get()?.0)?;
                Ok(arranged(self.as_the_page_lies(image, lines.into_iter().flatten().collect())?))
            }
        }
    }

    /// Read the lines found in `boxes`, each in its place.
    fn lines(&self, image: &OcrImage, boxes: &[RotatedRect]) -> Result<Vec<Option<ReadLine>>, OcrError> {
        self.lines_with(image, boxes, |_, line| Ok(line))
    }

    /// [`PpOcr::lines`], and what `then` makes of each, given its box and the way it lies, on the same thread.
    fn lines_with(
        &self,
        image: &OcrImage,
        boxes: &[RotatedRect],
        then: impl Fn((&RotatedRect, Option<RotatedRect>), Option<ReadLine>) -> Result<Option<ReadLine>, OcrError> + Sync,
    ) -> Result<Vec<Option<ReadLine>>, OcrError> {
        let laid: Vec<(RotatedRect, Option<RotatedRect>)> = boxes.iter().copied().zip(directions::settled(image, boxes)).collect();
        // Which way the first few lines lie that run up or down the page helps with the others.
        let steep = |laid: &Option<RotatedRect>| laid.as_ref().is_some_and(|at| directions::falls(at).abs() > 45.0);
        let few: Vec<usize> = (0..laid.len()).filter(|i| steep(&laid[*i].1)).take(3).collect();
        let read = |i: &usize, ends: &mut Ends| {
            let (at, laid) = &laid[*i];
            then((at, *laid), self.line(image, at, *laid, ends)?)
        };
        let first = on_all(&few, |i| {
            let mut ends = Ends::default();
            read(i, &mut ends).map(|line| (*i, line, ends.seen))
        });
        let first = first.into_iter().collect::<Result<Vec<_>, _>>()?;
        let ends = Ends { seen: first.iter().flat_map(|(_, _, seen)| seen.iter().copied()).collect() };
        let others: Vec<usize> = (0..laid.len()).filter(|i| !few.contains(i)).collect();
        let rest = on_all(&others, |i| read(i, &mut Ends { seen: ends.seen.clone() }).map(|line| (*i, line)));
        let mut out: Vec<Option<ReadLine>> = Vec::new();
        out.resize_with(laid.len(), || None);
        for (i, line) in first.into_iter().map(|(i, line, _)| Ok((i, line))).chain(rest).collect::<Result<Vec<_>, OcrError>>()? {
            out[i] = line;
        }
        Ok(out)
    }

    /// Read the line found in `at`, which lies as `laid` says when it isn't level. `None` when it says nothing.
    fn line(&self, image: &OcrImage, at: &RotatedRect, laid: Option<RotatedRect>, ends: &mut Ends) -> Result<Option<ReadLine>, OcrError> {
        let as_found = || self.reading(image, *at, false);
        let Some(laid) = laid else {
            let first = as_found()?;
            return Ok(self.right_way_up(image, first, 180.0)?.said());
        };
        let falls = directions::falls(&laid);
        let turned = |end: End| directions::laid(&laid, if end == End::Under { falls + 180.0 } else { falls });
        if falls.abs() <= 45.0 {
            let line = self.reading(image, laid, true)?;
            let line = self.right_way_up(image, line, falls + 180.0)?;
            // Of a mark or two the box says little.
            let said = line.chars.iter().filter(|c| c.0.is_alphanumeric()).count();
            if said < SHORT && !(said + 1 == SHORT && line.sure > 95.0) {
                return Ok(as_found()?.said());
            }
            return Ok(line.said());
        }
        // One that runs up or down the page is turned either way, or is a column of upright characters.
        match ends.agreed() {
            Some(End::Neither) => return Ok(as_found()?.said()),
            Some(end) => {
                let read = self.reading(image, turned(end), true)?;
                if read.sure > SURE {
                    return Ok(read.said());
                }
            }
            None => {}
        }
        let [down, up] = [self.reading(image, turned(End::Over), true)?, self.reading(image, turned(End::Under), true)?];
        let (end, best) = if up.sure > down.sure { (End::Under, up) } else { (End::Over, down) };
        // A figure or a letter by itself is higher than wide as it stands.
        if best.letters() < SHORT || best.sure < UNSURE {
            return Ok(as_found()?.said());
        }
        let found = as_found()?;
        if self.stands(image, &found, best.sure)? {
            ends.seen.push(End::Neither);
            return Ok(found.said());
        }
        ends.seen.push(end);
        Ok(best.said())
    }

    /// `line`, or what is read there the other way up, falling by `over` degrees, when that is clearly it. What reads well, all
    /// along the line, isn't tried.
    fn right_way_up(&self, image: &OcrImage, line: ReadLine, over: f32) -> Result<ReadLine, OcrError> {
        let few = (line.letters() as f32) < 0.3 * line.at.width() / line.at.height().max(1.0);
        if line.sure >= 90.0 && !few || line.letters() < SHORT && !few {
            return Ok(line);
        }
        let over = self.reading(image, directions::laid(&line.at, over), true)?;
        let surer = over.sure > SURE.max(line.sure + 8.0) || few && over.sure > 90.0 && over.letters() > 2 * line.letters();
        Ok(if surer && over.letters() >= SHORT { over } else { line })
    }

    /// `lines` of a page that lies on its side or upside down, as many of them say, with those that were too short to tell read
    /// the same way. The pieces of a slanted or turned line are one.
    fn as_the_page_lies(&self, image: &OcrImage, lines: Vec<ReadLine>) -> Result<Vec<ReadLine>, OcrError> {
        Ok(joined(self.turned_with_the_page(image, lines)?))
    }

    fn turned_with_the_page(&self, image: &OcrImage, mut lines: Vec<ReadLine>) -> Result<Vec<ReadLine>, OcrError> {
        let quarter = |line: &ReadLine| {
            let along = line.line.words.first().and_then(|w| w.tilt).map_or([1.0, 0.0], |at| at.along);
            (along[1].atan2(along[0]).to_degrees() / 90.0).round().rem_euclid(4.0) as usize
        };
        let mut letters = [0; 4];
        lines.iter().filter(|line| line.letters() >= SHORT).for_each(|line| letters[quarter(line)] += line.letters());
        let Some(page) = (1..4).max_by_key(|k| letters[*k]).filter(|k| 10 * letters[*k] > 3 * letters.iter().sum::<usize>()) else {
            return Ok(lines);
        };
        for line in lines.iter_mut().filter(|line| quarter(line) != page) {
            let by = page + 4 - quarter(line);
            let (w, h) = if by % 2 == 0 { (line.at.width(), line.at.height()) } else { (line.at.height(), line.at.width()) };
            let own = directions::falls(&line.at);
            // One found as good as level is so.
            let level =
                line.line.words.iter().all(|w| w.tilt.is_none()) && own.abs() < (0.25 * line.at.height() / line.at.width()).atan().to_degrees();
            let falls = if level { 90.0 * page as f32 } else { own + 90.0 * by as f32 };
            let at = directions::laid(&RotatedRect::new(line.at.center(), line.at.up_axis(), w, h), falls);
            let again = self.reading(image, at, true)?;
            // "860" says 098 upside down.
            let room = if line.letters() < SHORT { 25.0 } else { 5.0 };
            if again.letters() > 0 && again.sure > line.sure - room {
                *line = again;
            }
        }
        Ok(lines)
    }

    fn reading(&self, image: &OcrImage, at: RotatedRect, slanted: bool) -> Result<ReadLine, OcrError> {
        self.reading_in(&[image], at, slanted)
    }

    fn reading_in(&self, images: &[&OcrImage], at: RotatedRect, slanted: bool) -> Result<ReadLine, OcrError> {
        let (read, strip) = self.read_in(images, &at)?;
        let sure = 100.0 * read.iter().map(|r| r.sure).sum::<f32>() / read.len().max(1) as f32;
        let read = strip.spaced(read);
        let places = spans(&read).into_iter().zip(&read).filter(|(_, r)| !r.char.is_whitespace());
        let chars = places.map(|((from, to), r)| (r.char, r.sure, [from * at.width(), to * at.width()])).collect();
        Ok(ReadLine { line: Line { words: words(&read, &at, &strip, slanted) }, at, sure, chars, copy: false })
    }

    /// Whether the characters of the column `line` stand upright, one under the other: side by side they say the same, or are
    /// surer than `sure`, which they are lying.
    fn stands(&self, image: &OcrImage, line: &ReadLine, sure: f32) -> Result<bool, OcrError> {
        let text = stacked::characters(std::slice::from_ref(&line.line));
        let row = stacked::bounds(&line.line).and_then(|rect| stacked::side_by_side(image, rect, text.len()));
        let Some(row) = row else { return Ok(false) };
        let (w, h) = (row.width() as f32, row.height() as f32);
        let side = self.reading(&row, RotatedRect::new(PointF::from_yx(0.5 * h, 0.5 * w), Vec2::from_yx(-1.0, 0.0), w, h), false)?;
        let read = stacked::characters(std::slice::from_ref(&side.line));
        let same = stacked::in_both(&text, &read) as f32 >= stacked::SAME * text.len() as f32;
        Ok(same || side.sure > sure && read.len() + 1 >= text.len())
    }

    /// The characters of the one line inside `line`, each with its box.
    pub fn char_boxes(&self, image: &OcrImage, line: [f32; 4]) -> Option<Vec<(char, [f32; 4])>> {
        let [left, top, right, bottom] = line;
        if !(line.iter().all(|v| v.is_finite()) && right > left && bottom > top) {
            return None;
        }
        let pad = 0.12 * (bottom - top);
        let centre = PointF::from_yx((top + bottom) / 2.0, (left + right) / 2.0);
        let at = RotatedRect::new(centre, Vec2::from_yx(-1.0, 0.0), right - left + 2.0 * pad, bottom - top + 2.0 * pad);
        let (read, _) = self.read(image, &at).ok()?;
        let x = |t: f32| (left - pad + t * at.width()).clamp(left, right);
        Some(spans(&read).into_iter().zip(&read).map(|((a, b), r)| (r.char, [x(a), top, x(b), bottom])).collect())
    }
}

impl ReadLine {
    fn letters(&self) -> usize {
        self.line.words.iter().map(|w| w.text.chars().count()).sum()
    }

    fn said(self) -> Option<ReadLine> {
        (!self.line.words.is_empty()).then_some(self)
    }
}

/// The lines found on a page as it is, and the places that may have been lines, looked for when they are first asked for.
struct Found<'a> {
    ocr: &'a PpOcr,
    image: &'a OcrImage,
    lines: OnceCell<(Vec<RotatedRect>, Vec<RotatedRect>)>,
}

impl Found<'_> {
    fn get(&self) -> Result<&(Vec<RotatedRect>, Vec<RotatedRect>), OcrError> {
        if let Some(lines) = self.lines.get() {
            return Ok(lines);
        }
        let [found, doubtful] = self.ocr.detect(self.image, None, 1.0)?;
        let lines = whole_rows(found.iter().map(upright).collect());
        Ok(self.lines.get_or_init(|| (lines, doubtful.iter().map(upright).collect())))
    }
}

/// How sure the characters of a line have to be on average (0–100) to say which way it lies: at least, and to leave no doubt.
/// One of fewer characters than [`SHORT`] doesn't tell.
const UNSURE: f32 = 70.0;
const SURE: f32 = 85.0;
const SHORT: usize = 3;

/// Which way the letters of a line that runs up or down the page lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    /// It reads downwards, its letters fallen over to the right.
    Over,
    /// It reads upwards.
    Under,
    /// It reads downwards, and its letters stand upright.
    Neither,
}

/// Which way those lines of a page lay so far.
#[derive(Default)]
struct Ends {
    seen: Vec<End>,
}

impl Ends {
    /// What the first few agree on is so for all.
    fn agreed(&self) -> Option<End> {
        self.seen.first().copied().filter(|first| self.seen.len() >= 3 && self.seen.iter().all(|end| end == first))
    }
}

/// The classes the recogniser tells apart: none, the characters listed in its settings, a space.
fn classes(settings: &str) -> Vec<Option<char>> {
    let listed = settings.lines().skip_while(|l| l.trim() != "character_dict:").skip(1).map_while(|l| l.strip_prefix("  - "));
    let char = |v: &str| {
        let v = match v.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
            Some("''") => "'",
            Some(v) => v,
            None => v,
        };
        v.chars().next()
    };
    std::iter::once(None).chain(listed.map(char)).chain([Some(' ')]).collect()
}

thread_local! {
    /// Where the models run for this thread, when it is one of several that each run them by themselves.
    static ALONE: RefCell<Option<Arc<rten::ThreadPool>>> = const { RefCell::new(None) };
}

/// Do `work` for each of `items`, on several threads. A line keeps one processor busy, where a page keeps them all.
fn on_all<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    // As many as the models run on: half of the processors, or on a computer with fast and slow ones about the fast ones.
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().div_ceil(2)).min(items.len()).min(12);
    if threads < 2 {
        return items.iter().map(work).collect();
    }
    let (next, done) = (AtomicUsize::new(0), Mutex::new(Vec::with_capacity(items.len())));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                ALONE.set(Some(Arc::new(rten::ThreadPool::with_num_threads(1))));
                while let Some((i, item)) = Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|i| Some((i, items.get(i)?))) {
                    let result = work(item);
                    done.lock().unwrap_or_else(PoisonError::into_inner).push((i, result));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_else(PoisonError::into_inner);
    done.sort_unstable_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, result)| result).collect()
}

fn run(model: &rten::Model, input: NdTensor<f32, 4>) -> Result<Tensor<f32>, OcrError> {
    let failed = |e: &dyn std::fmt::Display| OcrError::Recognize(e.to_string());
    let alone = ALONE.with_borrow(Clone::clone).map(|pool| {
        let mut options = rten::RunOptions::default();
        options.thread_pool = Some(pool);
        options
    });
    let out = model.run_one(input.into(), alone).map_err(|e| failed(&e))?;
    out.try_into().map_err(|e| failed(&e))
}

/// The part of `image` inside `at`, turned upright and scaled to `w` × `h`, as the models take it. The row is `padded` wide,
/// the rest zero. Beyond the page it goes on as at its edge, or is white with `bounded`.
fn sample(image: &OcrImage, at: &RotatedRect, (w, h): (usize, usize), padded: usize, scale: &Scale, bounded: bool) -> NdTensor<f32, 4> {
    let (iw, ih) = (image.width() as usize, image.height() as usize);
    let up = at.up_axis();
    let (down, along) = ((-up.x, -up.y), (-up.y, up.x));
    let (sx, sy) = (at.width() / w as f32, at.height() / h as f32);
    // Shrinking averages all the pixels that fall in one.
    let (nx, ny) = ((sx.ceil() as usize).clamp(1, 8), (sy.ceil() as usize).clamp(1, 8));
    let centre = at.center();
    let pixels = image.rgba().as_chunks::<4>().0;
    let pixel = |x: usize, y: usize| pixels.get(y * iw + x).copied().unwrap_or([255; 4]);
    let mut out = NdTensor::zeros([1, 3, h, padded.max(w)]);
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0.0f32; 3];
            for j in 0..ny {
                for i in 0..nx {
                    let u = (x as f32 + (i as f32 + 0.5) / nx as f32) * sx - at.width() / 2.0;
                    let v = (y as f32 + (j as f32 + 0.5) / ny as f32) * sy - at.height() / 2.0;
                    let (px, py) = (centre.x + u * along.0 + v * down.0 - 0.5, centre.y + u * along.1 + v * down.1 - 0.5);
                    if bounded && !((-1.0..=iw as f32).contains(&px) && (-1.0..=ih as f32).contains(&py)) {
                        sum.iter_mut().for_each(|s| *s += 255.0);
                        continue;
                    }
                    let (px, py) = (px.clamp(0.0, (iw - 1) as f32), py.clamp(0.0, (ih - 1) as f32));
                    let (x0, y0) = (px as usize, py as usize);
                    let (x1, y1) = ((x0 + 1).min(iw - 1), (y0 + 1).min(ih - 1));
                    let (fx, fy) = (px - x0 as f32, py - y0 as f32);
                    let corners = [
                        (pixel(x0, y0), (1.0 - fx) * (1.0 - fy)),
                        (pixel(x1, y0), fx * (1.0 - fy)),
                        (pixel(x0, y1), (1.0 - fx) * fy),
                        (pixel(x1, y1), fx * fy),
                    ];
                    for (p, share) in corners {
                        for (s, v) in sum.iter_mut().zip([p[2], p[1], p[0]]) {
                            *s += share * f32::from(v);
                        }
                    }
                }
            }
            for c in 0..3 {
                out[[0, c, y, x]] = (sum[c] / (255.0 * (nx * ny) as f32) - scale.mean[c]) / scale.deviation[c];
            }
        }
    }
    out
}

/// `at`, given in the picture of `view` that has it level, on the page.
fn turned_back(at: &RotatedRect, view: &RotatedRect) -> RotatedRect {
    let (c, up, by) = (at.center(), at.up_axis(), view.up_axis());
    let centre = directions::point(view, c.x - 0.5 * view.width(), c.y - 0.5 * view.height());
    RotatedRect::new(centre, Vec2::from_yx(up.x * by.x - up.y * by.y, -up.x * by.y - up.y * by.x), at.width(), at.height())
}

/// The smallest rectangle around `points`: one of its sides lies along a side of their hull.
fn least_rect(points: &[PointF]) -> Option<RotatedRect> {
    let hull = convex_hull(points);
    let sides = hull.iter().zip(hull.iter().cycle().skip(1)).map(|(a, b)| (b.x - a.x, b.y - a.y));
    // One point, or a row of them, has no sides to try.
    let level = std::iter::once((1.0, 0.0));
    sides
        .chain(level)
        .filter_map(|(dx, dy)| {
            let len = dx.hypot(dy);
            if len < 1e-3 {
                return None;
            }
            let (ax, ay) = (dx / len, dy / len);
            let reach = |along: (f32, f32)| {
                points.iter().map(|p| p.x * along.0 + p.y * along.1).fold((f32::INFINITY, f32::NEG_INFINITY), |r, v| (r.0.min(v), r.1.max(v)))
            };
            let ((u0, u1), (v0, v1)) = (reach((ax, ay)), reach((-ay, ax)));
            let (u, v) = (0.5 * (u0 + u1), 0.5 * (v0 + v1));
            let centre = PointF::from_yx(u * ay + v * ax, u * ax - v * ay);
            Some(((u1 - u0) * (v1 - v0), RotatedRect::new(centre, Vec2::from_yx(-ax, ay), u1 - u0, v1 - v0)))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, rect)| rect)
}

/// The mean of `map` inside `rect`.
fn mean_inside(map: NdTensorView<f32, 2>, rect: &RotatedRect) -> f32 {
    let (up, centre) = (rect.up_axis(), rect.center());
    let (nx, ny) = ((rect.width().ceil() as usize).clamp(1, 512), (rect.height().ceil() as usize).clamp(1, 64));
    let [h, w] = map.shape();
    let mut sum = 0.0;
    for j in 0..ny {
        for i in 0..nx {
            let u = ((i as f32 + 0.5) / nx as f32 - 0.5) * rect.width();
            let v = ((j as f32 + 0.5) / ny as f32 - 0.5) * rect.height();
            let x = (centre.x - u * up.y - v * up.x).clamp(0.0, (w - 1) as f32);
            let y = (centre.y + u * up.x - v * up.y).clamp(0.0, (h - 1) as f32);
            sum += map[[y as usize, x as usize]];
        }
    }
    sum / (nx * ny) as f32
}

/// `rect` on the detector's map, `w` × `h` there, in page pixels.
fn on_page(rect: &RotatedRect, w: f32, h: f32, sx: f32, sy: f32) -> RotatedRect {
    // The outline runs through pixel centres; the two scales differ by the rounding to `STRIDE`.
    let (up, c) = (rect.up_axis(), rect.center());
    let up = Vec2::from_yx(up.y / sy, up.x / sx);
    let along = |x: f32, y: f32| (x * sx).hypot(y * sy);
    let axis = rect.up_axis();
    RotatedRect::new(PointF::from_yx((c.y + 0.5) * sy, (c.x + 0.5) * sx), up.normalized(), w * along(axis.y, axis.x), h * along(axis.x, axis.y))
}

/// `rect` with its width along its text: the long way, left to right, or from top to bottom for a
/// line that runs down the page.
fn upright(rect: &RotatedRect) -> RotatedRect {
    let (up, w, h) = (rect.up_axis(), rect.width(), rect.height());
    // Nearly square boxes lie as the page does; others along their longer side.
    let level = up.y.abs() >= up.x.abs();
    let turn = if w.max(h) < 1.5 * w.min(h) { !level } else { w < h };
    let (up, w, h) = if turn { (Vec2::from_yx(-up.x, up.y), h, w) } else { (up, w, h) };
    let flip = if up.y.abs() >= up.x.abs() { up.y > 0.0 } else { up.x < 0.0 };
    let up = if flip { Vec2::from_yx(-up.y, -up.x) } else { up };
    RotatedRect::new(rect.center(), up, w, h)
}

/// Whether `c` is as wide as it is high.
pub(crate) fn is_square(c: char) -> bool {
    matches!(c, '〇' | '\u{3041}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}')
}

/// How far apart the square characters of a line stand, when it has some side by side.
fn square_em(read: &[Read]) -> Option<f32> {
    let mut ems: Vec<f32> = read.windows(2).filter(|p| is_square(p[0].char) && is_square(p[1].char)).map(|p| p[1].middle() - p[0].middle()).collect();
    ems.sort_by(f32::total_cmp);
    ems.get(ems.len() / 2).copied()
}

/// The model takes a full-width comma for a plain one now and then: the room it has between its
/// neighbours tells.
fn widen_marks(read: &mut [Read]) {
    let Some(em) = square_em(read) else { return };
    for i in 1..read.len().saturating_sub(1) {
        let wide = match read[i].char {
            ',' => '，',
            ':' => '：',
            ';' => '；',
            '!' => '！',
            '?' => '？',
            _ => continue,
        };
        let half = if is_square(read[i + 1].char) { 0.5 } else { 0.25 };
        if is_square(read[i - 1].char) && read[i + 1].middle() - read[i - 1].middle() > (0.5 + 0.64 + half) * em {
            read[i].char = wide;
        }
    }
}

/// The detector may part a line at a wide space: put pieces of one height that stand on one row,
/// closer than two columns would, back together.
fn whole_rows(mut pieces: Vec<RotatedRect>) -> Vec<RotatedRect> {
    pieces.sort_by(|a, b| a.center().x.total_cmp(&b.center().x));
    let mut rows: Vec<RotatedRect> = Vec::with_capacity(pieces.len());
    for piece in pieces {
        let follows = |row: &RotatedRect| {
            let (up, h) = (row.up_axis(), row.height());
            let (dx, dy) = (piece.center().x - row.center().x, piece.center().y - row.center().y);
            let (along, across) = (dy * up.x - dx * up.y, dx * up.x + dy * up.y);
            let gap = along - 0.5 * (row.width() + piece.width());
            let turned = (up.x * piece.up_axis().y - up.y * piece.up_axis().x).abs();
            (0.7..1.4).contains(&(piece.height() / h)) && across.abs() < 0.25 * h && gap > -0.5 * h && gap < 0.5 * h && turned < 0.05
        };
        match rows.iter_mut().find(|r| follows(r)) {
            Some(row) => {
                let corners: Vec<PointF> = row.corners().into_iter().chain(piece.corners()).collect();
                *row = least_rect(&corners).map_or(*row, |r| upright(&r));
            }
            None => rows.push(piece),
        }
    }
    rows
}

/// Put the pieces of lines that aren't level together, as [`whole_rows`] does with boxes: those of one height that follow each
/// other on one line, closer than two columns would.
fn joined(lines: Vec<ReadLine>) -> Vec<ReadLine> {
    let (mut pieces, mut out): (Vec<ReadLine>, Vec<ReadLine>) =
        lines.into_iter().partition(|l| l.line.words.iter().all(|w| w.tilt.is_some()) && !l.copy);
    let start = |l: &ReadLine| {
        let at = directions::tilted(&l.at);
        at.origin[0] * at.along[0] + at.origin[1] * at.along[1]
    };
    pieces.sort_by(|a, b| start(a).total_cmp(&start(b)));
    let level = out.len();
    for piece in pieces {
        let next = directions::tilted(&piece.at);
        let follows = |row: &ReadLine| {
            let own = directions::tilted(&row.at);
            let ([long, high], [along, down]) = (own.size, own.own(next.origin));
            let apart = down + 0.5 * next.size[1] - 0.5 * high;
            own.degrees_to(&next).abs() < 3.0
                && (0.7..1.4).contains(&(next.size[1] / high))
                && apart.abs() < 0.25 * high
                && (-0.5..0.5).contains(&((along - long) / high))
        };
        match out[level..].iter_mut().find(|row| follows(row)) {
            Some(row) => follow(row, piece),
            None => out.push(piece),
        }
    }
    out
}

/// Two words that are one.
fn one_word(a: &Word, b: &Word) -> Word {
    let [long, more] = [a, b].map(|w| w.text.chars().count() as f32);
    let sure = a.confidence.zip(b.confidence).map(|(x, y)| (long * x + more * y) / (long + more));
    let text = format!("{}{}", a.text, b.text);
    let word = match a.tilt {
        Some(at) => Word::tilted(text, at.with([b.at()]), ID),
        None => Word::new(text, [a.rect[0].min(b.rect[0]), a.rect[1].min(b.rect[1]), a.rect[2].max(b.rect[2]), a.rect[3].max(b.rect[3])], ID),
    };
    Word { confidence: sure, ..word }
}

/// Put `piece`, the next of its line, after `row`.
fn follow(row: &mut ReadLine, piece: ReadLine) {
    let (own, next) = (directions::tilted(&row.at), directions::tilted(&piece.at));
    let whole = own.with([next]);
    let moved = |by: f32, chars: &[Char]| chars.iter().map(|(c, sure, at)| (*c, *sure, at.map(|v| v + by))).collect::<Vec<_>>();
    let start = |at: &Tilted| whole.own(at.origin)[0] as f32;
    let chars = [moved(start(&own), &row.chars), moved(start(&next), &piece.chars)].concat();
    let mut words = piece.line.words.into_iter().peekable();
    // Letters found one by one are of one word.
    if let (Some(last), Some(first)) = (row.line.words.last_mut(), words.peek()) {
        let (at, then) = (last.at(), first.at());
        if at.own(then.origin)[0] - at.size[0] < 0.15 * at.size[1] {
            *last = one_word(last, first);
            words.next();
        }
    }
    row.line.words.extend(words);
    let (a, b) = (row.chars.len() as f32, piece.chars.len() as f32);
    row.sure = (a * row.sure + b * piece.sure) / (a + b).max(1.0);
    row.chars = chars;
    let [x, y] = whole.centre().map(|v| v as f32);
    row.at = RotatedRect::new(PointF::from_yx(y, x), row.at.up_axis(), whole.size[0] as f32, whole.size[1] as f32);
}

/// Where along the line each character lies: the recogniser sees it at a step or two, so its ends
/// are halfway to its neighbours, and no further than about half a usual character.
fn spans(read: &[Read]) -> Vec<(f32, f32)> {
    let middle = Read::middle;
    let mut gaps: Vec<f32> = read.windows(2).map(|p| middle(&p[1]) - middle(&p[0])).collect();
    gaps.sort_by(f32::total_cmp);
    let half = gaps.get(gaps.len() / 2).map_or(0.5, |g| 0.65 * g);
    (0..read.len())
        .map(|i| {
            let own = middle(&read[i]);
            let before = i.checked_sub(1).map_or(0.0, |k| 0.5 * (middle(&read[k]) + own));
            let after = read.get(i + 1).map_or(1.0, |r| 0.5 * (middle(r) + own));
            (before.max(own - half).min(read[i].from), after.min(own + half).max(read[i].to))
        })
        .collect()
}

/// How dark each pixel of a line's picture is against its paper, 0–1, row by row.
struct Strip {
    w: usize,
    h: usize,
    ink: Vec<f32>,
}

impl Strip {
    /// Of the first `w` columns of the recogniser's `input`.
    fn of(input: NdTensorView<f32, 4>, w: usize) -> Strip {
        let h = input.size(2);
        let grey: Vec<f32> = (0..h * w).map(|i| (0..3).map(|c| input[[0, c, i / w, i % w]]).sum::<f32>() / 6.0).collect();
        let mut sorted = grey.clone();
        sorted.sort_by(f32::total_cmp);
        let paper = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
        Strip { w, h, ink: grey.iter().map(|v| (v - paper).abs()).collect() }
    }

    /// Whether each column is clear of the line's ink.
    fn clear(&self) -> Vec<bool> {
        let Some([_, top, _, bottom]) = self.ink_box(0.0, 1.0) else { return vec![true; self.w] };
        let (top, bottom) = ((top * self.h as f32) as usize, ((bottom * self.h as f32) as usize).min(self.h));
        let most = self.ink.iter().copied().fold(0.0, f32::max);
        (0..self.w).map(|x| (top..bottom).all(|y| self.ink.get(y * self.w + x).is_none_or(|v| *v < 0.25 * most))).collect()
    }

    /// The widest run of `clear` columns from the middle of one character to that of a later one:
    /// where it starts and how many there are.
    fn gap(&self, clear: &[bool], a: &Read, b: &Read) -> (usize, usize) {
        let column = |r: &Read| ((r.middle() * self.w as f32) as usize).min(self.w);
        let (mut run, mut best) = (0, (column(a), 0));
        for x in column(a)..column(b) {
            run = if clear.get(x) == Some(&true) { run + 1 } else { 0 };
            if run > best.1 {
                best = (x + 1 - run, run);
            }
        }
        best
    }

    /// `read` with the spaces the model missed: where the print leaves about as much room between
    /// two characters as at the spaces it saw.
    fn spaced(&self, read: Vec<Read>) -> Vec<Read> {
        let Some([_, top, _, bottom]) = self.ink_box(0.0, 1.0) else { return read };
        let clear = self.clear();
        let room = |a: &Read, b: &Read| self.gap(&clear, a, b).1;
        let mut seen: Vec<usize> = read.windows(3).filter(|t| t[1].char == ' ').map(|t| room(&t[0], &t[2])).collect();
        seen.sort_unstable();
        let least = seen.get(seen.len() / 2).map_or(0.3 * (bottom - top) * self.h as f32, |s| 0.75 * *s as f32);
        let close = |a: char, b: char| {
            a == ' '
                || b == ' '
                || "，。；：！？（）、".contains(a)
                || is_square(a)
                || is_square(b)
                || ",.;:!?)]}'\"，。；：！？）、".contains(b)
                || "([{".contains(a)
        };
        // Figures are all as wide, so that a 1 has much of its room beside it: two of them leave as much as a space does
        // between other characters. Shares of the line's height, which a real space beside a 1 is still above.
        let ones = |a: char, b: char| match (a, b) {
            ('1', '1') => 0.5,
            ('1', '0'..='9') | ('0'..='9', '1') => 0.4,
            _ => 0.0,
        };
        // Square characters stand evenly; a space moves the next ones on.
        let em = square_em(&read).unwrap_or(f32::INFINITY);
        let apart = |a: &Read, b: &Read| {
            if is_square(a.char) && is_square(b.char) {
                b.middle() - a.middle() > 1.1 * em && room(a, b) as f32 > 0.22 * em * self.w as f32
            } else {
                !close(a.char, b.char) && room(a, b) as f32 >= least.max(ones(a.char, b.char) * (bottom - top) * self.h as f32)
            }
        };
        let mut out: Vec<Read> = Vec::with_capacity(read.len());
        for r in read {
            if let Some(last) = out.last().copied().filter(|l| apart(l, &r)) {
                out.push(Read { char: ' ', sure: last.sure.min(r.sure), from: last.to, to: r.from.max(last.to) });
            }
            out.push(r);
        }
        out
    }

    /// The ink between `from` and `to` along the line (0–1): its left, top, right and bottom, as
    /// shares of the picture. What a clear band parts from the line's middle isn't the line's.
    fn ink_box(&self, from: f32, to: f32) -> Option<[f32; 4]> {
        let (x0, x1) = ((from * self.w as f32) as usize, ((to * self.w as f32).ceil() as usize).min(self.w));
        let at = |x: usize, y: usize| self.ink.get(y * self.w + x).copied().unwrap_or(0.0);
        let most = (0..self.h).flat_map(|y| (x0..x1).map(move |x| (x, y))).map(|(x, y)| at(x, y)).fold(0.0, f32::max);
        // Fainter than this isn't print.
        if most < 0.08 {
            return None;
        }
        let row = |y: usize| (x0..x1).any(|x| at(x, y) > 0.4 * most);
        // An accent or the dot of an i may stand this far off its letter.
        let clear = self.h / 8;
        let start = (0..self.h).filter(|y| row(*y)).min_by_key(|y| y.abs_diff(self.h / 2))?;
        let reach = |rows: &mut dyn Iterator<Item = usize>| {
            let mut last = start;
            for y in rows {
                if row(y) {
                    last = y;
                } else if y.abs_diff(last) > clear {
                    break;
                }
            }
            last
        };
        let (top, bottom) = (reach(&mut (0..start).rev()), reach(&mut (start + 1..self.h)));
        let column = |x: &usize| (top..=bottom).any(|y| at(*x, y) > 0.4 * most);
        let (left, right) = ((x0..x1).find(column)?, (x0..x1).rev().find(column)?);
        let (w, h) = (self.w as f32, self.h as f32);
        Some([left as f32 / w, top as f32 / h, (right + 1) as f32 / w, (bottom + 1) as f32 / h])
    }
}

/// Give the words of a line one size and one baseline, those most of them have, unless a word is
/// clearly of another: a box alone says little about the size of "area" or "part". Each comes with
/// its box: left, top, right, bottom.
fn align(words: &mut [(String, [f32; 4])]) {
    let extent = |text: &str| {
        let (high, low) = super::ink_extent(text);
        (high as f32, low as f32)
    };
    let size = |(text, b): &(String, [f32; 4])| {
        let (high, low) = extent(text);
        (b[3] - b[1]) / (high - low)
    };
    let middle = |mut v: Vec<f32>| {
        v.sort_by(f32::total_cmp);
        v.get(v.len() / 2).copied()
    };
    // Capitals, figures and Han characters are the surest measure.
    let sure = |w: &&(String, [f32; 4])| w.0.chars().any(|c| c.is_uppercase() || c.is_ascii_digit() || is_square(c));
    let Some(em) = middle(words.iter().filter(sure).map(size).collect()).or_else(|| middle(words.iter().map(size).collect())) else { return };
    let same = |w: &(String, [f32; 4])| (0.75..1.3).contains(&(size(w) / em));
    let Some(base) = middle(words.iter().filter(|w| same(w)).map(|(text, b)| b[3] + extent(text).1 * em).collect()) else { return };
    for word in words.iter_mut().filter(|w| same(w)) {
        let (high, low) = extent(&word.0);
        (word.1[1], word.1[3]) = (base - high * em, base - low * em);
    }
}

/// The words of a line read in `at`, split at its spaces, each with the box of its ink: upright, or with `slanted` as the line
/// lies.
fn words(read: &[Read], at: &RotatedRect, strip: &Strip, slanted: bool) -> Vec<Word> {
    let spans = spans(read);
    let (up, centre) = (at.up_axis(), at.center());
    let corner = |t: f32, v: f32| {
        let (u, v) = ((t - 0.5) * at.width(), (v - 0.5) * at.height());
        (centre.x - u * up.y - v * up.x, centre.y + u * up.x - v * up.y)
    };
    let clear = strip.clear();
    let both: Vec<(&Read, (f32, f32))> = read.iter().zip(spans).collect();
    let parts: Vec<&[(&Read, (f32, f32))]> = both.split(|(r, _)| r.char.is_whitespace()).filter(|w| !w.is_empty()).collect();
    // Two words part in the middle of the paper between them.
    let edge = |a: &[(&Read, (f32, f32))], b: &[(&Read, (f32, f32))]| {
        let ((last, (_, end)), (first, _)) = (a.last()?, b.first()?);
        let (start, columns) = strip.gap(&clear, last, first);
        Some(if columns == 0 { *end } else { (start as f32 + 0.5 * columns as f32) / strip.w as f32 })
    };
    let edges: Vec<Option<f32>> = parts.windows(2).map(|p| edge(p[0], p[1])).collect();
    let (mut boxed, sure): (Vec<_>, Vec<_>) = parts
        .iter()
        .enumerate()
        .filter_map(|(i, word)| {
            let from = i.checked_sub(1).and_then(|i| *edges.get(i)?).unwrap_or(word.first()?.1.0);
            let to = edges.get(i).copied().flatten().unwrap_or(word.last()?.1.1);
            let text: String = word.iter().map(|(r, _)| r.char).collect();
            let sure = word.iter().map(|(r, _)| r.sure).sum::<f32>() / word.len() as f32;
            Some(((text, strip.ink_box(from, to).unwrap_or([from, 0.0, to, 1.0])), sure))
        })
        .unzip();
    align(&mut boxed);
    let (own, whole) = (directions::tilted(at), [at.width(), at.height(), at.width(), at.height()]);
    let placed = |((text, [l, t, r, b]), sure): ((String, [f32; 4]), f32)| {
        if slanted {
            let mut part = [l, t, r, b].into_iter().zip(whole).map(|(share, whole)| f64::from(share * whole));
            let part = [(); 4].map(|()| part.next().unwrap_or(0.0));
            return Word::tilted(text, own.part(part), ID).with_confidence(100.0 * sure);
        }
        let corners = [corner(l, t), corner(r, t), corner(r, b), corner(l, b)];
        let least = |v: fn(&(f32, f32)) -> f32| corners.iter().map(v).fold(f32::INFINITY, f32::min);
        let most = |v: fn(&(f32, f32)) -> f32| corners.iter().map(v).fold(f32::NEG_INFINITY, f32::max);
        Word::new(text, [least(|c| c.0), least(|c| c.1), most(|c| c.0), most(|c| c.1)], ID).with_confidence(100.0 * sure)
    };
    boxed.into_iter().zip(sure).map(placed).collect()
}

/// How far two directions are apart (degrees).
fn turned(a: f32, b: f32) -> f32 {
    ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs()
}

/// `lines` in reading order: those that lie as most of the text does, then the others, those of each direction by themselves,
/// and last what a watermark says again and again.
fn arranged(lines: Vec<ReadLine>) -> Vec<Line> {
    /// Lines within this lie the same way (degrees).
    const ALIKE: f32 = 10.0;
    let falls = |l: &Line| l.words.first().and_then(|w| w.tilt).map_or(0.0, |at| at.along[1].atan2(at.along[0]).to_degrees() as f32);
    let (copies, lines): (Vec<_>, Vec<_>) = lines.into_iter().partition(|l| l.copy);
    if !copies.is_empty() {
        let once = copies.into_iter().map(|l| ReadLine { copy: false, ..l }).collect();
        return arranged(lines).into_iter().chain(arranged(once)).collect();
    }
    // Each direction and how many characters lie so.
    let mut ways: Vec<(f32, usize)> = Vec::new();
    for line in &lines {
        let (own, letters) = (falls(&line.line), line.letters());
        match ways.iter_mut().find(|(way, _)| turned(own, *way) < ALIKE) {
            Some((_, count)) => *count += letters,
            None => ways.push((own, letters)),
        }
    }
    ways.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    let mut rest: Vec<Line> = lines.into_iter().map(|l| l.line).collect();
    let mut out = Vec::with_capacity(rest.len());
    for (way, _) in ways {
        let (own, others) = rest.into_iter().partition(|l| turned(falls(l), way) < ALIKE);
        out.extend(in_order(own, way));
        rest = others;
    }
    out.extend(rest);
    out
}

/// `lines`, which fall by about `falls` degrees, in reading order: pieces of one row left to right, rows down each column,
/// columns left to right.
fn in_order(lines: Vec<Line>, falls: f32) -> Vec<Line> {
    let (sin, cos) = f64::from(falls).to_radians().sin_cos();
    let page = Tilted { along: [cos, sin], down: [-sin, cos], ..Tilted::default() };
    let boxed = |l: Line| {
        let rect = |w: &Word| match w.tilt {
            None if falls == 0.0 => w.rect,
            _ => {
                let own = w.at().corners().map(|p| page.own(p).map(|v| v as f32));
                own.iter().fold([f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY], |b, [x, y]| {
                    [b[0].min(*x), b[1].min(*y), b[2].max(*x), b[3].max(*y)]
                })
            }
        };
        let join = |a: [f32; 4], w: &Word| {
            let r = rect(w);
            [a[0].min(r[0]), a[1].min(r[1]), a[2].max(r[2]), a[3].max(r[3])]
        };
        let b = l.words.iter().fold([f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY], join);
        (b, l)
    };
    let mut out = Vec::with_capacity(lines.len());
    cut(lines.into_iter().map(boxed).collect(), 0, &mut out);
    out
}

type Boxed = ([f32; 4], Line);

/// The most cuts one part of a page may lie under.
const CUTS: usize = 64;

/// Read `lines` column by column where a gutter runs down all of them; where it doesn't, as under
/// a title across the page, cut them at the clearest band across and try each part. What has no
/// columns is read row by row.
fn cut(mut lines: Vec<Boxed>, depth: usize, out: &mut Vec<Line>) {
    let mut heights: Vec<f32> = lines.iter().map(|(b, _)| b[3] - b[1]).collect();
    heights.sort_by(f32::total_cmp);
    let height = heights.get(heights.len() / 2).copied().unwrap_or(0.0);
    let rows = rows(&mut lines);
    if depth == CUTS || rows.iter().all(|r| r.len() == 1) {
        out.extend(rows.into_iter().flatten().map(|(_, l)| l));
        return;
    }
    let mut lines: Vec<Boxed> = rows.into_iter().flatten().collect();
    for (axis, least) in [(0, 0.8 * height), (1, 0.0)] {
        let Some(at) = widest_gap(&mut lines, axis, least) else { continue };
        let after = lines.split_off(at);
        // A gutter beside a single line is only a wide gap in a row.
        if axis == 1 || (lines.len() > 1 && after.len() > 1) {
            cut(lines, depth + 1, out);
            cut(after, depth + 1, out);
            return;
        }
        lines.extend(after);
    }
    out.extend(self::rows(&mut lines).into_iter().flatten().map(|(_, l)| l));
}

/// Sort `lines` along `axis` and find the widest clear band, more than `least`, that no line
/// reaches into: the index of the first line past it.
fn widest_gap(lines: &mut [Boxed], axis: usize, least: f32) -> Option<usize> {
    lines.sort_by(|a, b| a.0[axis].total_cmp(&b.0[axis]));
    let (mut end, mut best) = (f32::INFINITY, None);
    for (i, (b, _)) in lines.iter().enumerate() {
        let gap = b[axis] - end;
        if gap > best.map_or(least, |(widest, _)| widest) {
            best = Some((gap, i));
        }
        end = if i == 0 { b[axis + 2] } else { end.max(b[axis + 2]) };
    }
    best.map(|(_, i)| i)
}

/// The rows of `lines` from the top, the pieces of each from left to right.
fn rows(lines: &mut Vec<Boxed>) -> Vec<Vec<Boxed>> {
    lines.sort_by(|a, b| (a.0[1] + a.0[3]).total_cmp(&(b.0[1] + b.0[3])));
    let mut rows: Vec<Vec<Boxed>> = Vec::new();
    for l in lines.drain(..) {
        let middle = 0.5 * (l.0[1] + l.0[3]);
        match rows.last_mut() {
            Some(row) if row.first().is_some_and(|(b, _)| middle < 0.5 * (b[1] + b[3]) + 0.4 * (b[3] - b[1])) => row.push(l),
            _ => rows.push(vec![l]),
        }
    }
    rows.iter_mut().for_each(|r| r.sort_by(|a, b| a.0[0].total_cmp(&b.0[0])));
    rows
}

impl Recognizer for PpOcr {
    fn id(&self) -> &'static str {
        ID
    }

    fn available(&self) -> bool {
        true
    }

    fn languages(&self) -> Vec<(String, String)> {
        LANGUAGES.iter().map(|(c, n)| ((*c).to_string(), (*n).to_string())).collect()
    }

    fn recognize(&self, image: &OcrImage, _options: &RecognizeOptions) -> Result<Vec<Line>, OcrError> {
        PpOcr::recognize(self, image)
    }

    fn char_boxes(&self, image: &OcrImage, line: [f32; 4]) -> Option<Vec<(char, [f32; 4])>> {
        PpOcr::char_boxes(self, image, line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_page::Page;

    fn read(text: &str, places: &[f32]) -> Vec<Read> {
        text.chars().zip(places).map(|(char, x)| Read { char, sure: 1.0, from: x - 0.01, to: x + 0.01 }).collect()
    }

    /// The outline of a long line is nearly straight: its box keeps the line's height.
    #[test]
    fn the_box_of_a_ragged_line_is_as_high_as_the_line() {
        let top = (0..600).map(|x| PointF::from_yx(100.0 + (x % 7 == 0) as u8 as f32, x as f32));
        let bottom = (0..600).rev().map(|x| PointF::from_yx(116.0 - (x % 11 == 0) as u8 as f32, x as f32));
        let points: Vec<PointF> = top.chain(bottom).collect();
        let rect = least_rect(&points).unwrap();
        let (long, short) = (rect.width().max(rect.height()), rect.width().min(rect.height()));
        assert!(short > 14.0 && short < 18.0 && long > 590.0, "{long} x {short}");
        assert!(upright(&rect).width() > upright(&rect).height());
    }

    #[test]
    fn a_row_parted_at_a_space_is_one_line_and_columns_are_not() {
        let piece = |l: f32, t: f32, r: f32| upright(&RotatedRect::from_rect(rten_imageproc::RectF::from_tlbr(t, l, t + 40.0, r)));
        let rows = whole_rows(vec![piece(160.0, 101.0, 240.0), piece(0.0, 100.0, 150.0), piece(0.0, 150.0, 240.0), piece(300.0, 100.0, 500.0)]);
        assert_eq!(rows.len(), 3, "{rows:?}");
        assert!(rows.iter().any(|r| (r.width() - 240.0).abs() < 2.0 && (r.center().y - 120.5).abs() < 1.0), "{rows:?}");
    }

    #[test]
    fn a_comma_with_a_square_to_itself_is_full_width() {
        let text = |places: &[f32]| {
            let mut r = read("中文,中文", places);
            widen_marks(&mut r);
            r.iter().map(|r| r.char).collect::<String>()
        };
        assert_eq!(text(&[0.1, 0.2, 0.28, 0.4, 0.5]), "中文，中文");
        assert_eq!(text(&[0.1, 0.2, 0.265, 0.33, 0.43]), "中文,中文");
    }

    #[test]
    fn a_space_between_square_characters_is_put_back() {
        // Nine columns of ink about each character's middle.
        let inked = |x: usize| [10, 20, 33, 43, 56, 66].iter().any(|m| x.abs_diff(*m) < 5);
        let strip = Strip { w: 100, h: 20, ink: (0..2000).map(|i| ((4..16).contains(&(i / 100)) && inked(i % 100)) as u8 as f32).collect() };
        let spaced = strip.spaced(read("证明张三同学", &[0.1, 0.2, 0.33, 0.43, 0.56, 0.66]));
        assert_eq!(spaced.iter().map(|r| r.char).collect::<String>(), "证明 张三 同学");
    }

    /// "part" is lower than a capital and "area" lower still, in the same type.
    #[test]
    fn the_words_of_a_line_share_its_size_and_baseline() {
        let word = |t: &str, top: f32, bottom: f32| (t.to_string(), [0.0, top, 1.0, bottom]);
        let mut words =
            [word("Zhang", 10.0, 39.0), word("part", 14.0, 39.0), word("2025", 10.0, 32.0), word("area", 17.0, 32.4), word("TITLE", 0.0, 50.0)];
        align(&mut words);
        let size = |w: &(String, [f32; 4])| {
            let (high, low) = crate::ink_extent(&w.0);
            (w.1[3] - w.1[1]) / (high - low) as f32
        };
        assert!(words[1..4].iter().all(|w| (size(w) - size(&words[0])).abs() < 0.01), "{words:?}");
        assert!((words[2].1[3] - words[3].1[3]).abs() < 0.01, "{words:?}");
        assert!(size(&words[4]) > 1.5 * size(&words[0]), "a larger word keeps its size");
    }

    /// Four letters, the model missing the wider gap between the second and the third.
    #[test]
    fn a_missed_space_is_put_back() {
        let (w, h) = (100, 20);
        let letter = |x: usize| [10..18, 20..28, 40..48, 50..58].iter().any(|r| r.contains(&x));
        let ink = (0..w * h).map(|i| if letter(i % w) && (4..16).contains(&(i / w)) { 1.0 } else { 0.0 }).collect();
        let strip = Strip { w, h, ink };
        let spaced = strip.spaced(read("abcd", &[0.14, 0.24, 0.44, 0.54]));
        assert_eq!(spaced.iter().map(|r| r.char).collect::<String>(), "ab cd");
    }

    /// Two characters 20 high, `apart` of their height from one another.
    fn two_apart(text: &str, apart: f32) -> String {
        let (w, h) = (100, 40);
        let gap = (20.0 * apart) as usize;
        let ink = |i: usize| (20..26).contains(&(i % w)) || (26 + gap..32 + gap).contains(&(i % w));
        let ink = (0..w * h).map(|i| if ink(i) && (10..30).contains(&(i / w)) { 1.0 } else { 0.0 }).collect();
        let strip = Strip { w, h, ink };
        strip.spaced(read(text, &[0.23, 0.29 + gap as f32 / 100.0])).iter().map(|r| r.char).collect()
    }

    /// "C-11" and "16113.50": the room between two ones is the ones' own, as wide as a space between letters.
    #[test]
    fn two_ones_side_by_side_are_one_number() {
        assert_eq!([two_apart("11", 0.35), two_apart("11", 0.45), two_apart("14", 0.35)], ["11", "11", "14"]);
        assert_eq!([two_apart("ab", 0.35), two_apart("23", 0.35)], ["a b", "2 3"], "others stand closer");
        assert_eq!([two_apart("11", 0.7), two_apart("41", 0.55)], ["1 1", "4 1"], "a space is wider");
    }

    #[test]
    fn columns_are_read_one_after_the_other() {
        let line = |text: &str, x: f32, y: f32| Line { words: vec![Word::new(text, [x, y, x + 100.0, y + 10.0], ID)] };
        let page = vec![line("d", 150.0, 40.0), line("c", 150.0, 22.0), line("title", 80.0, 0.0), line("b", 0.0, 41.0), line("a", 0.0, 21.0)];
        assert_eq!(in_order(page, 0.0).iter().map(Line::text).collect::<Vec<_>>(), ["title", "a", "b", "c", "d"]);
    }

    /// Every line of a page is found and read, each word boxed by its ink.
    #[test]
    fn reads_rendered_text() {
        let ocr = PpOcr::find().unwrap();
        let at = [(40, 40), (40, 160), (40, 280)];
        let (w, h, dot) = (400, 360, 4);
        let image = OcrImage::new(w, h, crate::tests::test_image::hello_on(w, h, dot, &at)).unwrap();
        let lines = ocr.recognize(&image).unwrap();
        assert_eq!(lines.iter().map(Line::text).collect::<Vec<_>>(), ["HELLO WORLD"; 3]);
        for (line, (x, y)) in lines.iter().zip(at) {
            let [l, t, _, b] = line.words[0].rect;
            let near = |a: f32, b: u32| (a - b as f32).abs() < dot as f32;
            assert!(near(l, x) && near(t, y) && near(b, y + 7 * dot), "{:?}", line.words[0]);
            assert!(line.words.iter().all(|w| w.confidence.is_some_and(|c| c > 50.0)), "{line:?}");
        }
    }

    /// A large page with small print: "HELLO WORLD" 14 pixels tall on an A4 page at 300 dpi. Each is
    /// found where it is, once.
    #[test]
    fn finds_small_print_on_a_large_page() {
        let ocr = PpOcr::find().unwrap();
        let (w, h, dot) = (2480u32, 3508u32, 2u32);
        let at = [(300, 400), (1170, 1000), (300, 1748), (1100, 2500)];
        let image = OcrImage::new(w, h, crate::tests::test_image::hello_on(w, h, dot, &at)).unwrap();
        let lines = ocr.recognize(&image).unwrap();
        assert_eq!(lines.iter().map(Line::text).collect::<Vec<_>>(), ["HELLO WORLD"; 4]);
        for (line, (x, y)) in lines.iter().zip(at) {
            let [l, t, ..] = line.words[0].rect;
            assert!((l - x as f32).abs() < 4.0 * dot as f32 && (t - y as f32).abs() < 4.0 * dot as f32, "{line:?}");
        }
    }

    fn lying(line: &Line) -> (String, i32) {
        let along = line.words[0].at().along;
        (line.text(), along[1].atan2(along[0]).to_degrees().round() as i32)
    }

    /// Each line says which way it lies, those that lie as most do first.
    #[test]
    fn lines_in_every_direction_are_read_along_them() {
        const INK: [u8; 3] = [24, 24, 28];
        let mut page = Page::new(1300, 1000);
        page.set("Most of the text is level", [330.0, 100.0], 0.0, 42.0, INK, 1.0);
        page.set("and stands above the rest", [330.0, 170.0], 0.0, 42.0, INK, 1.0);
        page.set("Falling by fifteen degrees", [300.0, 260.0], 15.0, 42.0, INK, 1.0);
        page.set("Rising by thirty five", [200.0, 860.0], -35.0, 42.0, INK, 1.0);
        page.set("Down the right side", [1200.0, 180.0], 90.0, 42.0, INK, 1.0);
        page.set("Up the left side", [110.0, 800.0], -90.0, 42.0, INK, 1.0);
        page.set("Turned upside down", [1000.0, 900.0], 180.0, 42.0, INK, 1.0);
        let lines = PpOcr::find().unwrap().recognize(&page.image()).unwrap();
        let mut lying: Vec<(String, i32)> = lines.iter().map(lying).collect();
        assert_eq!(lying[..2], [("Most of the text is level".into(), 0), ("and stands above the rest".into(), 0)], "{lying:?}");
        lying.sort_by_key(|(_, falls)| *falls);
        let falls: Vec<i32> = lying.iter().map(|(_, falls)| *falls).collect();
        assert!(
            falls.iter().zip([-90, -35, 0, 0, 15, 90, 180]).all(|(own, wanted)| (own.rem_euclid(360) - i32::rem_euclid(wanted, 360)).abs() <= 1),
            "{lying:?}"
        );
        for (text, falls) in
            [("Falling by fifteen degrees", 15), ("Rising by thirty five", -35), ("Down the right side", 90), ("Up the left side", -90)]
        {
            assert!(lying.iter().any(|(own, way)| own == text && (way - falls).abs() <= 1), "{text}: {lying:?}");
        }
        assert!(lying.iter().any(|(own, way)| own == "Turned upside down" && way.abs() == 180), "{lying:?}");
    }

    /// A page scanned on its side or upside down is read in the order it has when it is held upright, and also what is too short to
    /// tell by itself how it lies.
    #[test]
    fn a_page_that_lies_on_its_side_is_read_as_it_is_held() {
        let rows = ["The first line of the page", "is followed by a second", "68", "and by a third one here"];
        let ocr = PpOcr::find().unwrap();
        for (degrees, start, down) in
            [(90.0, [900.0, 80.0], [-90.0, 0.0]), (-90.0, [100.0, 920.0], [90.0, 0.0]), (180.0, [920.0, 900.0], [0.0, -90.0])]
        {
            let mut page = Page::new(1000, 1000);
            for (i, row) in rows.iter().enumerate() {
                page.set(row, [start[0] + down[0] * i as f64, start[1] + down[1] * i as f64], degrees, 44.0, [24, 24, 28], 1.0);
            }
            let lines = ocr.recognize(&page.image()).unwrap();
            assert_eq!(lines.iter().map(Line::text).collect::<Vec<_>>(), rows, "{degrees}");
            assert!(
                lines.iter().map(lying).all(|(_, way)| (way - degrees as i32).rem_euclid(360).min((degrees as i32 - way).rem_euclid(360)) <= 1),
                "{lines:?}"
            );
        }
    }

    #[test]
    fn the_recognizer_names_its_words() {
        let rec: &dyn Recognizer = &PpOcr::find().unwrap();
        assert_eq!(rec.id(), "ppocr");
        for language in ["en", "zh", "ja"] {
            assert!(rec.languages().iter().any(|(code, _)| code == language), "{language}");
        }
        let (w, h, px) = crate::tests::test_image::hello();
        let lines = rec.recognize(&OcrImage::new(w, h, px).unwrap(), &RecognizeOptions::default()).unwrap();
        let words: Vec<&Word> = lines.iter().flat_map(|l| &l.words).collect();
        assert!(!words.is_empty() && words.iter().all(|w| w.source == "ppocr"), "{words:?}");
    }

    /// Opening a picture for editing reads its text first, and no word may come of a picture without any.
    #[test]
    fn a_picture_without_text_has_no_words() {
        let ocr = PpOcr::find().unwrap();
        let read = |w: u32, h: u32, colour: &dyn Fn(u32, u32) -> [u8; 3]| {
            let px = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).flat_map(|(x, y)| [&colour(x, y)[..], &[255]].concat()).collect();
            ocr.recognize(&OcrImage::new(w, h, px).unwrap()).unwrap()
        };
        assert_eq!(read(333, 167, &|_, _| [200, 40, 40]), [], "one colour");
        assert_eq!(read(600, 800, &|_, _| [255; 3]), [], "blank paper");
        assert_eq!(read(600, 400, &|x, y| [(x / 3) as u8, (y / 2) as u8, 120]), [], "a gradient");
    }

    /// An interrupted update leaves some of the files. A folder like that is no installation, and the
    /// next one that is whole is used.
    #[test]
    fn an_incomplete_folder_of_models_is_passed_over() {
        let (part, whole) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        for (file, _) in FILES {
            std::fs::write(whole.path().join(file), b"model").unwrap();
        }
        for (missing, _) in FILES {
            let _ = std::fs::remove_file(part.path().join(missing));
            for (file, _) in FILES.iter().filter(|(f, _)| *f != missing) {
                std::fs::write(part.path().join(file), b"model").unwrap();
            }
            assert_eq!(complete([part.path().to_path_buf()]), None, "without {missing}");
            assert_eq!(complete([part.path().to_path_buf(), whole.path().to_path_buf()]).as_deref(), Some(whole.path()), "without {missing}");
        }
    }

    /// Files that aren't the models (an error page saved in their place, a cut-off download) are an
    /// error that names the file. rten's parser can spin forever on such bytes, so it never sees them.
    #[test]
    fn models_from_bad_bytes_are_an_error() {
        for bytes in [&b""[..], b"<!doctype html>", b"RTEN", &[0xff; 64]] {
            let dir = tempfile::tempdir().unwrap();
            for (file, _) in FILES {
                std::fs::write(dir.path().join(file), bytes).unwrap();
            }
            let Err(OcrError::Load(file, why)) = PpOcr::load(dir.path()) else { panic!("{bytes:?} loaded") };
            assert!(file.contains("ppocrv6-small") && why.contains("SHA-256"), "{file}: {why}");
        }
    }
}
