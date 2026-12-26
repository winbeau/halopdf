//! `cargo xtask scan-quality`: how much an edited scan looks as if the new words had been printed on it.
//!
//! Each sample is a line printed in a real typeface and made to look scanned. It is read by text
//! recognition and one word is changed, as a user does it. The result is compared with the same page
//! printed with the new word: the error is how far apart the two are where the word is, as a share of
//! how far the page was from it before the change. 0 is the same page, 1 as wrong as not changing it.
//!
//! Matching a typeface and copying letters go by pixels, so run this before and after a change to the
//! renderer, to image decoding or scaling, or to `crates/engine/src/scan_text`. The numbers it holds
//! the results against are in [`SAMPLES`] and [`PAIRS`], and in docs/scan-editing.md.
//!
//! The samples of [`SAMPLES`] are set in fonts macOS comes with, because they are about text whose
//! typeface is installed. Those of [`PAIRS`] use fonts a Mac doesn't have; ATTRIBUTION.toml
//! names them, and they are only used here. They have to be on the machine already (`target/scan-fonts`,
//! or the folder `--fonts` names): nothing is downloaded unless `--fetch` asks for it.

mod closely;
mod print;
mod samples;
mod sheet;
mod typed;
mod watermark;

use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result, anyhow, bail};
use halopdf_engine::ocr::OcrSettings;
use halopdf_engine::scan_text::ScanText;
use halopdf_engine::{DocId, Edit, ImageResolution, Session};
use halopdf_render::{PageRenderer, RenderRequest};

use print::{Edges, Line, Page, Scan, Screen, Type};

const USAGE: &str = "Usage: cargo xtask scan-quality [common] [rare] [colour] [screen] [chinese] [askew] [borrowed] [watermark] [--only <part of a watermark sample's name>] [--one-by-one] [--file <a scan to look at> [--change]] [--out <folder for the pictures>] [--fonts <folder with the sample fonts>] [--fetch]";

/// How much worse than recorded a sample may come out.
const SLACK: f64 = 0.02;

/// A typeface: a file and the face in it, its weight when the file has many, pixels to the em and
/// how much heavier than the face it is printed (eighths of a pixel on every side).
struct Face(&'static str, u32, Option<f32>, f64, u8);

/// The words of a sample: the line, and the word changed for another.
type Words = (&'static str, &'static str, &'static str);

const CONTEST: Words = ("The 2025 Autumn Contest", "2025", "2026");

#[derive(Clone, Copy)]
enum Look {
    /// Scanned: its ink and blur.
    Scan([u8; 3], f64),
    /// The same, its ink fainter towards the right.
    Fading(f64),
    /// Scanned lying askew, by so many degrees clockwise; its blur.
    Askew(f64, f64),
    /// A picture of a screen.
    Screen(Screen),
}

struct Sample {
    group: &'static str,
    name: &'static str,
    face: Face,
    words: Words,
    /// Pixels to the inch.
    ppi: f64,
    look: Look,
    /// The error recorded on 2026-12-22.
    known: f64,
}

const BLACK: [u8; 3] = [16, 18, 24];
const TIMES: &str = "Supplemental/Times New Roman.ttf";
const TIMES_BOLD: &str = "Supplemental/Times New Roman Bold.ttf";
const GEORGIA: &str = "Supplemental/Georgia.ttf";
const ARIAL: &str = "Supplemental/Arial.ttf";
const STIX: &str = "Supplemental/STIXTwoText.ttf";
const SONGTI: &str = "Supplemental/Songti.ttc";

const fn scan(group: &'static str, name: &'static str, face: Face, ppi: f64, blur: f64, known: f64) -> Sample {
    Sample { group, name, face, words: CONTEST, ppi, look: Look::Scan(BLACK, blur), known }
}

const fn screen(name: &'static str, face: Face, ppi: f64, (edges, gamma, grown, quality): (Edges, f64, Option<f64>, u8), known: f64) -> Sample {
    Sample { group: "screen", name, face, words: CONTEST, ppi, look: Look::Screen(Screen { edges, gamma, grown, quality }), known }
}

const fn chinese(name: &'static str, face: Face, words: Words, ppi: f64, blur: f64, known: f64) -> Sample {
    Sample { group: "chinese", name, face, words, ppi, look: Look::Scan(BLACK, blur), known }
}

const fn askew(name: &'static str, face: Face, words: Words, degrees: f64, known: f64) -> Sample {
    Sample { group: "askew", name, face, words, ppi: 130.0, look: Look::Askew(degrees, 0.8), known }
}

/// Lines whose typeface is installed.
const SAMPLES: &[Sample] = &[
    scan("common", "STIX 560", Face(STIX, 0, Some(560.0), 30.0, 0), 93.0, 0.6, 0.171),
    scan("common", "STIX 470", Face(STIX, 0, Some(470.0), 42.0, 0), 150.0, 1.0, 0.125),
    scan("common", "Times, heavier", Face(TIMES, 0, None, 34.0, 2), 120.0, 0.8, 0.063),
    scan("common", "Georgia, heavier", Face(GEORGIA, 0, None, 30.0, 3), 93.0, 0.7, 0.076),
    scan("common", "Arial, heavier", Face(ARIAL, 0, None, 30.0, 2), 110.0, 0.7, 0.112),
    scan("common", "Charter", Face("Supplemental/Charter.ttc", 0, None, 36.0, 1), 130.0, 0.8, 0.054),
    scan("rare", "Iowan Old Style", Face("Supplemental/Iowan Old Style.ttc", 0, None, 32.0, 0), 93.0, 0.7, 0.094),
    scan("rare", "Athelas", Face("Supplemental/Athelas.ttc", 0, None, 36.0, 1), 130.0, 0.9, 0.102),
    scan("rare", "Marion", Face("Supplemental/Marion.ttc", 0, None, 34.0, 0), 110.0, 0.8, 0.087),
    scan("rare", "Seravek", Face("Supplemental/Seravek.ttc", 0, None, 32.0, 0), 100.0, 0.7, 0.094),
    Sample { look: Look::Scan([24, 60, 120], 0.7), ..scan("colour", "blue", Face(TIMES_BOLD, 0, None, 34.0, 0), 100.0, 0.7, 0.107) },
    Sample { look: Look::Scan([170, 30, 40], 0.7), ..scan("colour", "red", Face(ARIAL, 0, None, 32.0, 1), 93.0, 0.7, 0.223) },
    Sample { look: Look::Fading(0.8), ..scan("colour", "fading", Face(GEORGIA, 0, None, 34.0, 0), 110.0, 0.8, 0.083) },
    Sample { look: Look::Scan([95, 95, 100], 0.9), ..scan("colour", "grey", Face(TIMES, 0, None, 30.0, 0), 93.0, 0.9, 0.087) },
    screen("smooth", Face(TIMES, 0, None, 32.0, 0), 96.0, (Edges::Smooth, 1.0, None, 95), 0.075),
    screen("sharp", Face(GEORGIA, 0, None, 30.0, 0), 96.0, (Edges::Sharp, 1.25, None, 95), 0.105),
    screen("compressed", Face(ARIAL, 0, None, 28.0, 0), 96.0, (Edges::Smooth, 1.1, None, 85), 0.251),
    screen("enlarged", Face(TIMES, 0, None, 24.0, 0), 144.0, (Edges::Smooth, 1.1, Some(1.6), 92), 0.148),
    screen("bold", Face(TIMES_BOLD, 0, None, 30.0, 0), 96.0, (Edges::Smooth, 1.2, None, 95), 0.070),
    screen("large", Face(STIX, 0, Some(400.0), 40.0, 0), 96.0, (Edges::Smooth, 1.2, None, 95), 0.086),
    screen("scanner, colours apart", Face(GEORGIA, 0, None, 32.0, 0), 110.0, (Edges::Shifted, 1.0, None, 90), 0.139),
    chinese("digits", Face(SONGTI, 6, None, 32.0, 0), ("竞赛日期：2025年10月18日", "2025", "2026"), 130.0, 0.7, 0.077),
    chinese("Hei", Face("STHeiti Medium.ttc", 0, None, 34.0, 0), ("程序设计竞赛参赛证书", "参赛", "获奖"), 130.0, 0.8, 0.042),
    chinese("name", Face(SONGTI, 1, None, 34.0, 0), ("兹证明张三同学成绩优秀", "张三", "李明"), 150.0, 0.8, 0.041),
    chinese("small", Face(SONGTI, 6, None, 22.0, 1), ("地址：北京市海淀区中关村", "海淀", "朝阳"), 96.0, 0.6, 0.076),
    chinese("bold", Face(SONGTI, 1, None, 36.0, 0), ("全国大学生竞赛一等奖", "一等", "二等"), 150.0, 0.9, 0.042),
    askew("English, 2 degrees", Face(TIMES, 0, None, 34.0, 1), CONTEST, 2.0, 0.071),
    askew("English, 4 degrees", Face(TIMES, 0, None, 34.0, 1), CONTEST, -4.0, 0.083),
    askew("Chinese, 2 degrees", Face(SONGTI, 6, None, 34.0, 1), CERTIFICATE, -2.0, 0.149),
    askew("Chinese, 4 degrees", Face(SONGTI, 6, None, 34.0, 1), CERTIFICATE, 4.0, 0.070),
];

/// Typefaces that aren't installed.
const LORA: Face = Face("Lora[wght].ttf", 0, Some(400.0), 34.0, 0);
const LORA_600: Face = Face("Lora[wght].ttf", 0, Some(600.0), 34.0, 0);
const CRIMSON: Face = Face("CrimsonText-Regular.ttf", 0, None, 38.0, 0);
const LATO: Face = Face("Lato-Regular.ttf", 0, None, 34.0, 0);
const SOURCE_SANS: Face = Face("SourceSans3[wght].ttf", 0, None, 32.0, 0);
const CORMORANT: Face = Face("CormorantGaramond[wght].ttf", 0, Some(500.0), 40.0, 0);
const XIAOWEI: Face = Face("ZCOOLXiaoWei-Regular.ttf", 0, None, 34.0, 0);
const NOTO_SERIF: Face = Face("NotoSerifSC[wght].ttf", 0, Some(500.0), 34.0, 0);
const NOTO_SERIF_700: Face = Face("NotoSerifSC[wght].ttf", 0, Some(700.0), 34.0, 0);

/// A page of two lines: the type of the line that is changed, that of the line above, which has the
/// letters the change needs, and the errors recorded with the letters' widths measured but none
/// borrowed, and with letters borrowed. No errors: the line above is in a type that only looks alike,
/// and not one pixel may change because of it.
struct Pair(&'static str, Face, Face, Option<[f64; 2]>);

const PAIRS: &[Pair] = &[
    Pair("Noto Serif SC", NOTO_SERIF, NOTO_SERIF, Some([0.406, 0.066])),
    Pair("ZCOOL XiaoWei", XIAOWEI, XIAOWEI, Some([0.647, 0.223])),
    Pair("Crimson", CRIMSON, CRIMSON, Some([0.595, 0.289])),
    Pair("Lato", LATO, LATO, Some([1.126, 0.336])),
    Pair("Source Sans", SOURCE_SANS, SOURCE_SANS, Some([0.403, 0.470])),
    Pair("Cormorant", CORMORANT, CORMORANT, Some([0.648, 0.506])),
    Pair("Lora", LORA, LORA, Some([0.870, 0.859])),
    Pair("Lora under Crimson", LORA, CRIMSON, None),
    Pair("Lora under its 600", LORA, LORA_600, None),
    Pair("Crimson under Times", CRIMSON, Face(TIMES, 0, None, 34.0, 0), None),
    Pair("Lato under Source Sans", LATO, SOURCE_SANS, None),
    Pair("Lato under Arial", LATO, Face(ARIAL, 0, None, 34.0, 0), None),
    Pair("XiaoWei under Noto Serif", XIAOWEI, NOTO_SERIF, None),
    Pair("Noto Serif under its 700", NOTO_SERIF, NOTO_SERIF_700, None),
    Pair("Source Sans under Lato", SOURCE_SANS, LATO, None),
    Pair("Cormorant under Lora", CORMORANT, LORA, None),
];
const LENDING: [&str; 2] = ["Awarded on 16 June in Austin", "全国程序设计大赛获奖名单"];
const CERTIFICATE: Words = ("程序设计竞赛参赛证书", "参赛", "获奖");

/// Whether a font comes with macOS.
fn is_system(file: &str) -> bool {
    file.starts_with("Supplemental/") || file == "STHeiti Medium.ttc"
}

/// The fonts read so far.
struct Fonts {
    samples: PathBuf,
    read: HashMap<&'static str, Arc<Vec<u8>>>,
}

impl Fonts {
    fn set(&mut self, Face(file, index, weight, size, heavier): &Face) -> Result<Type> {
        let dir = if is_system(file) { Path::new("/System/Library/Fonts") } else { &self.samples };
        let font = match self.read.get(file) {
            Some(font) => font.clone(),
            None => {
                let path = dir.join(file);
                let font = Arc::new(
                    std::fs::read(&path).with_context(|| format!("{}: the samples need this font (macOS has the system ones)", path.display()))?,
                );
                self.read.insert(file, font.clone());
                font
            }
        };
        Ok(Type { font, index: *index, weight: *weight, size: *size, spread: f64::from(*heavier) / 8.0 })
    }
}

/// `page` as a PDF of one picture.
fn pdf(page: &Page, ppi: f64) -> Result<Arc<Vec<u8>>> {
    Ok(Session::new().create_from_images_with_resolution(&[("scan.png".into(), page.png()?)], ImageResolution::Dpi(ppi))?)
}

fn open(bytes: &Arc<Vec<u8>>) -> Result<(Session, DocId)> {
    let mut session = Session::new();
    let id = session.open("scan.pdf", None, bytes.clone(), None).map_err(|e| anyhow!("{e}"))?;
    Ok((session, id))
}

/// The page as it is shown, pixel for pixel of the scan.
fn shown(bytes: &Arc<Vec<u8>>, ppi: f64) -> Result<Page> {
    let mut renderer = PageRenderer::new(bytes.clone(), Default::default());
    let out = renderer.render(RenderRequest { page: 0, scale: (ppi / 72.0) as f32, ..Default::default() });
    if let Some(why) = out.error {
        bail!("drawing a sample: {why}");
    }
    let px = out.rgba.as_chunks::<4>().0.iter().map(|p| [p[0], p[1], p[2]]).collect();
    Ok(Page { w: out.width as usize, h: out.height as usize, px })
}

/// A sample read by text recognition, and where the word to change is.
struct Recognized {
    bytes: Arc<Vec<u8>>,
    block: usize,
    /// The paragraph, and the same with the word changed.
    text: String,
    draft: String,
}

fn recognize(bytes: &Arc<Vec<u8>>, (_, old, new): Words) -> Result<Recognized> {
    let (mut session, id) = open(bytes)?;
    session.recognize_text(id, &[], OcrSettings::default()).map_err(|e| anyhow!(e))?;
    let bytes = session.save_bytes(id)?;
    let blocks = session.get(id).context("the sample")?.text_blocks(0);
    let found = blocks.iter().enumerate().find(|(_, b)| b.editor_text.contains(old));
    let (block, text) = found.with_context(|| format!("no {old} was read, but {:?}", blocks.iter().map(|b| &b.text).collect::<Vec<_>>()))?;
    Ok(Recognized { bytes, block, text: text.editor_text.clone(), draft: text.editor_text.replace(old, new) })
}

/// The paragraph that says `line`, word for word. An error when none does.
fn says(session: &Session, id: DocId, line: &str) -> Result<usize> {
    let blocks = session.get(id).context("the sample")?.text_blocks(0);
    let found = blocks.iter().position(|b| b.invisible && b.text == line);
    found.with_context(|| format!("the page should say {line:?}, but says {:?}", blocks.iter().map(|b| &b.text).collect::<Vec<_>>()))
}

/// Change the word as a user does, and give the page and how long it took from opening to saving.
/// Then open the saved file, change the word back and undo that, which has to work as well.
fn edited(read: &Recognized, ppi: f64) -> Result<(Page, f64)> {
    let start = Instant::now();
    let (mut session, id) = open(&read.bytes)?;
    session.apply(id, Edit::EditTextBlock { page: 0, block: read.block, text: read.draft.clone(), style: Default::default() })?;
    let bytes = session.save_bytes(id)?;
    let took = start.elapsed().as_secs_f64();
    if session.get(id).context("the sample")?.text_blocks(0).iter().any(|b| !b.invisible) {
        bail!("the change was written as plain text over the scan");
    }
    let page = shown(&bytes, ppi)?;
    let (mut session, id) = open(&bytes)?;
    let block = says(&session, id, &read.draft)?;
    session.apply(id, Edit::EditTextBlock { page: 0, block, text: read.text.clone(), style: Default::default() })?;
    says(&session, id, &read.text)?;
    session.undo(id)?;
    says(&session, id, &read.draft)?;
    if shown(&session.save_bytes(id)?, ppi)? != page {
        bail!("undoing a second change doesn't give the first one's page");
    }
    Ok((page, took))
}

/// The page with the letters of the line alone, and with those of the rest of the page.
fn alone_and_lent(read: &Recognized, ppi: f64) -> Result<[Page; 2]> {
    let (session, id) = open(&read.bytes)?;
    let mut alone: Option<Arc<ScanText>> = None;
    let job = session.get(id).and_then(|doc| doc.scan_text_job(0, read.block)).context("the sample can't be read")?;
    let lent = job(&mut |first| alone = Some(first)).context("the line can't be made out")?;
    let with = |reading: &ScanText| -> Result<Page> {
        let set = reading.compose(&read.draft).context("the new word can't be set")?;
        let (mut session, id) = open(&read.bytes)?;
        session.apply(id, Edit::RedrawScannedText { page: 0, block: read.block, words: set.words, patch: set.patch })?;
        shown(&session.save_bytes(id)?, ppi)
    };
    Ok([with(alone.as_deref().unwrap_or(&lent))?, with(&lent)?])
}

fn grey(p: [u8; 3]) -> f64 {
    p.iter().map(|v| f64::from(*v)).sum::<f64>() / 3.0
}

/// The box `[left, top, right, bottom]` of what a change changes in the rows `rows`: where the pages
/// differ clearly, no wider than `widest` says for its height.
fn changed(was: &Page, want: &Page, rows: Range<usize>, widest: impl Fn(usize) -> usize) -> Result<[usize; 4]> {
    let differ = |x: usize, y: usize| (grey(was.px[y * was.w + x]) - grey(want.px[y * was.w + x])).abs() > 25.0;
    let points = rows.clone().flat_map(|y| (0..was.w).map(move |x| (x, y))).filter(|(x, y)| differ(*x, *y));
    let b = points.fold([usize::MAX, usize::MAX, 0, 0], |b, (x, y)| [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]);
    if b[2] < b[0] {
        bail!("the change changes nothing");
    }
    let right = b[2].min(b[0] + widest(b[3] - b[1]));
    Ok([b[0].saturating_sub(2), b[1].saturating_sub(2).max(rows.start), (right + 3).min(was.w), (b[3] + 3).min(rows.end)])
}

/// How far two pages are apart in `b`, on average.
fn apart(a: &Page, b: &Page, at: [usize; 4], by: impl Fn([u8; 3], [u8; 3]) -> f64) -> f64 {
    let points = (at[1]..at[3]).flat_map(|y| (at[0]..at[2]).map(move |x| y * a.w + x));
    points.map(|i| by(a.px[i], b.px[i])).sum::<f64>()
}

fn by_colour(a: [u8; 3], b: [u8; 3]) -> f64 {
    a.iter().zip(b).map(|(a, b)| f64::from(a.abs_diff(b))).sum()
}

fn by_grey(a: [u8; 3], b: [u8; 3]) -> f64 {
    (grey(a) - grey(b)).abs()
}

/// A line of the report, and whether it is as good as recorded.
fn report(group: &str, name: &str, error: f64, known: f64, rest: &str) -> bool {
    let good = error <= known + SLACK;
    println!("{group:<9} {name:<26} {error:>6.3}  {known:>6.3}  {}{rest}", if good { "ok   " } else { "WORSE" });
    good
}

fn same_size(pages: &[&Page]) -> Result<()> {
    if pages.windows(2).any(|p| (p[0].w, p[0].h) != (p[1].w, p[1].h)) {
        bail!("the pages of a sample are drawn at different sizes");
    }
    Ok(())
}

struct Bench {
    fonts: Fonts,
    out: Option<PathBuf>,
}

impl Bench {
    /// Writes pages under each other, for a look at them.
    fn keep(&self, name: &str, pages: &[&Page]) -> Result<()> {
        let (Some(dir), Some(first)) = (&self.out, pages.first()) else { return Ok(()) };
        let px = pages.iter().flat_map(|p| p.px.iter().copied()).collect();
        let all = Page { w: first.w, h: first.h * pages.len(), px };
        std::fs::write(dir.join(format!("{name}.png")), all.png()?)?;
        Ok(())
    }

    fn sample(&mut self, s: &Sample) -> Result<bool> {
        const SIZE: (usize, usize) = (640, 150);
        let set = self.fonts.set(&s.face)?;
        let (text, old, new) = s.words;
        let page = |text: &str| {
            let lines = [Line { text, set: &set, base: 90.0 }];
            match s.look {
                Look::Scan(ink, blur) => print::scanned(SIZE, &lines, Scan { ink, blur, fades: false, grid: 8.0, askew: 0.0 }),
                Look::Fading(blur) => print::scanned(SIZE, &lines, Scan { ink: BLACK, blur, fades: true, grid: 8.0, askew: 0.0 }),
                Look::Askew(askew, blur) => print::scanned(SIZE, &lines, Scan { ink: BLACK, blur, fades: false, grid: 8.0, askew }),
                Look::Screen(screen) => print::on_screen(SIZE, &lines, screen),
            }
        };
        let (was, want) = (pdf(&page(text)?, s.ppi)?, pdf(&page(&text.replace(old, new))?, s.ppi)?);
        let (after, took) = edited(&recognize(&was, s.words)?, s.ppi)?;
        let (was, want) = (shown(&was, s.ppi)?, shown(&want, s.ppi)?);
        same_size(&[&was, &want, &after])?;
        self.keep(&format!("{}-{}", s.group, s.name), &[&was, &after, &want])?;
        let at = changed(&was, &want, 0..was.h, |high| (1.1 * high as f64) as usize)?;
        let error = apart(&after, &want, at, by_colour) / apart(&was, &want, at, by_colour);
        Ok(report(s.group, s.name, error, s.known, &format!("  {took:.2} s")))
    }

    fn pair(&mut self, Pair(name, own, above, known): &Pair) -> Result<bool> {
        const SIZE: (usize, usize) = (760, 330);
        const PPI: f64 = 110.0;
        let (own, above) = (self.fonts.set(own)?, self.fonts.set(above)?);
        // Only the Chinese ones have these characters.
        let has = |set: &Type| halopdf_fonts::glyph_at(&set.font, set.index, &[], '程').is_ok();
        let (words, lending) = if has(&own) { (CERTIFICATE, LENDING[1]) } else { (CONTEST, LENDING[0]) };
        let page = |text: &str| {
            let lines = [Line { text: lending, set: &above, base: 90.0 }, Line { text, set: &own, base: 240.0 }];
            print::scanned(SIZE, &lines, Scan { ink: BLACK, blur: 0.7, fades: false, grid: 6.0, askew: 0.0 })
        };
        let (was, want) = (pdf(&page(words.0)?, PPI)?, pdf(&page(&words.0.replace(words.1, words.2))?, PPI)?);
        let read = recognize(&was, words)?;
        let [alone, lent] = alone_and_lent(&read, PPI)?;
        let (after, took) = edited(&read, PPI)?;
        let (was, want) = (shown(&was, PPI)?, shown(&want, PPI)?);
        same_size(&[&was, &want, &alone, &lent, &after])?;
        self.keep(&format!("borrowed-{name}"), &[&was, &alone, &after, &want])?;
        if after != lent {
            bail!("the page isn't what the reading of the line says");
        }
        let at = changed(&was, &want, 190..290, |_| 74)?;
        let error = |page: &Page| apart(page, &want, at, by_grey) / apart(&was, &want, at, by_grey);
        let Some([known_alone, known]) = known else {
            let same = alone == lent;
            println!(
                "{:<9} {name:<26} {:>6.3}          {}",
                "decoy",
                error(&lent),
                if same { "ok     no pixel changed" } else { "CHANGED by a type that isn't its own" }
            );
            return Ok(same);
        };
        let first = report("borrowed", &format!("{name}, widths only"), error(&alone), *known_alone, "");
        Ok(report("borrowed", name, error(&after), *known, &format!("  {took:.2} s")) && first)
    }
}

/// Checks that the fonts `files` are in `dir`, downloading those that aren't only if `fetch` says so.
fn sample_fonts(manifest: &crate::assets::Manifest, dir: &Path, files: &[&str], fetch: bool) -> Result<()> {
    if fetch {
        return crate::assets::fetch_files(manifest, dir, files);
    }
    let missing = crate::assets::missing_files(manifest, dir, files)?;
    if missing.is_empty() {
        return Ok(());
    }
    let list = crate::assets::listed(&missing.iter().map(|f| crate::assets::Wanted::file(f)).collect::<Vec<_>>());
    bail!(
        "{} sample fonts are not in {}, or not as ATTRIBUTION.toml has them:\n{list}Copy them there, name their folder with --fonts, or let --fetch download them from these addresses. The other groups run without them.",
        missing.len(),
        dir.display()
    )
}

pub fn run(args: &[String]) -> Result<()> {
    const GROUPS: [&str; 8] = ["common", "rare", "colour", "screen", "chinese", "askew", "borrowed", "watermark"];
    let (mut groups, mut out, mut fonts, mut fetch) = (Vec::new(), None, None, false);
    let (mut only, mut file, mut change, mut one_by_one) = (None, None, false, false);
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--out" => out = Some(PathBuf::from(it.next().context(USAGE)?)),
            "--fonts" => fonts = Some(PathBuf::from(it.next().context(USAGE)?)),
            "--fetch" => fetch = true,
            "--only" => only = Some(it.next().context(USAGE)?),
            "--change" => change = true,
            "--one-by-one" => one_by_one = true,
            "--file" => file = Some(PathBuf::from(it.next().context(USAGE)?)),
            group if GROUPS.contains(&group) => groups.push(group),
            other => bail!("unexpected argument `{other}`\n{USAGE}"),
        }
    }
    if groups.is_empty() {
        groups = GROUPS.to_vec();
    }
    if let Some(dir) = &out {
        std::fs::create_dir_all(dir)?;
    }
    let root = crate::assets::root();
    let samples = fonts.unwrap_or_else(|| root.join("target/scan-fonts"));
    // As many at a time as quiet.py allows tests; one by one, how long they take says something.
    let allowed = std::env::var("RUST_TEST_THREADS").ok().and_then(|n| n.parse().ok()).unwrap_or(1);
    let at_once = if one_by_one { 1 } else { allowed };
    if let Some(file) = file {
        return Bench { fonts: Fonts { samples, read: HashMap::new() }, out }.look_at(&file, change, at_once);
    }
    if groups.contains(&"borrowed") {
        let faces = PAIRS.iter().flat_map(|p| [p.1.0, p.2.0]).filter(|file| !is_system(file));
        let files: Vec<&str> = faces.collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        sample_fonts(&crate::assets::load(&root)?, &samples, &files, fetch)?;
    }
    let mut bench = Bench { fonts: Fonts { samples, read: HashMap::new() }, out };
    println!("{:<9} {:<26} {:>6}  {:>6}", "group", "sample", "error", "known");
    let mut bad = 0;
    for sample in SAMPLES.iter().filter(|s| groups.contains(&s.group)) {
        bad += usize::from(!bench.sample(sample).with_context(|| format!("{} {}", sample.group, sample.name))?);
    }
    for pair in PAIRS.iter().filter(|_| groups.contains(&"borrowed")) {
        bad += usize::from(!bench.pair(pair).with_context(|| format!("borrowed {}", pair.0))?);
    }
    if groups.contains(&"watermark") {
        bad += bench.watermarks(only.map(String::as_str), at_once)?;
    }
    if bad > 0 {
        bail!("{bad} samples came out worse than recorded (by more than {SLACK})");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A font that isn't on the machine is asked for by name, never downloaded unasked.
    #[test]
    fn sample_fonts_that_are_missing_are_named() {
        let mut manifest = crate::assets::load(&crate::assets::root()).unwrap();
        let files = ["Lato-Regular.ttf", "CrimsonText-Regular.ttf"];
        let dir = std::env::temp_dir().join(format!("halopdf-scan-fonts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let refused = |manifest: &crate::assets::Manifest| sample_fonts(manifest, &dir, &files, false).map_err(|e| e.to_string());
        let told = refused(&manifest).unwrap_err();
        assert!(told.contains("2 sample fonts") && files.iter().all(|f| told.contains(f)) && told.contains("--fetch"), "{told}");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "nothing was put there");
        for file in files {
            std::fs::write(dir.join(file), file).unwrap();
        }
        assert!(refused(&manifest).is_err(), "other files under their names");
        for entry in &mut manifest.fetched {
            entry.sha256 = crate::assets::sha256_hex(entry.file.as_bytes());
        }
        assert_eq!(refused(&manifest), Ok(()));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
