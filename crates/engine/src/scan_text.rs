//! Edit text on a scanned page so that it still looks scanned. The line's ink is taken off the
//! paper, and the new text is put together from the scan's own letters: words the edit keeps are
//! the same pixels, and a new letter is a copy of one the line has. Only a letter the scan doesn't
//! show is drawn, in the closest typeface, at the size, colour and blur measured on the line.
//!
//! [`ScanText::read`] does the slow part once (which pixels are whose, which typeface), and
//! [`ScanText::compose`] sets a draft, fast enough to run as someone types.

use std::ops::Range;
use std::sync::Arc;

use halopdf_edit::text::{Anchor, PATCH_CELL, patch_parts};
use halopdf_fonts::GlyphOutline;
use halopdf_geom::Tilted;
use halopdf_ocr::PlacedWord;
use halopdf_render::{PageInfo, PageRenderer, RenderConfig, RenderRequest, RenderedPage, Tile};

#[path = "scan_text/crew.rs"]
mod crew;
#[path = "scan_text/faces.rs"]
mod faces;
#[path = "scan_text/fit.rs"]
mod fit;
#[path = "scan_text/kinds.rs"]
mod kinds;
#[path = "scan_text/layers.rs"]
mod layers;
#[path = "scan_text/lent.rs"]
mod lent;
#[path = "scan_text/pixels.rs"]
mod pixels;
#[path = "scan_text/prints.rs"]
mod prints;
#[path = "scan_text/repeats.rs"]
mod repeats;
#[path = "scan_text/sight.rs"]
mod sight;
#[path = "scan_text/slant.rs"]
mod slant;
#[path = "scan_text/strip.rs"]
mod strip;
#[path = "scan_text/widths.rs"]
mod widths;

use faces::{Em, Face, Lens, is_cjk, stamp};
use fit::{Among, CLOSE, Cut, Fit, GOOD, Guise, Line, Word};
use layers::{Beside, Colours, Layers, Mix};
use pixels::{FAINT_CONTRAST, Field, Lifted, MIN_CONTRAST, Picture, grown, lift};
use prints::{Places, Print, RowPrint, Sketch};
use repeats::Repeats;
use sight::{Sight, Stale};
use slant::{Pixels, Scan, Turn};
use strip::{PlacedRow, Strip};
use widths::Widths;

/// The resolution (pixels per point) a page is read at when no scan sets one, and the highest.
const DEFAULT_SCALE: f64 = 4.0;
const MAX_SCALE: f64 = 9.0;
/// The most pixels read around one phrase.
const MAX_PIXELS: f64 = 24_000_000.0;
/// The most rows and characters of a phrase, and of a draft, set this way.
const MAX_ROWS: usize = 40;
const MAX_CHARS: usize = 4_000;
/// The least room between two words with a space between them (ems). Text is read with a space where
/// more than a fifth of an em is empty.
const SPACE: f64 = 0.25;
/// A copied letter may be this far (pixels) from where the new text wants it; a drawn one is
/// exactly there.
const MAX_SLIP: f64 = 0.35;
/// The same where a drawn one is as good.
const EXACT_SLIP: f64 = 0.12;

/// A picture that goes over part of a page: its pixels, and where on the page (user space) its
/// bottom-left corner and its bottom and left edges are, as a transformation matrix.
#[derive(Clone, PartialEq)]
pub struct ScanPatch {
    pub width: u32,
    pub height: u32,
    /// RGB; or RGBA when it is over the page only in places: where the alpha is 0 the page shows.
    pub rgb: Arc<[u8]>,
    pub matrix: [f64; 6],
}

impl std::fmt::Debug for ScanPatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ScanPatch({} × {} at {:?})", self.width, self.height, self.matrix)
    }
}

/// A character of a set draft.
#[derive(Clone, Debug, PartialEq)]
pub struct SetChar {
    /// Its bytes in the draft.
    pub range: Range<usize>,
    /// Its row.
    pub row: usize,
    /// Its place in the coordinates of [`SetText::frame`]: left, top, right, bottom.
    pub rect: [f64; 4],
}

/// A draft set over the scan.
#[derive(Clone, Debug, PartialEq)]
pub struct SetText {
    pub patch: ScanPatch,
    /// Where the patch is in view space: left, top, right, bottom.
    pub rect: [f64; 4],
    pub words: Vec<PlacedWord>,
    /// How the text lies, in view space (points from the page's top-left, y down). Text that runs level has the view's own
    /// coordinates.
    pub frame: Tilted,
    /// Every character but line breaks, in order.
    pub chars: Vec<SetChar>,
    /// Each row's top and bottom in the coordinates of `frame`, and where its text starts.
    pub rows: Vec<[f64; 3]>,
}

/// A letter as the scan shows it.
#[derive(Clone, Debug)]
struct Letter {
    c: char,
    x: i64,
    y: i64,
    w: usize,
    /// What its ink takes from the paper.
    taken: Vec<[f32; 3]>,
    /// Its origin (pixels).
    pen: [f64; 2],
    tone: Tone,
    /// Its ink is its own: no part of a neighbour's comes along when it is copied.
    clean: bool,
}

/// The colour of some ink, as a weighted mean that can be added up: a scan is lighter in some
/// places than in others, so new ink takes the colour of the letters it stands between.
#[derive(Clone, Copy, Debug, Default)]
struct Tone {
    sum: [f64; 3],
    weight: [f64; 3],
}

impl Tone {
    /// What `taken` says of the colour where each channel's ink is `ink` strong.
    fn note(&mut self, taken: [f32; 3], ink: [f32; 3]) {
        for ((sum, weight), (t, v)) in self.sum.iter_mut().zip(&mut self.weight).zip(taken.into_iter().zip(ink)) {
            *sum += f64::from(v) * f64::from(t);
            *weight += f64::from(v).powi(2);
        }
    }

    fn add(&mut self, other: Tone, share: f64) {
        self.weight.iter_mut().zip(other.weight).for_each(|(w, o)| *w += share * o);
        self.sum.iter_mut().zip(other.sum).for_each(|(s, o)| *s += share * o);
    }

    fn colour(&self) -> Option<[f32; 3]> {
        self.weight.iter().all(|w| *w > 1e-6).then(|| [0, 1, 2].map(|c: usize| (self.sum[c] / self.weight[c]) as f32))
    }
}

/// A character of the phrase as it was: a letter, or a space (which has only its place).
#[derive(Clone, Debug)]
struct Old {
    c: char,
    pen: [f64; 2],
    letter: Option<Letter>,
    /// The scan has it as the start of a word, though the text has no space before it.
    apart: bool,
}

#[derive(Clone, Debug)]
struct Row {
    chars: Vec<Old>,
    em: Em,
    /// How a face that isn't the row's own is made to look like it.
    guise: Option<Guise>,
    lens: Lens,
    /// How much thicker than its face the row is printed.
    weight: faces::Weight,
    /// The closest typeface, and the colour its ink takes from the paper.
    face: Option<Arc<Face>>,
    colour: [f32; 3],
    /// The face is the one the row is set in, as far as can be told; and surely so.
    sure: bool,
    own_face: bool,
    base: f64,
    /// How far a space moves the pen.
    space: f64,
    /// How much further apart than its face says the row's letters are set.
    tracking: f64,
    /// Letters of other lines set in the same type, that this row lacks.
    lent: Vec<Letter>,
    /// How wide its letters are, as far as the scan shows it, when its typeface isn't here.
    widths: Widths,
}

impl Row {
    /// The em `c` is drawn at.
    fn em_of(&self, c: char) -> Em {
        self.guise.as_ref().map_or(self.em, |g| g.em(c))
    }

    /// The row with its letters' spacing measured.
    fn spaced(mut self) -> Row {
        let Some(face) = &self.face else { return self };
        let more = self.chars.iter().zip(self.chars.iter().skip(1)).filter(|(a, b)| a.letter.is_some() && b.letter.is_some() && !b.apart);
        let more = more.filter_map(|(a, b)| Some(b.pen[0] - a.pen[0] - face.glyph(a.c)?.width * self.em_of(a.c).across)).collect();
        // Less than this is kerning and how exactly the letters' places are known.
        self.tracking = middle(more).filter(|t| t.abs() > 0.015 * self.em.across).unwrap_or(0.0);
        // A space starts after the room its word's last letter leaves.
        let mut spaces = self.chars.iter_mut().filter(|o| o.c == ' ').peekable();
        if spaces.peek().is_some() {
            self.space -= self.tracking;
        }
        spaces.for_each(|o| o.pen[0] += self.tracking);
        self
    }
}

/// A scanned phrase, ready to have its text changed.
#[derive(Clone, Debug)]
pub struct ScanText {
    info: PageInfo,
    scale: f64,
    /// Where the pictures are on the page's pixel grid.
    corner: [i64; 2],
    /// How the phrase lies on the scan, when it doesn't run level: the pictures below, and all places, are of the page
    /// turned so that it does.
    turn: Option<Askew>,
    /// Where the phrase's own coordinates start and which way they run, in view space, when its text layer says that it
    /// runs along a slant or turned; else they are the view's.
    frame: Option<Tilted>,
    /// Its letters stand upright one under the other: along the row, which runs down, they lie on their side.
    stacked: bool,
    page: Picture,
    /// The page without the phrase.
    clean: Picture,
    /// Which pixels the phrase's ink covered.
    own: Vec<bool>,
    /// What the phrase's letters take from the paper, put together as they were.
    taken: Vec<[f32; 3]>,
    /// How other ink and the phrase's go together where they cross, for each row that some does.
    mixes: Vec<Mix>,
    rows: Vec<Row>,
    /// What stays where it is when the one row of the phrase gets longer or shorter.
    held: Anchor,
    /// The pixels of the page that show an earlier change of the phrase, which the pictures here don't have.
    stale: Option<Stale>,
}

/// Less than this share of the ink that another of the same letter has is a part of one.
const IN_PART: f32 = 0.7;

impl Letter {
    /// How much ink it has.
    fn amount(&self) -> f32 {
        self.taken.iter().map(|taken| pixels::length(*taken)).sum()
    }
}

/// A page scanned askew, or a part of one with a slanted line on it.
#[derive(Clone, Debug)]
struct Askew {
    turn: Turn,
    /// The page as it was scanned.
    scan: Scan,
}

/// What reading a phrase gives: `None` when it isn't text over a scan, or can't be made out
/// ([`crate::Document::scan_text_refusal`] says which).
pub type ScanRead = Option<Arc<ScanText>>;

/// Why the text of a scan can't be changed as the scan shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unread {
    /// The paragraph isn't recognized text over a picture.
    NoScan,
    /// It is too long, or too large a part of the page.
    TooLong,
    /// Its letters run round a curve, as those of a seal do.
    Curved,
    /// Its letters can't be told from what is around them, or aren't those that were recognized.
    Unclear,
    /// The new text has a letter that neither the scan nor any typeface at hand has ([`ScanText::compose`] gave nothing).
    NoLetter,
}

impl Unread {
    /// The reason in words, as the interface's translations have it.
    pub fn message(self) -> &'static str {
        match self {
            Unread::NoScan => "This text isn't part of a scanned picture.",
            Unread::TooLong => "This text is too long to be changed on the scan.",
            Unread::Curved => "Text that runs round a curve can't be changed.",
            Unread::Unclear => "The letters here can't be made out clearly enough to change them.",
            Unread::NoLetter => "No font on this computer has a letter of the new text.",
        }
    }
}

/// Told of a phrase as soon as drafts can be set with it, while its reading goes on.
pub type FirstRead<'a> = &'a mut dyn FnMut(Arc<ScanText>);

/// What was read lately. Reading a phrase takes a moment; the editor reads it when it opens, and applying the edit uses the
/// same reading.
pub(crate) type Cache = Arc<std::sync::Mutex<Shelf>>;

/// The phrases read lately, by the document's state, page and paragraph, and the page they are on.
#[derive(Debug, Default)]
pub(crate) struct Shelf {
    phrases: Vec<Kept>,
    page: Option<KeptPage>,
    /// How many phrases are being opened right now.
    opening: usize,
}

/// One page as its phrases are read on it: which, the state of the document, and whether its rows are of that state too.
#[derive(Debug)]
struct KeptPage {
    page: usize,
    generation: u64,
    sight: Arc<Sight>,
    rows: bool,
}

/// A phrase's paragraph, the state of the document it was read in, and what that gave.
type Kept = ([usize; 2], u64, Result<Arc<ScanText>, Refused>);

/// Why a phrase wasn't read, and whether it is a plain level one that nothing crosses: such text can be written over a cover
/// instead, which would spoil any other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Refused {
    why: Unread,
    plain: bool,
}

/// Why paragraph `block` of `page`, which was read lately, can't be changed at all. `None` when it can be, on the scan or over a
/// cover.
pub(crate) fn refusal(shelf: &Shelf, generation: u64, page: usize, block: usize) -> Option<Unread> {
    shelf
        .phrases
        .iter()
        .find(|(at, state, _)| *at == [page, block] && *state == generation)
        .and_then(|(.., read)| read.as_ref().err().filter(|no| !no.plain).map(|no| no.why))
}

/// The score from which the typeface found for one of the marks all over a page is taken for the others.
const KIND: f64 = 0.6;
/// The most copies of a mark that are read for where its characters are, and the least characters both have to have.
const COPIES: usize = 3;
const COMMON: usize = 3;

/// How many phrases a document keeps.
const KEPT: usize = 4;

/// Read paragraph `block` of `page`, away from the caller's thread if it likes. When more can be
/// learnt from the rest of the page, `first` gets what is known without it.
pub(crate) fn job(
    cache: Cache,
    generation: u64,
    cos: halopdf_cos::Document,
    info: PageInfo,
    page: usize,
    block: usize,
) -> impl FnOnce(FirstRead<'_>) -> ScanRead + Send + 'static {
    move |first| {
        let key = ([page, block], generation);
        let lock = || cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(known) = lock().phrases.iter().find(|(at, state, _)| (*at, *state) == key) {
            return known.2.clone().ok();
        }
        let keep = |read: &Result<Arc<ScanText>, Refused>| {
            let kept = &mut lock().phrases;
            kept.retain(|(at, state, _)| *state == generation && *at != key.0);
            if kept.len() >= KEPT {
                drop(kept.remove(0));
            }
            kept.push((key.0, key.1, read.clone()));
        };
        let sight = crate::guard(|| sight_of(&cache, generation, &cos, &info, page)).ok().flatten();
        let on = On { cos: &cos, info: &info, page, sight: sight.as_deref(), copies: true };
        let opening = Opening::of(&cache);
        let failed = Err(Refused { why: Unread::Unclear, plain: false });
        let mut read = crate::guard(|| ScanText::read(&on, block)).unwrap_or(failed).map(Arc::new);
        if let Some(alone) = read.clone().ok().filter(|r| r.borrows()) {
            // An edit applied meanwhile looks as it did while it was typed.
            keep(&read);
            drop(opening);
            first(alone.clone());
            let more = crate::guard(|| alone.with_lent(&on, block)).ok().flatten();
            read = more.map(Arc::new).map_or(read, Ok);
        }
        keep(&read);
        read.ok()
    }
}

/// Someone waits for a phrase, as long as this is there.
struct Opening(Cache);

impl Opening {
    fn of(cache: &Cache) -> Opening {
        cache.lock().unwrap_or_else(|e| e.into_inner()).opening += 1;
        Opening(cache.clone())
    }
}

impl Drop for Opening {
    fn drop(&mut self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).opening -= 1;
    }
}

/// `page` as its phrases are read on it, from `cache` when it was looked at in this state of the document already.
fn sight_of(cache: &Cache, generation: u64, cos: &halopdf_cos::Document, info: &PageInfo, page: usize) -> Option<Arc<Sight>> {
    let lock = || cache.lock().unwrap_or_else(|e| e.into_inner());
    let known = lock().page.as_ref().filter(|kept| kept.page == page && kept.generation == generation).map(|kept| (kept.sight.clone(), kept.rows));
    let sight = match known {
        Some((sight, true)) => return Some(sight),
        Some((sight, false)) => Arc::new(sight.with_rows(sight::rows(cos, info, page), halopdf_edit::text::scan_origins(cos, page))),
        None => {
            let (width, height) = (f64::from(info.width), f64::from(info.height));
            let (a, b) = (info.view_to_user_f64(0.0, 0.0), info.view_to_user_f64(width, height));
            let scale = scan_scale(cos, page, [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])]);
            let before = lock().page.as_ref().filter(|kept| kept.page == page).map(|kept| kept.sight.clone());
            let sight = Sight::of(cos, info, page, scale)?;
            Arc::new(match before {
                Some(before) => sight.known_from(&before, info),
                None => sight,
            })
        }
    };
    lock().page = Some(KeptPage { page, generation, sight: sight.clone(), rows: true });
    Some(sight)
}

/// After a phrase of `page` was changed, which took the document from state `was` to `now` and laid `patch` over the page: that is
/// as it was but for this picture, so it needn't be looked at anew.
pub(crate) fn carry_over(cache: &Cache, (was, now): (u64, u64), info: &PageInfo, (page, patch): (usize, &ScanPatch)) {
    let mut shelf = cache.lock().unwrap_or_else(|e| e.into_inner());
    let Some(kept) = shelf.page.take().filter(|kept| kept.page == page && kept.generation == was) else { return };
    if let Some((corner, size)) = on_grid(patch, info, kept.sight.scale) {
        let sight = kept.sight.patched(corner, size, &patch.rgb);
        shelf.page = Some(KeptPage { page, generation: now, sight: Arc::new(sight), rows: false });
    }
}

/// The first of the page's pixels under `patch`, at `scale`, and how many there are across and down. `None` when its pixels aren't
/// the page's.
fn on_grid(patch: &ScanPatch, info: &PageInfo, scale: f64) -> Option<([usize; 2], [usize; 2])> {
    let [a, b, c, d, e, f] = patch.matrix;
    let [x, y] = info.user_to_view_f64(e + c, f + d);
    let (corner, size) = ([x * scale, y * scale], [patch.width as usize, patch.height as usize]);
    let end = info.user_to_view_f64(e + a, f + b);
    let near = |v: f64, whole: f64| (v - whole).abs() < 0.02;
    let same = corner.iter().all(|v| near(*v, v.round()) && *v > -0.5);
    let long = near(end[0] * scale - corner[0], size[0] as f64) && near(end[1] * scale - corner[1], size[1] as f64);
    (same && long).then(|| (corner.map(|v| v.round() as usize), size))
}

/// How many phrases are read ahead side by side, and on how many threads each.
const AHEAD: usize = 2;
const AHEAD_THREADS: usize = 2;

/// Read the phrases of the page `on`, `sight`, that nobody opened yet, for how they are printed.
fn read_ahead(cache: &Cache, on: &On, sight: &Arc<Sight>) {
    let mut blocks: Vec<usize> = sight.rows.iter().map(|row| row.block).collect();
    blocks.dedup();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let work = || {
        while let Some(block) = blocks.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
            // Whoever waits for a phrase goes first.
            loop {
                let shelf = cache.lock().unwrap_or_else(|e| e.into_inner());
                if !shelf.page.as_ref().is_some_and(|kept| Arc::ptr_eq(&kept.sight, sight)) {
                    return;
                }
                if shelf.opening == 0 {
                    break;
                }
                drop(shelf);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let _ = crate::guard(|| crew::with_threads(AHEAD_THREADS, || ScanText::print(on, *block)));
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..AHEAD {
            scope.spawn(work);
        }
    });
}

/// Where a phrase is read: a page of a document, and what is known of it as a whole.
struct On<'a> {
    cos: &'a halopdf_cos::Document,
    info: &'a PageInfo,
    page: usize,
    /// `None` for a page too large to be looked at whole.
    sight: Option<&'a Sight>,
    /// Whether the copies of a mark may be read for what can't be made out of it.
    copies: bool,
}

impl On<'_> {
    /// The part `[left, top, right, bottom]` of the page at `scale`, in pixels.
    fn part(&self, scale: f64, at: [u32; 4]) -> Option<Scan> {
        if let Some(sight) = self.sight.filter(|sight| sight.scale == scale) {
            return sight.part(at.map(|v| v as usize));
        }
        let shot = shot(self.cos, self.page, scale, at)?;
        let px = shot.rgba.as_chunks::<4>().0.iter().map(|p| [p[0], p[1], p[2]]).collect();
        Some(Scan { w: shot.width as usize, h: shot.height as usize, px })
    }
}

impl crate::Document {
    /// Look at `page` as a whole, before any phrase of a scan on it is opened, and find how each phrase is printed: that takes
    /// long, only has to be found once, and once it is, the phrase opens at once. The work is the returned job's, to run away from
    /// the interface. It goes phrase by phrase on few threads, waits while a phrase is opened, and ends when another page is
    /// looked at or the document has changed; after a change it is asked for again, and does what is left.
    pub fn scan_page_job(&self, page: usize) -> Option<impl FnOnce() + Send + 'static> {
        let (cache, generation, cos) = (self.scan_texts.clone(), self.generation, self.editor.as_ref()?.cos.clone());
        let info = self.info.pages.get(page)?.clone();
        Some(move || {
            let Some(sight) = crate::guard(|| sight_of(&cache, generation, &cos, &info, page)).ok().flatten() else { return };
            let _ = crate::guard(|| sight.prepare());
            read_ahead(&cache, &On { cos: &cos, info: &info, page, sight: Some(&sight), copies: true }, &sight);
        })
    }

    /// Read the scan under paragraph `block` of `page`, for setting drafts over it while they are
    /// typed. The work is the returned job's, to run away from the interface; it gives `None` when
    /// the paragraph isn't text over a scan or its letters can't be made out. It may first tell what
    /// is good enough to set drafts with while it looks for more letters on the page.
    pub fn scan_text_job(&self, page: usize, block: usize) -> Option<impl FnOnce(FirstRead<'_>) -> ScanRead + Send + 'static> {
        let cos = self.editor.as_ref()?.cos.clone();
        Some(job(self.scan_texts.clone(), self.generation, cos, self.info.pages.get(page)?.clone(), page, block))
    }

    /// Why paragraph `block` of `page` can't be changed at all, once its reading ([`Self::scan_text_job`]) gave nothing: it runs
    /// along a slant or turned, or other ink crosses it, so that a cover with new letters would spoil the page. `None` when it can
    /// be: as the scan shows it, or over a cover. Applying a change to such a paragraph is refused for the same reason.
    pub fn scan_text_refusal(&self, page: usize, block: usize) -> Option<Unread> {
        refusal(&self.scan_texts.lock().unwrap_or_else(|e| e.into_inner()), self.generation, page, block)
    }

    /// The patch of the draft `set` over `page` as the page shows it at `scale` (device pixels per point) once the draft
    /// is applied, and which of the page's pixels these are: those the patch covers whole, and no others than `within`.
    /// Where the draft leaves the page as it is between them, they are transparent. Fast enough for every draft that is typed.
    /// `None` when there are none, or too many to draw at once.
    pub fn draw_scan_draft(&self, page: usize, set: &SetText, scale: f32, within: Option<Tile>) -> Option<(Tile, RenderedPage)> {
        let config = RenderConfig { reading_colors: self.config.reading_colors, ..RenderConfig::default() };
        let info = self.info.pages.get(page)?;
        crate::guard(|| draw(info, set, scale, within, config)).ok().flatten()
    }
}

/// The most device pixels a drawn patch may have on a side: a tile of the renderer.
const MAX_DRAWN: f64 = 4096.0;

/// [`crate::Document::draw_scan_draft`], for the page `info`: the patch alone, drawn by the page's own renderer at the
/// same place of a page as large, so its pixels are scaled as they will be.
pub(crate) fn draw(info: &PageInfo, set: &SetText, scale: f32, within: Option<Tile>, config: RenderConfig) -> Option<(Tile, RenderedPage)> {
    let [left, top, right, bottom] = set.rect;
    let at = |v: f64| v * f64::from(scale);
    let [mut x0, mut y0, mut x1, mut y1] = [at(left).ceil(), at(top).ceil(), at(right).floor(), at(bottom).floor()];
    if let Some(Tile { x, y, w, h }) = within {
        (x0, y0) = (x0.max(f64::from(x)), y0.max(f64::from(y)));
        (x1, y1) = (x1.min(f64::from(x) + f64::from(w)), y1.min(f64::from(y) + f64::from(h)));
    }
    if !(x0 >= 0.0 && y0 >= 0.0 && (1.0..=MAX_DRAWN).contains(&(x1 - x0)) && (1.0..=MAX_DRAWN).contains(&(y1 - y0))) {
        return None;
    }
    let tile = Tile { x: x0 as u32, y: y0 as u32, w: (x1 - x0) as u32, h: (y1 - y0) as u32 };
    let (width, height) = (f64::from(info.width), f64::from(info.height));
    let mut page = halopdf_create::blank(width, height, 1).ok()?;
    // The patch is upright as the page is seen, whatever way the page's own coordinates run.
    let matrix = [right - left, 0.0, 0.0, bottom - top, left, height - bottom];
    let patch = &set.patch;
    halopdf_edit::text::lay_scan_patch(&mut page, 0, (patch.width, patch.height), &patch.rgb, matrix).ok()?;
    let bytes = halopdf_cos::write_full(&page, &halopdf_cos::SaveOptions::default()).ok()?;
    let mut out = PageRenderer::new(Arc::new(bytes), config).render(RenderRequest { page: 0, tile: Some(tile), scale, ..Default::default() });
    if out.error.is_some() {
        return None;
    }
    let size = (patch.width as usize, patch.height as usize);
    let parts = patch_parts(size, &patch.rgb);
    if parts != [[0, 0, size.0, size.1]] {
        let mut shown = vec![false; size.0 * size.1];
        for [l, t, r, b] in parts {
            (t..b).for_each(|y| shown[y * size.0 + l..y * size.0 + r].fill(true));
        }
        // The pixels of the patch under the device pixels `at`, across or down.
        let under = |at: f64, from: f64, to: f64, count: usize| {
            let pixel = |v: f64| (v / f64::from(scale) - from) / (to - from) * count as f64;
            (pixel(at) + 1e-3).floor().max(0.0) as usize..((pixel(at + 1.0) - 1e-3).ceil().max(0.0) as usize).min(count)
        };
        let mut pixels = std::mem::take(&mut out.rgba).into_words();
        for (y, row) in pixels.chunks_exact_mut((out.width as usize).max(1)).enumerate() {
            let rows = under(f64::from(tile.y) + y as f64, top, bottom, size.1);
            for (x, pixel) in row.iter_mut().enumerate() {
                let columns = under(f64::from(tile.x) + x as f64, left, right, size.0);
                if !rows.clone().all(|y| shown[y * size.0 + columns.start.min(columns.end)..y * size.0 + columns.end].iter().all(|s| *s)) {
                    *pixel = 0;
                }
            }
        }
        out.rgba = pixels.into();
    }
    Some((tile, out))
}

/// The view-space box of user-space `rect`.
fn view_box(info: &PageInfo, rect: [f64; 4]) -> [f64; 4] {
    let corners = [[rect[0], rect[1]], [rect[2], rect[1]], [rect[0], rect[3]], [rect[2], rect[3]]].map(|[x, y]| info.user_to_view_f64(x, y));
    corners.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, c| [b[0].min(c[0]), b[1].min(c[1]), b[2].max(c[0]), b[3].max(c[1])])
}

/// Pixels per point of the scan under `rect` (user space).
fn scan_scale(cos: &halopdf_cos::Document, page: usize, rect: [f64; 4]) -> f64 {
    let centre = [0.5 * (rect[0] + rect[2]), 0.5 * (rect[1] + rect[3])];
    let area = |r: [f64; 4]| (r[2] - r[0]) * (r[3] - r[1]);
    halopdf_edit::page_images(cos, page)
        .unwrap_or_default()
        .iter()
        .filter(|i| !i.is_form && i.rect[0] <= centre[0] && centre[0] <= i.rect[2] && i.rect[1] <= centre[1] && centre[1] <= i.rect[3])
        // The scan is the big picture; an earlier edit's patch lies on it.
        .max_by(|a, b| area(a.rect).total_cmp(&area(b.rect)))
        .map(|i| f64::from(i.width) / i.matrix[0].hypot(i.matrix[1]))
        .filter(|s| s.is_finite() && *s > 0.2)
        .map_or(DEFAULT_SCALE, |s| s / (s / MAX_SCALE).ceil().max(1.0))
}

/// The page's own bytes without its comments and fields, which aren't part of the scan.
fn bare_page(cos: &halopdf_cos::Document, page: usize) -> Option<Arc<Vec<u8>>> {
    let mut cos = cos.clone();
    let at = halopdf_model::pages(&cos).get(page)?.obj;
    cos.update_dict(at, |d| {
        d.remove(b"Annots");
    })
    .ok()?;
    Some(Arc::new(halopdf_cos::write_incremental(&cos, &halopdf_cos::SaveOptions::default()).ok()?))
}

/// The longest run of matches between `a` and `b`: for each of `b`, the index in `a` it stays as.
fn kept(a: &[char], b: &[char]) -> Vec<Option<usize>> {
    let mut out = vec![None; b.len()];
    let start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let end = a.iter().skip(start).rev().zip(b.iter().skip(start).rev()).take_while(|(x, y)| x == y).count();
    out.iter_mut().enumerate().take(start).for_each(|(i, k)| *k = Some(i));
    out.iter_mut().rev().zip((0..a.len()).rev()).take(end).for_each(|(k, i)| *k = Some(i));
    let (n, m) = (a.len() - start - end, b.len() - start - end);
    if n == 0 || m == 0 || n * m > 1_000_000 {
        return out;
    }
    let (inner_a, inner_b) = (&a[start..start + n], &b[start..start + m]);
    let mut length = vec![0u32; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            length[at(i, j)] = if inner_a[i] == inner_b[j] { length[at(i + 1, j + 1)] + 1 } else { length[at(i + 1, j)].max(length[at(i, j + 1)]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if inner_a[i] == inner_b[j] {
            out[start + j] = Some(start + i);
            (i, j) = (i + 1, j + 1);
        } else if length[at(i + 1, j)] >= length[at(i, j + 1)] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// Where values start and stop being ink, to a fraction of a pixel.
fn extent(profile: &[f32]) -> Option<(f64, f64)> {
    let peak = profile.iter().copied().fold(0.0f32, f32::max);
    let level = 0.35 * peak;
    let first = profile.iter().position(|v| *v >= level)?;
    let last = profile.iter().rposition(|v| *v >= level)?;
    if peak < 0.1 {
        return None;
    }
    let part = |i: Option<&f32>, edge: f32| i.map_or(0.0, |v| f64::from(((level - v) / (edge - v).max(1e-6)).clamp(0.0, 1.0)));
    let left = first as f64 - 0.5 + part(first.checked_sub(1).and_then(|i| profile.get(i)), profile[first]);
    let right = last as f64 + 1.5 - part(profile.get(last + 1), profile[last]);
    Some((left, right))
}

/// The darkest ink in each column of `x`, or row of `y`, of the box.
fn profile(ink: &Field, x: Range<usize>, y: Range<usize>, across: bool) -> Vec<f32> {
    let mut out = vec![0.0f32; if across { x.len() } else { y.len() }];
    for row in y.clone() {
        for column in x.clone() {
            let v = ink.at(column as i64, row as i64);
            if let Some(slot) = out.get_mut(if across { column - x.start } else { row - y.start }) {
                *slot = slot.max(v);
            }
        }
    }
    out
}

/// The steepest line that is set as it is, down to across: it still looks level where one letter is put beside
/// another. A steeper one is made level first.
pub(crate) const MAX_SLOPE: f64 = 0.015;

/// The most a text layer says a slanted row runs another way than it does, down to across.
const MAX_OUT: f64 = 0.03;

/// How much a line of ink climbs or falls, down to across: along its own slope the ink is gathered in fewer rows than
/// along any other. 0 for a line too short to tell.
fn slope(ink: &Field, line: [f64; 4], step: f64) -> f64 {
    slope_between(ink, line, step, false)
}

/// [`slope`]; with `between`, to a part of a step.
fn slope_between(ink: &Field, line: [f64; 4], step: f64, between: bool) -> f64 {
    let pixels = |from: f64, to: f64, max: usize| from.floor().clamp(0.0, max as f64) as usize..to.ceil().clamp(0.0, max as f64) as usize;
    let (x, y) = (pixels(line[0], line[2], ink.w), pixels(line[1], line[3], ink.h));
    let (wide, high) = (x.len() as f64, y.len() as f64);
    let inked: Vec<(f64, f64, f64)> = y
        .clone()
        .flat_map(|y| x.clone().map(move |x| (x, y)))
        .map(|(column, row)| ((column - x.start) as f64, (row - y.start) as f64, f64::from(ink.at(column as i64, row as i64))))
        .filter(|(_, _, v)| *v > 0.1)
        .collect();
    let room = (STEEPEST * step * wide).ceil();
    let gathered = |steps: f64| {
        let mut rows = vec![0.0f64; y.len() + 2 * room as usize + 2];
        for (across, down, v) in &inked {
            let at = down + room - steps * step * across;
            let (row, part) = (at.max(0.0) as usize, at.max(0.0).fract());
            for (row, share) in [(row, 1.0 - part), (row + 1, part)] {
                if let Some(sum) = rows.get_mut(row) {
                    *sum += share * v;
                }
            }
        }
        rows.iter().map(|sum| sum * sum).sum::<f64>()
    };
    let level = gathered(0.0);
    let steps = (-STEEPEST as i32..=STEEPEST as i32).map(f64::from);
    let best = steps.map(|steps| (steps, gathered(steps))).max_by(|a, b| a.1.total_cmp(&b.1));
    let Some((steps, sharp)) = best else { return 0.0 };
    let mut slope = steps * step;
    if between {
        // The top of the curve through it and the ones beside it.
        let (before, after) = (gathered(steps - 1.0), gathered(steps + 1.0));
        let bend = before - 2.0 * sharp + after;
        if bend < 0.0 {
            slope += step * (0.5 * (before - after) / bend).clamp(-0.5, 0.5);
        }
    }
    // The box is as much higher than the line as this climbs. In a few letters their shapes alone may seem to climb.
    let own = high - slope.abs() * wide;
    let clearly = match () {
        () if wide < 3.0 * own => return 0.0,
        // Of a page made level every step tells.
        () if step < SLOPE_STEP => 1.0,
        () if wide < 7.0 * own => CLEARLY,
        () => CLEARLY_LONG,
    };
    if sharp > clearly * level { slope } else { 0.0 }
}

/// The slopes tried: this many steps either way.
const STEEPEST: f64 = 20.0;
const SLOPE_STEP: f64 = 0.01;
/// The step once the page is nearly level.
const FINE_STEP: f64 = 0.0005;
/// How much better than level a slope has to gather the ink.
const CLEARLY: f64 = 1.1;
/// The same for a line of some length. The samples of `cargo xtask scan-quality` that lie level gather most
/// along level itself, every one; of those 2 degrees askew the least clear is one in Chinese, with 1.099.
const CLEARLY_LONG: f64 = 1.02;

/// A phrase's words by row, with their boxes in pixels.
type BoxedRow = Vec<(String, [f64; 4], bool)>;

/// The share of a word's box its ink fills when it has no letters to be told apart: a blot, a bar
/// over the word. The boldest print leaves far more paper in and between its letters.
const SOLID: f64 = 0.85;

/// The share of the box that is ink.
fn filled(ink: &Field, at: [f64; 4]) -> f64 {
    let pixels = |from: f64, to: f64| from.round() as i64..to.round() as i64;
    let (x, y) = (pixels(at[0], at[2]), pixels(at[1], at[3]));
    let area = (x.end - x.start).max(1) * (y.end - y.start).max(1);
    let inked = y.flat_map(|y| x.clone().map(move |x| (x, y))).filter(|(x, y)| ink.at(*x, *y) > 0.5).count();
    inked as f64 / area as f64
}

/// How far outside its box a word's ink is looked for (heights of the row): as far as recognized boxes are off, or hardly.
const OFF: f64 = 0.6;
const HARDLY_OFF: f64 = 0.1;

/// Measure the ink of a row's words, which is looked for as far as `off` outside their boxes. `None` when a word has none, or is
/// nothing but ink.
fn measure(ink: &Field, row: &BoxedRow, off: f64) -> Option<(Vec<Word>, f64, f64)> {
    let clamp = |v: f64, max: usize| v.clamp(0.0, max as f64) as usize;
    let top = row.iter().map(|w| w.1[1]).fold(f64::MAX, f64::min);
    let bottom = row.iter().map(|w| w.1[3]).fold(f64::MIN, f64::max);
    let height = bottom - top;
    let rows = clamp((top - 0.5 * height).floor(), ink.h)..clamp((bottom + 0.5 * height).ceil(), ink.h);
    let mut words = Vec::with_capacity(row.len());
    for (i, (text, at, joined)) in row.iter().enumerate() {
        let before = i.checked_sub(1).and_then(|i| row.get(i)).map_or(at[0] - off * height, |w| 0.5 * (w.1[2] + at[0]).min(2.0 * at[0]));
        let after = row.get(i + 1).map_or(at[2] + off * height, |w| 0.5 * (w.1[0] + at[2]).max(2.0 * at[2]));
        let columns = clamp(before.floor(), ink.w)..clamp(after.ceil(), ink.w);
        if columns.is_empty() {
            return None;
        }
        let start = columns.start as f64;
        let (left, right) = extent(&profile(ink, columns, rows.clone(), true))?;
        words.push(Word { chars: text.chars().collect(), left: start + left, right: start + right, joined: *joined });
    }
    let all = clamp(words.first()?.left - 1.0, ink.w)..clamp(words.last()?.right + 1.0, ink.w);
    let (top, bottom) = extent(&profile(ink, all, rows.clone(), false))?;
    let (top, bottom) = (rows.start as f64 + top, rows.start as f64 + bottom);
    let solid = |w: &Word| w.chars.len() > 1 && filled(ink, [w.left, top, w.right, bottom]) > SOLID;
    (!words.iter().any(solid)).then_some((words, top, bottom))
}

/// The part `[left, top, right, bottom]` of `page` at `scale`, in pixels.
fn shot(cos: &halopdf_cos::Document, page: usize, scale: f64, [x0, y0, x1, y1]: [u32; 4]) -> Option<RenderedPage> {
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let tile = Tile { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
    let shot = PageRenderer::new(bare_page(cos, page)?, RenderConfig { hide_comments: true, ..RenderConfig::default() }).render(RenderRequest {
        page,
        scale: scale as f32,
        tile: Some(tile),
        ..Default::default()
    });
    (shot.error.is_none() && shot.width > 0).then_some(shot)
}

impl ScanText {
    /// Read the scan under invisible paragraph `block` of `page`, or say why it can't be.
    fn read(on: &On, block: usize) -> Result<ScanText, Refused> {
        Self::read_as(on, block, None)
    }

    /// [`Self::read`]; when `face` is given the phrase is thought to be set in it, and no other is looked for.
    fn read_as(on: &On, block: usize, face: Option<Arc<Face>>) -> Result<ScanText, Refused> {
        let plain = std::cell::Cell::new(true);
        Self::make_out(on, block, face, &plain).map_err(|why| Refused { why, plain: plain.get() })
    }

    /// Find how paragraph `block` is printed, unless that is known.
    fn print(on: &On, block: usize) {
        let Some(rows) = halopdf_edit::text::ocr_words(on.cos, on.page, block).ok().flatten() else { return };
        let changed = on.sight.is_some_and(|sight| sight.origins.iter().any(|line| line.is(&rows)));
        if !changed && on.sight.is_none_or(|sight| sight.prints.of(&rows).is_none()) {
            let _ = Self::of_words(on, Some(block), rows, None, &std::cell::Cell::new(true));
        }
    }

    /// [`Self::read_as`]; `plain` is made false when the phrase isn't level or something crosses it.
    fn make_out(on: &On, block: usize, face: Option<Arc<Face>>, plain: &std::cell::Cell<bool>) -> Result<ScanText, Unread> {
        let rows = halopdf_edit::text::ocr_words(on.cos, on.page, block).ok().flatten().ok_or(Unread::NoScan)?;
        // A line that was changed before is read as it was scanned.
        let origin = on.sight.and_then(|sight| sight.origins.iter().find(|line| line.is(&rows)));
        let before = origin.zip(on.sight).and_then(|(line, sight)| Some((line, sight.before(on.cos, on.info, on.page, line)?)));
        if let Some((line, (sight, stale))) = before {
            let on = On { sight: Some(&sight), ..*on };
            let read = Self::of_words(&on, Some(block), line.was.clone(), face, plain)?;
            return Ok(ScanText { stale: Some(stale), ..read });
        }
        Self::of_words(on, Some(block), rows, face, plain)
    }

    /// The changed line `line` set anew on the page `on`, as it was changed.
    fn again(on: &On, line: &halopdf_edit::text::ScanOrigin) -> Option<SetText> {
        let read = Self::of_words(on, None, line.was.clone(), None, &std::cell::Cell::new(true)).ok()?;
        let row = |row: &Vec<halopdf_edit::text::OcrWord>| {
            let words = row.iter().enumerate().map(|(i, w)| if i > 0 && !w.joined { format!(" {}", w.text) } else { w.text.clone() });
            words.collect::<String>()
        };
        read.compose(&line.now.iter().map(row).collect::<Vec<_>>().join("\n"))
    }

    /// The phrase of the words `rows`, which are paragraph `block`'s.
    fn of_words(
        on: &On,
        block: Option<usize>,
        rows: Vec<Vec<halopdf_edit::text::OcrWord>>,
        face: Option<Arc<Face>>,
        plain: &std::cell::Cell<bool>,
    ) -> Result<ScanText, Unread> {
        let known = on.sight.and_then(|sight| sight.prints.of(&rows)).transpose().map_err(|(why, level)| {
            plain.set(level);
            why
        })?;
        let forced = face.is_some();
        let found = std::cell::RefCell::new(Print::default());
        let read = Self::of_print(on, block, &rows, (face, known.as_deref()), (plain, &found));
        let crossed = |print: &Print| print.rows.iter().map(|row| row.crossed).collect::<Vec<_>>();
        let same = known.as_ref().is_some_and(|known| read.is_err() || crossed(known) == crossed(&found.borrow()));
        if let Some(sight) = on.sight.filter(|_| !same && !forced) {
            let print = read.as_ref().map(|_| Arc::new(found.into_inner())).map_err(|why| (*why, plain.get()));
            sight.prints.keep(&rows, print);
        }
        read
    }

    /// [`Self::of_words`]; `known` is how the phrase is printed, when that was found before, and goes to `found` when it wasn't.
    fn of_print(
        on: &On,
        block: Option<usize>,
        rows: &[Vec<halopdf_edit::text::OcrWord>],
        (face, known): (Option<Arc<Face>>, Option<&Print>),
        (plain, found): (&std::cell::Cell<bool>, &std::cell::RefCell<Print>),
    ) -> Result<ScanText, Unread> {
        let On { cos, info, page, sight, .. } = *on;
        let chars: usize = rows.iter().flatten().map(|w| w.text.chars().count()).sum();
        if rows.is_empty() || rows.len() > MAX_ROWS || chars > MAX_CHARS {
            return Err(if rows.is_empty() { Unread::NoScan } else { Unread::TooLong });
        }
        let all = rows.iter().flatten().map(|w| w.rect).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]);
        let all = all.ok_or(Unread::NoScan)?;
        let scale = scan_scale(cos, page, all);
        if !view_box(info, all).iter().all(|v| v.is_finite()) {
            return Err(Unread::NoScan);
        }
        let place = |w: &halopdf_edit::text::OcrWord| (w.text.clone(), w.at.mapped(|[x, y]| info.user_to_view_f64(x, y)), w.joined);
        let placed: Vec<PlacedRow> = rows.iter().map(|row| row.iter().map(place).collect()).collect();
        let column = strip::column(&placed);
        let stacked = column.is_some();
        let placed = column.unwrap_or(placed);
        let way = strip::way(&placed);
        let level = way.is_some_and(|along| strip::settled(along) == [1.0, 0.0]);
        plain.set(level);
        let along = way.ok_or(Unread::Curved)?;
        let none = Vec::new;
        let mut all_rows = sight.map_or_else(none, |sight| sight.rows.clone());
        // The phrase itself is there as it is read.
        let own = all_rows.iter().position(|row| Some(row.block) == block);
        if let Some((own, [row])) = own.zip(Some(&placed[..])) {
            let said = row.iter().enumerate().map(|(i, (text, _, joined))| if i > 0 && !joined { format!(" {text}") } else { text.clone() });
            all_rows[own].text = said.collect();
            all_rows[own].at = row[0].1.with(row.iter().skip(1).map(|w| w.1));
        }
        let block = block.unwrap_or(usize::MAX);
        let mut marks = repeats::marks(&all_rows, block, along);
        // One copy of a mark is printed as the others are.
        let said = |rows: &[Vec<halopdf_edit::text::OcrWord>]| rows.iter().flatten().flat_map(|w| w.text.chars()).collect::<String>();
        // What each row is printed in tells their inks apart where they cross.
        let inks = sight.map_or(&[][..], |sight| sight.row_inks());
        let ink = own.and_then(|own| inks.get(own).copied().flatten());
        let worn = kinds::worn(ink, &inks.iter().copied().flatten().collect::<Vec<_>>());
        let same = |other: &[Vec<halopdf_edit::text::OcrWord>]| other.len() == 1 && said(other) == said(rows);
        let kind = |other: &[Vec<halopdf_edit::text::OcrWord>]| {
            let first = |rows: &[Vec<halopdf_edit::text::OcrWord>]| Some(rows.first()?.first()?.at);
            worn && other.len() == 1 && rows.len() == 1 && first(other).zip(first(rows)).is_some_and(|(a, b)| kinds::alike(&a, &b))
        };
        let known_face = || sight.and_then(|sight| sight.prints.face_of(same, 0.7).or_else(|| sight.prints.face_of(kind, KIND)));
        let face = face.or_else(|| known_face().filter(|_| !level));
        let repeated = own.is_some_and(|own| marks.iter().flatten().any(|at| *at == all_rows[own].at));
        marks.retain(|all| placed.iter().flatten().any(|w| all.iter().any(|at| at.overlaps(&w.1))));
        let beside = |(i, row): (usize, &sight::SeenRow)| Beside { at: row.at, ink: inks.get(i).copied().flatten() };
        let rows_around: Vec<Beside> = all_rows.iter().enumerate().filter(|(_, row)| row.block != block).map(beside).collect();
        let crosses = |at: &Tilted| (at.along[0] * along[1] - at.along[1] * along[0]).abs() > 0.08;
        if rows_around.iter().map(|row| row.at).filter(|at| crosses(at)).any(|at| placed.iter().flatten().any(|w| at.overlaps(&w.1))) {
            plain.set(false);
        }
        let copied = || if own.is_some_and(|own| on.copies && kinds::slanted(&all_rows[own].at)) { Self::copied(on, block, rows) } else { None };
        // Copies of a mark run the same way.
        let way = sight.filter(|_| !level && known.is_none()).and_then(|sight| sight.prints.along_of(kind));
        let marks = Marks { on, way, copied: &copied, all: marks, rows: rows_around, ink, face, stacked, plain, known, found };
        let read = if level { Self::read_level(&marks, rows, scale) } else { Self::read_along(&marks, &placed, scale) }?;
        let slope = read.turn.as_ref().filter(|_| level).map_or(0.0, |askew| askew.turn.slope());
        // Copies of a mark are beside each other as rows of a text are, but no text is set by them.
        let held = if repeated && !level { None } else { halopdf_edit::text::scanned_anchor(cos, page, block, slope).ok().flatten() };
        let held = held.unwrap_or(Anchor::Left);
        if let Some(sight) = sight {
            // The next line of the page is likely set in it too.
            read.rows.iter().filter(|row| row.own_face).filter_map(|row| row.face.as_ref()).for_each(|face| sight.remember(face));
        }
        Ok(ScanText { held, ..read })
    }

    /// Where the characters of the mark `rows`, paragraph `block`'s, are along it, as another of its kind shows it that is easier to read.
    fn copied(on: &On, block: usize, rows: &[Vec<halopdf_edit::text::OcrWord>]) -> Option<Places> {
        let sight = on.sight?;
        let text: Vec<char> = rows.iter().flatten().flat_map(|w| w.text.chars()).collect();
        let own = sight.rows.iter().find(|row| row.block == block)?.at;
        let kin = sight.rows.iter().filter(|row| row.block != block && row.whole && kinds::alike(&row.at, &own));
        let like = |row: &&sight::SeenRow| {
            let other: Vec<char> = row.text.chars().filter(|c| !c.is_whitespace()).collect();
            let same = kept(&other, &text).iter().flatten().count();
            same >= COMMON && 10 * same >= 7 * text.len()
        };
        let words = |row: &sight::SeenRow| halopdf_edit::text::ocr_words(on.cos, on.page, row.block).ok().flatten();
        let covers = |row: &sight::SeenRow| sight.rows.iter().filter(|other| other.block != row.block && other.at.overlaps(&row.at)).count();
        let places = |rows: &[Vec<halopdf_edit::text::OcrWord>]| {
            let print = sight.prints.of(rows)?.ok()?;
            print.rows.first().map(|row| row.places.clone()).filter(|places| !places.is_empty())
        };
        // One that was read already first, then the one the least lies on.
        let mut found: Vec<_> = kin.filter(like).filter_map(|row| Some((row.block, words(row)?, covers(row)))).collect();
        found.sort_by_key(|(_, rows, covers)| (places(rows).is_none(), *covers));
        found.into_iter().take(COPIES).find_map(|(other, rows, _)| {
            let there = places(&rows).or_else(|| {
                let on = On { copies: false, ..*on };
                let _ = Self::of_words(&on, Some(other), rows.clone(), None, &std::cell::Cell::new(true));
                places(&rows)
            })?;
            places_in(&there, &text)
        })
    }

    /// The phrase whose rows run across the page as it is shown, or nearly so.
    fn read_level(marks: &Marks, rows: &[Vec<halopdf_edit::text::OcrWord>], mut scale: f64) -> Result<ScanText, Unread> {
        let info = marks.on.info;
        let boxes = || rows.iter().flatten().map(|w| view_box(info, w.rect));
        let view = boxes().reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]).ok_or(Unread::NoScan)?;
        let line = boxes().map(|b| b[3] - b[1]).fold(0.0, f64::max);
        let (width, height) = (f64::from(info.width), f64::from(info.height));
        let (top, bottom) = ((view[1] - 2.2 * line).max(0.0), (view[3] + 2.2 * line).min(height));
        // The rest of the page to the right is there for the text to grow into.
        let left = (view[0] - 3.5 * line).max(0.0);
        let pixels = (width - left) * (bottom - top) * scale * scale;
        if pixels > MAX_PIXELS {
            scale *= (MAX_PIXELS / pixels).sqrt();
        }
        let whole = |v: f64, max: f64| v.clamp(0.0, max.max(0.0)) as u32;
        let (page_w, page_h) = ((width * scale).round(), (height * scale).round());
        let (x0, y0) = (whole((left * scale).floor(), page_w), whole((top * scale).floor(), page_h));
        let (x1, y1) = (whole(page_w, page_w), whole((bottom * scale).ceil(), page_h));
        let part = marks.on.part(scale, [x0, y0, x1, y1]).ok_or(Unread::NoScan)?;
        let picture = Picture { w: part.w, h: part.h, px: (0..part.px.len()).map(|i| part.colour(i)).collect() };
        let corner = [i64::from(x0), i64::from(y0)];
        let boxed = rows
            .iter()
            .map(|row| {
                let place = |w: &halopdf_edit::text::OcrWord| {
                    let b = view_box(info, w.rect);
                    let (x, y) = (corner[0] as f64, corner[1] as f64);
                    (w.text.clone(), [b[0] * scale - x, b[1] * scale - y, b[2] * scale - x, b[3] * scale - y], w.joined)
                };
                row.iter().map(place).collect()
            })
            .collect::<Vec<BoxedRow>>();
        let repeats = marks.look(scale);
        let around = (repeats.as_ref(), marks);
        if let Some(slope) = marks.known.and_then(|print| print.slope) {
            return Self::of_askew(info, scale, corner, (slope, picture), &boxed, around).ok_or(Unread::Unclear);
        }
        let level = Self::of_picture(info.clone(), scale, corner, None, picture, &boxed, around);
        level.unwrap_or_else(|askew| Self::of_askew(info, scale, corner, askew, &boxed, around)).ok_or(Unread::Unclear)
    }

    /// The phrase whose rows run any other way: it is read, and changed, on a strip of the page turned so that they are level.
    fn read_along(marks: &Marks, rows: &[PlacedRow], mut scale: f64) -> Result<ScanText, Unread> {
        let info = marks.on.info;
        let size = [f64::from(info.width), f64::from(info.height)];
        let mut along = strip::settled(strip::way(rows).ok_or(Unread::Curved)?);
        let mut own = Strip::of(rows, along, size, scale).ok_or(Unread::NoScan)?;
        let pixels = (own.size.0 * own.size.1) as f64;
        if pixels > MAX_PIXELS {
            scale *= (MAX_PIXELS / pixels).sqrt();
            own = Strip::of(rows, along, size, scale).ok_or(Unread::NoScan)?;
        }
        let whole = size.map(|v| (v * scale).round() as usize);
        let [x0, y0, x1, y1] = own.reach((whole[0], whole[1]));
        // From a whole square on, so that the pictures laid over the page are cut along the same lines.
        let reach = [x0 - x0 % PATCH_CELL, y0 - y0 % PATCH_CELL, x1, y1];
        let scan = marks.on.part(scale, reach.map(|v| v as u32)).ok_or(Unread::NoScan)?;
        let corner = [reach[0] as i64, reach[1] as i64];
        if let Some(known) = marks.known.and_then(|print| print.along).or(marks.way).filter(|known| *known != along) {
            along = known;
            own = Strip::of(rows, along, size, scale).ok_or(Unread::NoScan)?;
        }
        let mut turn = own.turn(corner);
        let mut picture = turn.strip(&scan, own.size);
        // The ink says more exactly how the line runs than its text layer does.
        let rows_on = |own: &Strip| Lies { corner, turn: Some(own.turn(corner)), wide: own.size.0, scale }.rows(&marks.rows);
        let falls = if marks.known.is_some() || marks.way.is_some() {
            0.0
        } else {
            fall(&picture, &own.rows, SLOPE_STEP, (&rows_on(&own), marks.ink), false)
        };
        let quarter = along[0] == 0.0 || along[1] == 0.0;
        if marks.known.is_none() && (falls.abs() > MAX_SLOPE || !quarter) {
            along = strip::turned(along, falls);
            if falls != 0.0 {
                own = Strip::of(rows, along, size, scale).ok_or(Unread::NoScan)?;
                picture = own.turn(corner).strip(&scan, own.size);
            }
            let falls = fall(&picture, &own.rows, FINE_STEP, (&rows_on(&own), marks.ink), true);
            if falls != 0.0 {
                along = strip::turned(along, falls);
                own = Strip::of(rows, along, size, scale).ok_or(Unread::NoScan)?;
                picture = own.turn(corner).strip(&scan, own.size);
            }
            turn = own.turn(corner);
        }
        let repeats = marks.look(scale);
        let lies = Lies { corner, turn: Some(turn), wide: picture.w, scale };
        let elsewhere = |at: &[usize], light: [f32; 3]| lies.seen(repeats.as_ref(), at, light);
        let elsewhere: Option<layers::Elsewhere> = if repeats.is_some() { Some(&elsewhere) } else { None };
        let (face, faces) = (marks.face.clone(), marks.faces());
        let around = Around {
            rows: lies.rows(&marks.rows),
            ink: marks.ink,
            copied: Some(marks.copied),
            elsewhere,
            face,
            faces,
            stacked: marks.stacked,
            plain: Some(marks.plain),
        };
        let mut made = Self::rows_of(&picture, &own.rows, None, &around, marks.known.map(|print| &print.rows[..]));
        // Its letters say best how it runs, once they are known. The better one of both is taken.
        let falls = made.as_ref().map_or(0.0, |(made, _)| made.falls);
        if marks.known.is_none() && marks.way.is_none() && falls != 0.0 {
            let turned = strip::turned(along, falls);
            if let Some(exact) = Strip::of(rows, turned, size, scale) {
                let (turn_exact, level) = (exact.turn(corner), exact.turn(corner).strip(&scan, exact.size));
                let lies = Lies { corner, turn: Some(turn_exact), wide: level.w, scale };
                let elsewhere = |at: &[usize], light: [f32; 3]| lies.seen(repeats.as_ref(), at, light);
                let elsewhere: Option<layers::Elsewhere> = if repeats.is_some() { Some(&elsewhere) } else { None };
                let face = marks.face.clone().or_else(|| made.as_ref()?.0.rows.first()?.face.clone());
                let around = Around {
                    rows: lies.rows(&marks.rows),
                    ink: marks.ink,
                    copied: Some(marks.copied),
                    elsewhere,
                    face,
                    faces: marks.faces(),
                    stacked: marks.stacked,
                    plain: Some(marks.plain),
                };
                let again = Self::rows_of(&level, &exact.rows, None, &around, None);
                let score = |made: &Option<(Made, Vec<RowPrint>)>| {
                    made.as_ref().map_or(0.0, |(_, rows)| rows.iter().filter_map(|row| row.fit.as_ref()).map(|fit| fit.score).sum::<f64>())
                };
                if score(&again) > score(&made) {
                    (made, turn, picture, along) = (again, turn_exact, level, turned);
                }
            }
        }
        let (Made { rows: set, own: covered, clean, taken, mixes, .. }, print) = made.ok_or(Unread::Unclear)?;
        marks.found.replace(Print { along: Some(along), slope: None, rows: print });
        let read = ScanText {
            info: info.clone(),
            scale,
            corner,
            turn: Some(Askew { turn, scan }),
            frame: None,
            stacked: false,
            page: picture,
            clean,
            own: covered,
            taken,
            mixes,
            rows: set,
            held: Anchor::Left,
            stale: None,
        };
        let read = ScanText { stacked: marks.stacked, ..read };
        let first = read.rows.first().ok_or(Unread::Unclear)?;
        let start = first.chars.first().map_or(0.0, |o| o.pen[0]);
        let origin = read.place(start, first.base - TOP * first.em.down);
        let end = read.rows.iter().filter_map(|row| Some(row.chars.last()?.pen[0] + read.advance(row, row.chars.last()?.c))).fold(start, f64::max);
        let last = read.rows.last().ok_or(Unread::Unclear)?;
        let high = last.base + BOTTOM * last.em.down - first.base + TOP * first.em.down;
        let frame = Tilted { origin, along, down: [-along[1], along[0]], size: [(end - start) / scale, high / scale] };
        Ok(ScanText { frame: Some(frame), ..read })
    }

    /// The phrase on a page scanned askew, read with the page made level.
    fn of_askew(
        info: &PageInfo,
        scale: f64,
        corner: [i64; 2],
        (slope, scan): (f64, Picture),
        boxed: &[BoxedRow],
        around: (Option<&Repeats>, &Marks),
    ) -> Option<ScanText> {
        // The longest line says best how the page lies.
        let longest = |rows: &[BoxedRow]| rows.iter().map(slant::around).max_by(|a, b| (a[2] - a[0]).total_cmp(&(b[2] - b[0])));
        let long = longest(boxed)?;
        let level = |slope: f64| {
            let turn = Turn::new(slope, [0.5 * (long[0] + long[2]), 0.5 * (long[1] + long[3])]);
            (turn, boxed.iter().map(|row| turn.boxes(row)).collect::<Vec<BoxedRow>>(), turn.levelled(&scan))
        };
        // Nearly level, it shows more exactly how far from level it was.
        let (mut turn, mut rows, mut page) = level(slope);
        let mut exact = slope;
        if around.1.known.is_none() {
            let others = Lies { corner, turn: Some(turn), wide: page.w, scale }.rows(&around.1.rows);
            exact = slope + fall(&page, &rows, FINE_STEP, (&others, around.1.ink), false);
            (turn, rows, page) = level(exact);
        }
        around.1.found.replace(Print { slope: Some(exact), ..Print::default() });
        Self::of_picture(info.clone(), scale, corner, Some(Askew { turn, scan: Scan::of(&scan) }), page, &rows, around).ok().flatten()
    }

    /// The phrase on `page`, or how much its lines fall when it has to be made level first.
    fn of_picture(
        info: PageInfo,
        scale: f64,
        corner: [i64; 2],
        turn: Option<Askew>,
        page: Picture,
        boxed: &[BoxedRow],
        (repeats, marks): (Option<&Repeats>, &Marks),
    ) -> Result<Option<ScanText>, (f64, Picture)> {
        let mut slopes = Vec::with_capacity(boxed.len());
        let lies = Lies { corner, turn: turn.as_ref().map(|askew| askew.turn), wide: page.w, scale };
        let elsewhere = |at: &[usize], light: [f32; 3]| lies.seen(repeats, at, light);
        let elsewhere: Option<layers::Elsewhere> = if repeats.is_some() { Some(&elsewhere) } else { None };
        let (face, faces) = (marks.face.clone(), marks.faces());
        let around = Around {
            rows: lies.rows(&marks.rows),
            ink: marks.ink,
            copied: Some(marks.copied),
            elsewhere,
            face,
            faces,
            stacked: false,
            plain: Some(marks.plain),
        };
        let read = Self::rows_of(&page, boxed, Some(&mut slopes), &around, marks.known.map(|print| &print.rows[..]));
        // The longest line that is askew says how much.
        if let Some((_, slope)) = slopes.into_iter().filter(|(_, slope)| slope.abs() > MAX_SLOPE).max_by(|a, b| f64::total_cmp(&a.0, &b.0)) {
            return if turn.is_some() { Ok(None) } else { Err((slope, page)) };
        }
        let whole = |(made, print): (Made, Vec<RowPrint>)| {
            marks.found.borrow_mut().rows = print;
            let Made { rows, own, clean, taken, mixes, .. } = made;
            ScanText { info, scale, corner, turn, frame: None, stacked: false, page, clean, own, taken, mixes, rows, held: Anchor::Left, stale: None }
        };
        Ok(read.map(whole))
    }

    /// The rows of a phrase, and how each is printed. `slopes`: how wide each row looked at is and how much it falls; one that is
    /// askew is the last that is. Without it they are known to be level. `known`: how they were found to be printed before.
    fn rows_of(
        page: &Picture,
        boxed: &[BoxedRow],
        mut slopes: Option<&mut Vec<(f64, f64)>>,
        around: &Around,
        known: Option<&[RowPrint]>,
    ) -> Option<(Made, Vec<RowPrint>)> {
        let mut own = vec![false; page.px.len()];
        let mut clean = page.clone();
        let mut rows = Vec::with_capacity(boxed.len());
        let mut prints = Vec::with_capacity(boxed.len());
        let mut like: Option<Arc<Face>> = around.face.clone();
        let mut mixes = Vec::new();
        let mut falls: (f64, f64) = (0.0, 0.0);
        let least = if slopes.is_some() { MIN_CONTRAST } else { FAINT_CONTRAST };
        for (index, row) in boxed.iter().enumerate() {
            let known = known.and_then(|known| known.get(index));
            // Each row comes off what the rows before it left. What crosses it is told from it close to it only.
            let area = Area::around(slant::around(row), (page.w, page.h));
            let part = area.of(&clean);
            let (near, boxes) = (area.near(around), area.boxes(row));
            let crossed = inks_of(&part, &boxes, &near).and_then(|layers| {
                let drawn = known.and_then(|print| print.told.as_ref()).map(|(sketch, colours)| drawn(sketch, colours, &part));
                let (lifted, mix) = layers.split(drawn)?;
                Some((layers, lifted, mix))
            });
            if let Some(plain) = around.plain.filter(|_| crossed.is_some()) {
                plain.set(false);
            }
            // What crosses it may have been changed since.
            let known = known.filter(|print| print.crossed == crossed.is_some());
            let row = if crossed.is_some() { &boxes } else { row };
            let line = slant::around(row);
            let (layers, lifted, mix) = match crossed {
                Some((layers, lifted, mix)) => (Some(layers), lifted, Some(mix)),
                None => (None, lift(&clean, line.map(|v| v as f32), least)?, None),
            };
            // The boxes of recognized words are level even where the page was scanned askew.
            if let Some(slopes) = slopes.as_mut().filter(|_| known.is_none()) {
                let falls = if short(row) { 0.0 } else { slope(&lifted.ink, line, SLOPE_STEP) };
                slopes.push((line[2] - line[0], falls));
                if falls.abs() > MAX_SLOPE {
                    return None;
                }
            }
            let seen = measure(&lifted.ink, row, known.map_or(OFF, |print| print.off))?;
            let new = RowPrint { off: OFF, crossed: mix.is_some(), ..RowPrint::default() };
            let told = Found { lifted, mix, seen, print: known.cloned().unwrap_or(new) };
            let mut found = match (known, &layers) {
                (Some(_), _) => told,
                (None, Some(layers)) => {
                    // The letters of a mark are often made to look otherwise: it runs along a slant, or is lighter than what it crosses.
                    let strong = |ink: kinds::Ink| pixels::length(ink.taken);
                    let lighter = |ink| around.rows.iter().filter_map(|row| row.ink).any(|o| strong(o) > 1.3 * strong(ink));
                    let mark = slopes.is_none() || around.ink.is_some_and(lighter);
                    told.looked_for(layers, row, like.as_ref(), (around, mark))
                }
                (None, None) => {
                    let among = match around.face {
                        Some(_) => Among::This,
                        None if around.stacked => Among::Stacked,
                        None if slopes.is_none() => Among::Dressed,
                        None => Among::All,
                    };
                    if slopes.is_some() {
                        let fit = fit::fit(&told.line(), like.as_ref(), (&around.faces, among), false);
                        Found { print: RowPrint { fit, ..told.print }, ..told }
                    } else {
                        told.fitted(row, like.as_ref(), (&around.faces, among), false)
                    }
                }
            };
            let crossed = found.mix.is_some();
            let ink = found.line();
            let long = line[2] - line[0];
            if slopes.is_none() && known.is_none() && long > falls.0 {
                // Of a few letters their level strokes tell, if anything.
                let by_letters = found.print.fit.as_ref().filter(|fit| fit.score >= GOOD).and_then(|fit| fit::falls(&ink, fit));
                let still = by_letters.unwrap_or_else(|| slope_between(ink.ink, line, MAX_OUT / STEEPEST, true));
                // Less than this from one end to the other isn't seen, and the text layer is never out by more than that.
                falls = (long, if (still * long).abs() > 0.25 && still.abs() < MAX_OUT { still } else { 0.0 });
            }
            let set = match &found.print.fit {
                Some(fit) if fit.score >= GOOD => {
                    // What crosses a line makes it look a little less like its typeface.
                    let (row, look) = by_face(&found.lifted, &found.seen.0, fit, crossed && fit.score >= CROSSED, found.print.look.as_ref(), None);
                    like = Some(fit.face.clone());
                    found.print.look = Some(look);
                    row
                }
                // Where other ink crosses the row, only its own is read.
                other => {
                    let alone = crossed.then(|| alone_on_white(&found.lifted.ink));
                    let high = line[3] - line[1];
                    let picture = alone.as_ref().unwrap_or(&clean);
                    let read = |known: Option<&CharBoxes>| by_reading(picture, &found.lifted, &ink, line, other.as_ref(), (known, crossed));
                    let as_copied = || {
                        let place =
                            |(c, [from, to]): (char, [f64; 2])| (c, [line[0] + from * high, line[1], line[0] + to * high, line[3]].map(|v| v as f32));
                        let boxes: CharBoxes = around.copied?()?.into_iter().map(place).collect();
                        read(Some(&boxes))
                    };
                    let (row, chars) = read(found.print.chars.as_ref()).or_else(as_copied)?;
                    let along = |v: f32| (f64::from(v) - line[0]) / high;
                    found.print.places = chars.iter().map(|(c, b)| (*c, [along(b[0]), along(b[2])])).collect();
                    found.print.chars = Some(chars);
                    row
                }
            };
            let set = match around.ink.filter(|_| crossed) {
                Some(ink) => set.in_ink(ink.taken),
                None => set,
            };
            let Found { lifted, mix, print, .. } = found;
            if let Some(mix) = mix {
                area.put(&lifted.own, &mut own, |a, b| *a |= b);
                area.put(&lifted.clean, &mut clean.px, |a, b| *a = *b);
                rows.push(set.moved(area.corner()));
                mixes.push(mix.at(area.0, 0.5 * (line[1] + line[3])));
            } else {
                own.iter_mut().zip(&lifted.own).for_each(|(a, b)| *a |= b);
                clean.px = lifted.clean;
                rows.push(set);
            }
            prints.push(print);
        }
        // Set again as it was, a letter gives the same sums.
        let mut taken = vec![[0.0f32; 3]; page.px.len()];
        for letter in rows.iter().flat_map(|row| &row.chars).filter_map(|old| old.letter.as_ref()) {
            copy(letter, 0, 0, [1.0; 3], &mut |x, y, amount| {
                if let Some(slot) = usize::try_from(y * page.w as i64 + x).ok().and_then(|at| taken.get_mut(at)) {
                    *slot = [slot[0] + amount[0], slot[1] + amount[1], slot[2] + amount[2]];
                }
            });
        }
        Some((Made { rows, own, clean, taken, mixes, falls: falls.1 }, prints))
    }

    /// Whether the phrase is a plain level one that nothing crosses: a draft that can't be set on the scan can go over a cover then.
    /// Any other has to be refused ([`Unread::NoLetter`]).
    pub fn is_plain(&self) -> bool {
        self.frame.is_none() && self.mixes.is_empty()
    }

    /// Set `draft` over the scan. `None` when a letter in it is neither in the scan nor in any
    /// typeface at hand.
    pub fn compose(&self, draft: &str) -> Option<SetText> {
        if draft.chars().count() > MAX_CHARS {
            return None;
        }
        let rows = self.assign(draft);
        if rows.len() > MAX_ROWS {
            return None;
        }
        let mut taken = vec![[0.0f32; 3]; self.clean.px.len()];
        let mut changed = self.own.clone();
        let mut out = SetText {
            patch: ScanPatch { width: 0, height: 0, rgb: Arc::from([]), matrix: [0.0; 6] },
            rect: [0.0; 4],
            words: Vec::new(),
            frame: self.frame.unwrap_or_default(),
            chars: Vec::new(),
            rows: Vec::new(),
        };
        let lead = if rows.len() == 1 { self.lead(draft) } else { 0.0 };
        for (index, range) in rows.iter().enumerate() {
            let line = self.set_row(index, draft, range.clone(), lead, &mut |x, y, amount| {
                let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else { return };
                if x < self.clean.w
                    && let Some(slot) = taken.get_mut(y * self.clean.w + x)
                {
                    *slot = [slot[0] + amount[0], slot[1] + amount[1], slot[2] + amount[2]];
                    if amount.iter().any(|v| v.abs() > 0.5 / 255.0)
                        && let Some(c) = changed.get_mut(y * self.clean.w + x)
                    {
                        *c = true;
                    }
                }
            })?;
            self.report(self.row(index)?.0, draft.get(range.clone())?, &line, &mut out);
        }
        (out.patch, out.rect) = self.patch(&taken, changed)?;
        Some(out)
    }

    /// The draft's rows, as byte ranges. A draft without line breaks keeps the phrase's rows: each
    /// new word goes on the row of the word before it.
    fn assign(&self, draft: &str) -> Vec<Range<usize>> {
        let mut rows = Vec::new();
        let mut start = 0;
        for (i, c) in draft.char_indices().filter(|(_, c)| *c == '\n') {
            rows.push(start..i);
            start = i + c.len_utf8();
        }
        rows.push(start..draft.len());
        if rows.len() > 1 || self.rows.len() < 2 {
            return rows;
        }
        // One long line: break it where the phrase's rows began.
        let mut old = Vec::new();
        let mut row_of = Vec::new();
        for (i, row) in self.rows.iter().enumerate() {
            if i > 0 {
                old.push(' ');
                row_of.push(i - 1);
            }
            old.extend(row.chars.iter().map(|o| o.c));
            row_of.extend(std::iter::repeat_n(i, row.chars.len()));
        }
        let new: Vec<char> = draft.chars().collect();
        let stays = kept(&old, &new);
        rows.clear();
        rows.push(0..draft.len());
        let mut current = 0;
        let mut word_start = 0;
        for ((at, c), stay) in draft.char_indices().zip(&stays) {
            if c == ' ' {
                word_start = at + 1;
                continue;
            }
            let Some(row) = stay.and_then(|i| row_of.get(i)) else { continue };
            if *row > current && word_start > 0 {
                for _ in current..*row {
                    if let Some(last) = rows.last_mut() {
                        let end = last.end;
                        last.end = word_start.saturating_sub(1).max(last.start);
                        rows.push(word_start..end);
                    }
                }
                current = *row;
            }
        }
        rows
    }

    /// Row `index` of the phrase, or where a row after its last one goes.
    fn row(&self, index: usize) -> Option<(&Row, f64, &[Old])> {
        if let Some(row) = self.rows.get(index) {
            return Some((row, row.base, &row.chars));
        }
        let last = self.rows.last()?;
        let pitch = match self.rows.len().checked_sub(2).and_then(|i| self.rows.get(i)) {
            Some(before) if last.base - before.base > 0.5 * last.em.down => last.base - before.base,
            _ => 1.25 * last.em.down,
        };
        Some((last, last.base + pitch * (index + 1 - self.rows.len()) as f64, &[]))
    }

    /// How much further left than it did the only row starts when it says `draft`, so that a number still ends, and a heading
    /// has its middle, where it did.
    fn lead(&self, draft: &str) -> f64 {
        let [row] = self.rows.as_slice() else { return 0.0 };
        let Some(end) = row.chars.last().map(|last| last.pen[0] + self.advance(row, last.c)) else { return 0.0 };
        // How much further it ends than it did, when it starts `lead` further left.
        let over = |lead: f64| {
            let line = self.set_row(0, draft, 0..draft.len(), lead, &mut |_, _, _| ())?;
            Some(line.chars.last().map_or(line.first, |c| c[1]) - end)
        };
        match self.held {
            Anchor::Left => 0.0,
            Anchor::Middle => 0.5 * over(0.0).unwrap_or(0.0),
            Anchor::Right => {
                let mut lead = 0.0;
                // Kept letters move by whole pixels: once more puts those at the end where they were.
                for _ in 0..3 {
                    match over(lead) {
                        Some(more) if more.abs() > 0.01 => lead += more,
                        _ => break,
                    }
                }
                lead
            }
        }
    }

    /// Row `index` with the part `range` of `draft` for its text, `lead` further left than it starts: where its characters
    /// are. `put` gets its ink.
    fn set_row(&self, index: usize, draft: &str, range: Range<usize>, lead: f64, put: &mut dyn FnMut(i64, i64, [f32; 3])) -> Option<Placed> {
        let (row, base, old) = self.row(index)?;
        let text = draft.get(range.clone())?;
        let new: Vec<char> = text.chars().collect();
        let was: Vec<char> = old.iter().map(|o| o.c).collect();
        let stays = kept(&was, &new);
        let first = old.first().or_else(|| self.rows.last().and_then(|r| r.chars.first())).map_or(0.0, |o| o.pen[0]) - lead;
        let mut pen = first;
        // How far the letters kept last were moved, when the next old one goes on from them.
        let mut run: Option<(usize, i64)> = None;
        let mut line = Placed { chars: Vec::new(), base, first, start: range.start, apart: Vec::new() };
        // What crosses the row is under its letters: those that stay aren't moved when as many square ones take the place of others.
        let cells = if self.is_plain() { vec![None; new.len()] } else { cells(&was, &new, &stays) };
        for (i, c) in new.iter().enumerate() {
            let same = stays.get(i).copied().flatten().and_then(|k| Some((k, old.get(k)?)));
            let goes_on = same.is_some_and(|(k, _)| run.is_some_and(|(last, _)| last + 1 == k));
            let joins_next = same.is_some_and(|(k, _)| stays.get(i + 1).copied().flatten() == Some(k + 1));
            let next_width = |k: usize| old.get(k + 1).map(|next| next.pen[0] - old[k].pen[0]);
            if let Some((k, was)) = same
                && (goes_on || joins_next || (pen - was.pen[0]).abs() < MAX_SLIP)
            {
                let moved = match run {
                    Some((_, moved)) if goes_on => moved,
                    _ => (pen - was.pen[0]).round() as i64,
                };
                pen = was.pen[0] + moved as f64;
                if let Some(letter) = &was.letter {
                    copy(letter, moved, 0, [1.0; 3], put);
                }
                if was.apart {
                    line.apart.push(i);
                }
                let wide = next_width(k).unwrap_or_else(|| self.advance(row, *c));
                line.chars.push([pen, pen + wide]);
                pen += wide;
                run = Some((k, moved));
                continue;
            }
            if let Some((k, was)) = cells.get(i).copied().flatten().and_then(|k| Some((k, old.get(k)?))) {
                let moved = run.map_or_else(|| (pen - was.pen[0]).round() as i64, |(_, moved)| moved);
                let from = was.pen[0] + moved as f64;
                self.new_letter(row, *c, [from, nearby_base(old, from, base)], put)?;
                pen = from + next_width(k).unwrap_or_else(|| self.advance(row, *c));
                line.chars.push([from, pen]);
                run = Some((k, moved));
                continue;
            }
            run = None;
            if !c.is_whitespace() {
                self.new_letter(row, *c, [pen, nearby_base(old, pen, base)], put)?;
            }
            let wide = self.advance(row, *c);
            line.chars.push([pen, pen + wide]);
            pen += wide;
        }
        Some(line)
    }

    /// How far `c` moves the pen in `row`.
    fn advance(&self, row: &Row, c: char) -> f64 {
        if c == ' ' {
            return row.space;
        }
        if let Some(wide) = row.width_of(c) {
            return wide;
        }
        let own = || row.chars.iter().zip(row.chars.iter().skip(1)).find(|(a, _)| a.c == c).map(|(a, b)| b.pen[0] - a.pen[0]);
        if let Some(glyph) = row.face.as_ref().and_then(|f| f.glyph(c)) {
            let drawn = glyph.width * row.em_of(c).across + row.tracking;
            return if row.sure { drawn } else { own().unwrap_or(drawn) };
        }
        // As wide as the scan's own, or an average letter.
        let own = own();
        own.unwrap_or(if is_cjk(c) { row.em.across } else { 0.55 * row.em.across })
    }

    /// Put a letter that isn't kept where it was: a copy of one in the phrase, or drawn.
    fn new_letter(&self, row: &Row, c: char, at: [f64; 2], put: &mut dyn FnMut(i64, i64, [f32; 3])) -> Option<()> {
        let glyph = row.face.as_ref().and_then(|f| f.glyph(c));
        let slip = |l: &Letter| {
            let off = |k: usize| (at[k] - l.pen[k]) - (at[k] - l.pen[k]).round();
            off(0).abs().max(off(1).abs())
        };
        let here = row.colour_at(at[0]);
        let place = |letter: &Letter, put: &mut dyn FnMut(i64, i64, [f32; 3])| {
            // As dark as its new neighbours, not as where it was.
            let tint = match letter.tone.colour() {
                Some(there) => [0, 1, 2].map(|c| if there[c].abs() > 0.05 { (here[c] / there[c]).clamp(0.6, 1.6) } else { 1.0 }),
                None => [1.0; 3],
            };
            copy(letter, (at[0] - letter.pen[0]).round() as i64, (at[1] - letter.pen[1]).round() as i64, tint, put);
        };
        // A row in another size lends no letters.
        let alike = |r: &&Row| (r.em.down / row.em.down - 1.0).abs() < 0.03 && r.colour.iter().zip(&row.colour).all(|(a, b)| (a - b).abs() < 0.08);
        let copies = self
            .rows
            .iter()
            .filter(alike)
            .flat_map(|r| &r.chars)
            .filter_map(|o| o.letter.as_ref())
            .filter(|l| l.c == c && (l.clean || glyph.is_none()));
        let copies: Vec<&Letter> = copies.collect();
        let lent = || row.lent.iter().filter(|l| l.c == c);
        // Where other ink crosses the row, a letter may be there in part only: another of the same has more ink then.
        let most = copies.iter().copied().chain(lent()).map(Letter::amount).fold(0.0, f32::max);
        let whole = |l: &&Letter| self.mixes.is_empty() || l.amount() >= IN_PART * most;
        let best = copies.into_iter().filter(whole).min_by(|a, b| slip(a).total_cmp(&slip(b)));
        // Among other ink, and on a line turned level, a letter in the line's own typeface is drawn as well as it is copied, and
        // just where it belongs.
        let most = if self.is_plain() || !row.own_face { MAX_SLIP.max(0.02 * row.em.across) } else { EXACT_SLIP };
        if let Some(letter) = best
            && (slip(letter) <= most || glyph.is_none() || row.foreign())
        {
            place(letter, put);
            return Some(());
        }
        if let Some(letter) = lent().filter(whole).min_by(|a, b| slip(a).total_cmp(&slip(b))) {
            place(letter, put);
            return Some(());
        }
        let glyph = faces::thickened(glyph.as_ref()?, row.weight);
        for (channel, colour) in here.into_iter().enumerate() {
            let drawn = row.lens.stamp(channel, &glyph, row.em_of(c), at);
            for (y, line) in drawn.ink.v.chunks(drawn.ink.w.max(1)).enumerate() {
                for (x, v) in line.iter().enumerate().filter(|(_, v)| **v > 0.0) {
                    let mut amount = [0.0; 3];
                    amount[channel] = colour * v;
                    put(drawn.x + x as i64, drawn.y + y as i64, amount);
                }
            }
        }
        Some(())
    }

    /// Note where a set row's characters and words are.
    fn report(&self, row: &Row, text: &str, line: &Placed, out: &mut SetText) {
        let (base, start, index) = (line.base, line.start, out.rows.len());
        let view = |x: f64, y: f64| self.place(x, y);
        let (top, bottom) = (base - TOP * row.em.down, base + BOTTOM * row.em.down);
        // In the coordinates of the row, in which it is level, or in the page's.
        let at = |x: f64, y: f64| self.frame.map_or_else(|| view(x, y), |frame| frame.own(view(x, y)));
        // On a page scanned askew the row climbs or falls between its top and its bottom.
        let last = line.chars.last().map_or(line.first, |[_, end]| *end);
        let [high, low] = [top, bottom].map(|y| [line.first, last].map(|x| at(x, y)[1]));
        out.rows.push([high[0].min(high[1]), low[0].max(low[1]), at(line.first, top)[0]]);
        for ((i, c), [x0, x1]) in text.char_indices().zip(&line.chars) {
            // As large as on a level page, about the middle of where it is.
            let middle = at(0.5 * (x0 + x1), 0.5 * (top + bottom));
            let half = [0.5 * (x1 - x0) / self.scale, 0.5 * (bottom - top) / self.scale];
            let rect = [middle[0] - half[0], middle[1] - half[1], middle[0] + half[0], middle[1] + half[1]];
            out.chars.push(SetChar { range: start + i..start + i + c.len_utf8(), row: index, rect });
        }
        // The words, where their ink starts and ends, and whether a space comes before them.
        let mut words: Vec<(String, [f64; 2], bool)> = Vec::new();
        let (mut open, mut spaced) = (false, false);
        for (i, (c, [x0, x1])) in text.chars().zip(&line.chars).enumerate() {
            if c.is_whitespace() {
                (open, spaced) = (false, true);
                continue;
            }
            // The letter's ink, no further than its advance: an "f" that leans into the space after it
            // would leave the words too close to tell apart.
            let ink = row.face.as_ref().and_then(|f| f.glyph(c)).filter(|g| !g.contours.is_empty());
            let (l, r) = ink.map_or((*x0, *x1), |g| (x0.max(x0 + g.bbox[0] * row.em.across), x1.min(x0 + g.bbox[2] * row.em.across)));
            match words.last_mut() {
                // Two words the text runs together are still two on the page.
                Some((text, [_, right], _)) if open && !line.apart.contains(&i) => {
                    text.push(c);
                    *right = right.max(r);
                }
                _ => {
                    words.push((c.to_string(), [l, r], std::mem::take(&mut spaced)));
                    open = true;
                }
            }
        }
        // A space is read back as one when the words are far enough apart, which the letters of a face
        // that is only like the row's may not leave them.
        for k in 1..words.len() {
            let [before, after] = [words[k - 1].1, words[k].1];
            let short = 0.5 * (SPACE * row.em.down - (after[0] - before[1]));
            if words[k].2 && short > 0.0 {
                let half = |[l, r]: [f64; 2]| 0.5 * (r - l).max(0.0);
                words[k - 1].1[1] -= short.min(half(before));
                words[k].1[0] += short.min(half(after));
            }
        }
        for (text, [x0, x1], _) in words {
            // The box around its ink, which is what a text layer places a word by.
            let latin = text.chars().all(|c| u32::from(c) < 0x250);
            let (high, low) = match latin {
                true => halopdf_ocr::ink_extent(&text),
                // Across a column letters reach as far to one side of their middle as to the other.
                false if self.stacked => (0.88, -0.12),
                false => (0.8, -0.2),
            };
            let at = |x: f64, up: f64| {
                let [x, y] = view(x, base - up * row.em.down);
                self.info.view_to_user_f64(x, y)
            };
            let (mut origin, mut right, mut top) = (at(x0, low), at(x1, low), at(x0, high));
            if self.stacked {
                // The text layer has a column as a level word in a high box.
                (origin, right, top) = (at(x1, low), at(x1, high), at(x0, low));
            }
            let across = [right[0] - origin[0], right[1] - origin[1]];
            let up = [top[0] - origin[0], top[1] - origin[1]];
            out.words.push(PlacedWord { text, origin, across, up, confidence: None, source: "edit".into() });
        }
    }

    /// Where a point of the pictures is in view space.
    fn place(&self, x: f64, y: f64) -> [f64; 2] {
        let [x, y] = self.turn.as_ref().map_or([x, y], |askew| askew.turn.askew([x, y]));
        [(x + self.corner[0] as f64) / self.scale, (y + self.corner[1] as f64) / self.scale]
    }

    /// The page with the ink `taken` off the paper where it is `changed`, as it was scanned.
    fn changed(&self, taken: &[[f32; 3]], mut changed: Vec<bool>) -> Changed {
        let mut px = self.page.px.clone();
        // At each height the one of the nearest row.
        let nearest = |y: usize| self.mixes.iter().min_by(|a, b| a.off(y).total_cmp(&b.off(y)));
        let mixes: Vec<Option<&Mix>> = if self.mixes.is_empty() { Vec::new() } else { (0..self.page.h).map(nearest).collect() };
        let mut other = vec![false; if self.frame.is_some() { px.len() } else { 0 }];
        for (i, page) in px.iter_mut().enumerate().filter(|(i, _)| changed[*i]) {
            let (clean, taken) = (self.clean.px[i], taken[i]);
            // Ink that stays where it was looks as it did, on the grain of the paper it was on.
            if (0..3).all(|c| (self.taken[i][c] - taken[c]).abs() < STAYS) {
                continue;
            }
            if let Some(other) = other.get_mut(i) {
                *other = true;
            }
            let laid = mixes.get(i / self.page.w).copied().flatten();
            let laid = laid.map_or_else(|| [0, 1, 2].map(|c| clean[c] - taken[c]), |mix| mix.laid([i % self.page.w, i / self.page.w], clean, taken));
            *page = laid.map(|v| v.clamp(0.0, 1.0));
        }
        // Of a slanted line only the letters that change are turned back.
        if other.contains(&true) {
            changed = other;
        }
        let (w, h) = (self.page.w, self.page.h);
        let Some(Askew { turn, scan }) = &self.turn else { return Changed { at: [0, 0, w, h], px, touched: changed, size: (w, h) } };
        let Some(own) = around(&changed, w) else { return Changed { at: [0; 4], px: Vec::new(), touched: Vec::new(), size: (0, 0) } };
        let size = (scan.w, scan.h);
        let at = turn.reach(own, 3.0, size);
        let (px, mut touched) = turn.turned_back(at, own, scan, [&self.page, &Picture { px, ..self.page }], &changed);
        if !touched.contains(&true) {
            // The words are as they were: the picture shows the scan where they are.
            for i in changed.iter().enumerate().filter(|(_, changed)| **changed).map(|(i, _)| i) {
                let [x, y] = turn.askew([(i % w) as f64 + 0.5, (i / w) as f64 + 0.5]);
                let within = at[0] as f64 <= x && x < at[2] as f64 && at[1] as f64 <= y && y < at[3] as f64;
                let place = (y - at[1] as f64).max(0.0) as usize * (at[2] - at[0]) + (x - at[0] as f64).max(0.0) as usize;
                if let Some(touched) = touched.get_mut(place).filter(|_| within) {
                    *touched = true;
                }
            }
        }
        Changed { at, px, touched, size }
    }

    /// The changed part of the page as a picture, and its box in view space.
    fn patch(&self, taken: &[[f32; 3]], changed: Vec<bool>) -> Option<(ScanPatch, [f64; 4])> {
        let Changed { at, px, touched, size: (w, h) } = self.changed(taken, changed);
        let wide = at[2] - at[0];
        let own = around(&touched, wide).map(|own| [own[0] + at[0], own[1] + at[1], own[2] + at[0], own[3] + at[1]]);
        // What shows an earlier change shows this one, or the scan.
        let corner = self.corner.map(|v| v.max(0) as usize);
        let on_scan = |(x, y): (usize, usize)| Some((x.checked_sub(corner[0])?, y.checked_sub(corner[1])?)).filter(|(x, y)| *x < w && *y < h);
        let stale: Vec<(usize, usize)> = self.stale.iter().flat_map(Stale::points).filter_map(on_scan).collect();
        let all = stale.iter().map(|(x, y)| [*x, *y, x + 1, y + 1]).chain(own);
        // One pixel of the page around it, so nothing at its edge differs from the page.
        let b = all.reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])?;
        let mut b = [b[0].saturating_sub(1), b[1].saturating_sub(1), (b[2] + 1).min(w), (b[3] + 1).min(h)];
        // The box around a slanted line is mostly not the line's: the page shows there.
        let slanted = self.frame.is_some_and(|frame| frame.along[0] != 0.0 && frame.along[1] != 0.0);
        if slanted {
            (b[0], b[1]) = (b[0] - b[0] % PATCH_CELL, b[1] - b[1] % PATCH_CELL);
        }
        let inside = |x: usize, y: usize| (at[0]..at[2]).contains(&x) && (at[1]..at[3]).contains(&y);
        let place = |x: usize, y: usize| (y - at[1]) * wide + x - at[0];
        let colour = |x: usize, y: usize| match &self.turn {
            Some(askew) if !inside(x, y) => slant::Pixels::colour(&askew.scan, y * w + x),
            _ => px[place(x, y)],
        };
        let channels = if slanted { 4 } else { 3 };
        let mut rgb = Vec::with_capacity((b[2] - b[0]) * (b[3] - b[1]) * channels);
        for y in b[1]..b[3] {
            for x in b[0]..b[2] {
                rgb.extend(colour(x, y).map(|v| (v * 255.0).round() as u8));
                rgb.resize(rgb.len() + channels - 3, 0);
            }
        }
        if slanted {
            // It shows where something changed, and a pixel around that.
            let touched = touched.iter().enumerate().filter(|(_, t)| **t).map(|(i, _)| (i % wide + at[0], i / wide + at[1]));
            for (x, y) in touched.chain(stale) {
                for y in y.saturating_sub(1).max(b[1])..(y + 2).min(b[3]) {
                    for x in x.saturating_sub(1).max(b[0])..(x + 2).min(b[2]) {
                        rgb[((y - b[1]) * (b[2] - b[0]) + x - b[0]) * 4 + 3] = 255;
                    }
                }
            }
        }
        let view = |x: usize, y: usize| [(x as i64 + self.corner[0]) as f64 / self.scale, (y as i64 + self.corner[1]) as f64 / self.scale];
        let (tl, br) = (view(b[0], b[1]), view(b[2], b[3]));
        let user = |x: f64, y: f64| self.info.view_to_user_f64(x, y);
        let (origin, right, top) = (user(tl[0], br[1]), user(br[0], br[1]), user(tl[0], tl[1]));
        let matrix = [right[0] - origin[0], right[1] - origin[1], top[0] - origin[0], top[1] - origin[1], origin[0], origin[1]];
        let patch = ScanPatch { width: (b[2] - b[0]) as u32, height: (b[3] - b[1]) as u32, rgb: rgb.into(), matrix };
        Some((patch, [tl[0], tl[1], br[0], br[1]]))
    }
}

/// A pixel whose ink takes as much from the paper as before, but for how exactly that is added up, keeps the colour it had.
const STAYS: f32 = 1e-5;

/// Where the characters of a row that says `text` are along it, by those of one of its kind, `there`: both start at their first.
fn places_in(there: &Places, text: &[char]) -> Option<Places> {
    let chars: Vec<char> = there.iter().map(|(c, _)| *c).collect();
    let same = kept(&chars, text);
    let (first, at) = same.iter().enumerate().find_map(|(k, at)| Some((k, (*at)?)))?;
    let usual = middle(there.iter().map(|(_, [from, to])| to - from).collect()).unwrap_or(1.0);
    let start = if (first, at) == (0, 0) { 0.0 } else { there[at].1[0] - first as f64 * usual };
    Some(same.iter().zip(text).filter_map(|(at, c)| Some((*c, there[(*at)?].1.map(|v| v - start)))).collect())
}

/// Whether a row has too few letters for their feet to say which way it runs: their shapes would.
fn short(row: &BoxedRow) -> bool {
    row.iter().map(|(text, ..)| text.chars().count()).sum::<usize>() < 4
}

/// What is known of the page around a phrase besides its picture.
struct Around<'a> {
    /// Where its other rows are on that, and what the phrase itself takes from the paper, when that is known.
    rows: Vec<Beside>,
    ink: Option<kinds::Ink>,
    /// Where its characters are along it, as a copy of it shows ([`ScanText::copied`]).
    copied: Option<&'a dyn Fn() -> Option<Places>>,
    /// What a mark is like where other ink is over it here.
    elsewhere: Option<layers::Elsewhere<'a>>,
    /// The typeface the phrase is thought to be set in, when it is only read to lend its letters to another.
    face: Option<Arc<Face>>,
    /// Those other lines of the page are set in.
    faces: Vec<Arc<Face>>,
    /// Its letters stand one under the other.
    stacked: bool,
    /// Made false when something crosses it.
    plain: Option<&'a std::cell::Cell<bool>>,
}

/// The page a phrase is on, its other rows, and the marks that cross the phrase and are there more than once.
struct Marks<'a> {
    on: &'a On<'a>,
    /// Which way others of its kind run.
    way: Option<[f64; 2]>,
    copied: &'a dyn Fn() -> Option<Places>,
    rows: Vec<Beside>,
    ink: Option<kinds::Ink>,
    all: Vec<Vec<Tilted>>,
    face: Option<Arc<Face>>,
    stacked: bool,
    /// Whether nothing crosses the phrase, as far as is known yet.
    plain: &'a std::cell::Cell<bool>,
    /// How it was found to be printed before, and how it is now found to be.
    known: Option<&'a Print>,
    found: &'a std::cell::RefCell<Print>,
}

impl<'a> Marks<'a> {
    /// The marks as they are at `scale`, when there are any.
    fn look(&self, scale: f64) -> Option<Repeats<'a>> {
        let sight = self.on.sight.filter(|sight| sight.scale == scale && !self.all.is_empty())?;
        Some(Repeats::new(sight, &self.all))
    }

    /// The typefaces lines of the page are set in, as far as they are known.
    fn faces(&self) -> Vec<Arc<Face>> {
        self.on.sight.map(Sight::faces).unwrap_or_default()
    }
}

/// How the picture a phrase is read on, `wide` pixels wide, lies on the page.
struct Lies {
    corner: [i64; 2],
    turn: Option<Turn>,
    wide: usize,
    scale: f64,
}

impl Lies {
    /// Where `rows`, places on the page as it is seen, are on the picture.
    fn rows(&self, rows: &[Beside]) -> Vec<Beside> {
        let place = |[x, y]: [f64; 2]| {
            let p = [x * self.scale - self.corner[0] as f64, y * self.scale - self.corner[1] as f64];
            self.turn.map_or(p, |turn| turn.level(p))
        };
        rows.iter().map(|row| Beside { at: row.at.mapped(place), ..*row }).collect()
    }

    /// What `repeats` shows of a mark at the pixels `at` of the picture ([`layers::Elsewhere`]).
    fn seen(&self, repeats: Option<&Repeats>, at: &[usize], light: [f32; 3]) -> Vec<Option<[f32; 3]>> {
        let Some(repeats) = repeats else { return vec![None; at.len()] };
        let place = |i: &usize| {
            let p = [(i % self.wide) as f64 + 0.5, (i / self.wide) as f64 + 0.5];
            let [x, y] = self.turn.map_or(p, |turn| turn.askew(p));
            [x + self.corner[0] as f64, y + self.corner[1] as f64]
        };
        repeats.seen(&at.iter().map(place).collect::<Vec<_>>(), light)
    }
}

/// A phrase's rows made out: which pixels their ink covers, the page without it, what it took from the paper, and how it goes
/// with other ink that crosses it.
struct Made {
    rows: Vec<Row>,
    own: Vec<bool>,
    clean: Picture,
    taken: Vec<[f32; 3]>,
    mixes: Vec<Mix>,
    /// How much its longest row still falls, down to across, when that shows.
    falls: f64,
}

/// The part of a page `w` pixels wide and `h` high that a row and what crosses it are told apart on: its box, and the page's size.
struct Area([usize; 4], (usize, usize));

impl Area {
    /// Around the row at `line`.
    fn around(line: [f64; 4], (w, h): (usize, usize)) -> Area {
        let high = line[3] - line[1];
        Area(grown(line.map(|v| v as f32), 3.0 * high as f32, 1.6 * high as f32, w, h), (w, h))
    }

    fn corner(&self) -> [usize; 2] {
        [self.0[0], self.0[1]]
    }

    fn size(&self) -> (usize, usize) {
        (self.0[2] - self.0[0], self.0[3] - self.0[1])
    }

    fn of(&self, page: &Picture) -> Picture {
        let [x0, y0, x1, y1] = self.0;
        Picture { w: x1 - x0, h: y1 - y0, px: (y0..y1).flat_map(|y| page.px[y * page.w + x0..y * page.w + x1].iter().copied()).collect() }
    }

    fn boxes(&self, row: &BoxedRow) -> BoxedRow {
        let [x, y] = self.corner().map(|v| v as f64);
        row.iter().map(|(text, at, joined)| (text.clone(), [at[0] - x, at[1] - y, at[2] - x, at[3] - y], *joined)).collect()
    }

    /// What is around the row, on the part.
    fn near<'a>(&'a self, around: &'a Around) -> Near<'a> {
        let [x, y] = self.corner().map(|v| v as f64);
        let all = Tilted::level(self.0.map(|v| v as f64));
        let moved = |row: &Beside| Beside { at: row.at.mapped(|p| [p[0] - x, p[1] - y]), ..*row };
        let rows = around.rows.iter().filter(|row| row.at.overlaps(&all)).map(moved).collect();
        Near { rows, ink: around.ink, elsewhere: around.elsewhere, area: self }
    }

    /// Give each pixel of `page` on the part what is `part`'s there.
    fn put<T>(&self, part: &[T], page: &mut [T], give: impl Fn(&mut T, &T)) {
        let ([x0, y0, ..], (wide, _)) = (self.0, self.1);
        for (y, row) in part.chunks(self.size().0.max(1)).enumerate() {
            if let Some(to) = page.get_mut((y0 + y) * wide + x0..) {
                to.iter_mut().zip(row).for_each(|(a, b)| give(a, b));
            }
        }
    }
}

/// The other rows around a row, and what other copies of a mark show, on the part of the page around it.
struct Near<'a> {
    rows: Vec<Beside>,
    ink: Option<kinds::Ink>,
    elsewhere: Option<layers::Elsewhere<'a>>,
    area: &'a Area,
}

/// The inks around `row` on `part`. `None` when there is only its own.
fn inks_of<'a>(part: &'a Picture, row: &BoxedRow, near: &Near) -> Option<Layers<'a>> {
    let line = slant::around(row).map(|v| v as f32);
    let cells = row.iter().flat_map(|(text, at, _)| {
        let n = text.chars().count().max(1);
        let wide = (at[2] - at[0]) / n as f64;
        (0..n).map(move |k| [at[0] + wide * k as f64, at[0] + wide * (k + 1) as f64].map(|v| v as f32))
    });
    let mut layers = Layers::of(part, line, &cells.collect::<Vec<_>>(), (&near.rows, near.ink))?;
    if let Some(elsewhere) = near.elsewhere {
        let ([x0, y0], (w, _), (wide, _)) = (near.area.corner(), near.area.size(), near.area.1);
        let on_page = |at: &[usize], light: [f32; 3]| elsewhere(&at.iter().map(|i| (y0 + i / w) * wide + x0 + i % w).collect::<Vec<_>>(), light);
        layers.look_elsewhere(&on_page);
    }
    Some(layers)
}

fn drawn<'a>(sketch: &Sketch, colours: &'a Colours, page: &Picture) -> layers::Drawn<'a> {
    layers::Drawn { taken: sketch.drawn(page.w, page.h), solid: sketch.solid, colours }
}

/// How alike a row and its typeface have to be still, once its ink is told by that, when they were nearly the same before.
const SURELY: f64 = 0.96;

/// A row's ink, its words and their top and bottom there, and what is known of its print.
struct Found {
    lifted: Lifted,
    mix: Option<Mix>,
    seen: (Vec<Word>, f64, f64),
    print: RowPrint,
}

impl Found {
    fn line(&self) -> Line<'_> {
        Line { ink: &self.lifted.ink, words: &self.seen.0, top: self.seen.1, bottom: self.seen.2 }
    }

    /// The row's typeface, when other ink crosses it. Drawn in its typeface, the row says how much of each pixel is its ink, and so
    /// what the other ink is there. Better told from that, its ink shows the typeface better in turn.
    fn looked_for(self, layers: &Layers, row: &BoxedRow, like: Option<&Arc<Face>>, (around, mark): (&Around, bool)) -> Found {
        let faces = &around.faces[..];
        let among = if around.face.is_some() {
            Among::This
        } else if around.stacked {
            Among::Stacked
        } else {
            Among::Usual
        };
        let mut found = self.fitted(row, like, (faces, among), layers.worn).told_better(layers, row);
        let score = |found: &Found| found.print.fit.as_ref().map_or(0.0, |fit| fit.score);
        // On a page with worn marks there are many rows whose typeface isn't here: the usual ones aren't gone through once more.
        let (again, least) = if layers.worn { (Among::Rest { all: score(&found) >= LIKELY, dressed: mark }, 0.012) } else { (Among::Dressed, 0.004) };
        if among == Among::Usual && score(&found) < CLOSE && again != (Among::Rest { all: false, dressed: false }) {
            // It may be a face that is seldom used, or made to look otherwise.
            let like = found.print.fit.as_ref().map(|fit| &fit.face);
            let fit = fit::fit(&found.line(), like, (faces, again), layers.worn);
            if fit.as_ref().is_some_and(|fit| fit.score > score(&found) + least) {
                found = Found { print: RowPrint { fit, ..found.print }, ..found }.told_better(layers, row);
            }
        }
        found
    }

    /// The row's typeface as its ink shows it now. A part of a letter that isn't in the text, such as one the edge of the page cuts
    /// off, can be right beside the row: then its first or last word isn't as wide as its ink.
    fn fitted(self, row: &BoxedRow, like: Option<&Arc<Face>>, faces: (&[Arc<Face>], Among), roughly: bool) -> Found {
        let fit = fit::fit(&self.line(), like, faces, roughly);
        let found = Found { print: RowPrint { fit, ..self.print }, ..self };
        let Some(tight) = measure(&found.lifted.ink, row, HARDLY_OFF) else { return found };
        let ends = |seen: &(Vec<Word>, f64, f64)| Some([seen.0.first()?.left, seen.0.last()?.right]);
        let high = found.seen.2 - found.seen.1;
        if ends(&found.seen).zip(ends(&tight)).is_none_or(|(a, b)| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.12 * high)) {
            return found;
        }
        let fit = fit::fit(&Line { ink: &found.lifted.ink, words: &tight.0, top: tight.1, bottom: tight.2 }, like, faces, roughly);
        let score = |fit: &Option<Fit>| fit.as_ref().map_or(0.0, |fit| fit.score);
        if score(&fit) <= score(&found.print.fit) + 0.004 {
            return found;
        }
        Found { seen: tight, print: RowPrint { fit, off: HARDLY_OFF, ..found.print }, ..found }
    }

    /// The row with its ink told from the others' by how it is drawn. Only a typeface that is the row's own says so: strokes of one
    /// that is merely like it leave a rim of the old letters.
    fn told_better(self, layers: &Layers, row: &BoxedRow) -> Found {
        // Worn marks are what most of the rows of a page are where there are any, and hardly ever is their typeface here.
        let (nearly, least) = (if layers.worn { GOOD } else { NEARLY }, if layers.mixed { CROSSED } else { GOOD });
        let mut better: Option<Found> = None;
        let mut lens: Option<Lens> = None;
        for _ in 0..2 {
            let now = better.as_ref().unwrap_or(&self);
            let (Some(fit), Some(mix)) = (now.print.fit.as_ref().filter(|fit| fit.score >= nearly), &now.mix) else { break };
            let (set, look) = by_face(&now.lifted, &now.seen.0, fit, true, None, lens.as_ref());
            let Some(sketch) = set.sketch() else { break };
            let colours = mix.colours().clone();
            let drawn = layers::Drawn { taken: sketch.drawn(now.lifted.ink.w, now.lifted.ink.h), solid: sketch.solid, colours: &colours };
            let Some((lifted, mix)) = layers.split(Some(drawn)) else { break };
            let Some(seen) = measure(&lifted.ink, row, now.print.off) else { break };
            let again = fit::again(&Line { ink: &lifted.ink, words: &seen.0, top: seen.1, bottom: seen.2 }, fit);
            // When the typeface is surely the row's own, what is drawn is the better one of two that look much the same.
            let enough = if fit.score >= CLOSE { SURELY } else { fit.score };
            let Some(again) = again.filter(|again| again.score >= enough) else { break };
            let gain = again.score - fit.score;
            let print = RowPrint { told: Some((sketch, colours)), fit: Some(again), ..now.print.clone() };
            better = Some(Found { lifted, mix: Some(mix), seen, print });
            lens = Some(look.0);
            if gain < 0.0005 {
                break;
            }
        }
        better.filter(|better| better.print.fit.as_ref().is_some_and(|fit| fit.score >= least)).unwrap_or(self)
    }
}

/// A line's ink by itself, black on white.
fn alone_on_white(ink: &Field) -> Picture {
    Picture { w: ink.w, h: ink.h, px: ink.v.iter().map(|v| [1.0 - 0.9 * v.clamp(0.0, 1.0); 3]).collect() }
}

/// How far a row reaches above and below its baseline (ems).
const TOP: f64 = 0.93;
const BOTTOM: f64 = 0.24;

/// What a draft changes of the page.
struct Changed {
    /// The box of the scan's pixels looked at: left, top, right, bottom.
    at: [usize; 4],
    /// The page there, and which of these pixels aren't the scan's any more.
    px: Vec<[f32; 3]>,
    touched: Vec<bool>,
    /// How wide and high the scan is.
    size: (usize, usize),
}

/// The box around what is set in rows of `w`.
fn around(set: &[bool], w: usize) -> Option<[usize; 4]> {
    let mut b = [usize::MAX, usize::MAX, 0, 0];
    for i in set.iter().enumerate().filter(|(_, c)| **c).map(|(i, _)| i) {
        let (x, y) = (i % w, i / w);
        b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
    }
    (b[2] > b[0] && b[3] > b[1]).then_some(b)
}

/// How much the longest of `rows` falls on `page`, which is nearly level.
fn fall(page: &Picture, rows: &[BoxedRow], step: f64, (others, ink): (&[Beside], Option<kinds::Ink>), between: bool) -> f64 {
    let around = Around { rows: others.to_vec(), ink, copied: None, elsewhere: None, face: None, faces: Vec::new(), stacked: false, plain: None };
    let wide = |row: &BoxedRow| slant::around(row)[2] - slant::around(row)[0];
    let long = rows.iter().max_by(|a, b| wide(a).total_cmp(&wide(b)));
    let long = long.filter(|row| !short(row));
    let lifted = long.and_then(|row| Some((slant::around(row), ink_of(page, row, &around)?)));
    lifted.map_or(0.0, |(long, (ink, corner))| {
        let [x, y] = corner.map(|v| v as f64);
        slope_between(&ink, [long[0] - x, long[1] - y, long[2] - x, long[3] - y], step, between)
    })
}

/// The ink of `row` alone, and where the part of `page` it is on starts.
fn ink_of(page: &Picture, row: &BoxedRow, around: &Around) -> Option<(Field, [usize; 2])> {
    let area = Area::around(slant::around(row), (page.w, page.h));
    let (part, row) = (area.of(page), area.boxes(row));
    let crossed = inks_of(&part, &row, &area.near(around)).and_then(|layers| layers.split(None));
    let ink = crossed.map(|(lifted, _)| lifted.ink).or_else(|| Some(lift(&part, slant::around(&row).map(|v| v as f32), FAINT_CONTRAST)?.ink))?;
    Some((ink, area.corner()))
}

/// Where a row's characters start and end across.
struct Placed {
    chars: Vec<[f64; 2]>,
    base: f64,
    /// Where the row starts across, and in the draft.
    first: f64,
    start: usize,
    /// Which characters start a word of the scan without a space before them.
    apart: Vec<usize>,
}

/// The baseline of the letter nearest `x`: a scanned line isn't perfectly level.
fn nearby_base(old: &[Old], x: f64, base: f64) -> f64 {
    let near = old.iter().filter(|o| o.letter.is_some()).min_by(|a, b| (a.pen[0] - x).abs().total_cmp(&(b.pen[0] - x).abs()));
    near.map_or(base, |o| o.pen[1])
}

fn copy(letter: &Letter, dx: i64, dy: i64, tint: [f32; 3], put: &mut dyn FnMut(i64, i64, [f32; 3])) {
    for (y, line) in letter.taken.chunks(letter.w.max(1)).enumerate() {
        for (x, v) in line.iter().enumerate().filter(|(_, v)| **v != [0.0; 3]) {
            put(letter.x + dx + x as i64, letter.y + dy + y as i64, [v[0] * tint[0], v[1] * tint[1], v[2] * tint[2]]);
        }
    }
}

/// Note each letter's own colour, where `ink` is stronger than `from`. `all` is what the whole row's
/// ink takes: where letters meet, a letter's own share says nothing of the colour.
fn tone(chars: &mut [Old], ink: &[Field; 3], all: &[[f32; 3]], from: f32) {
    for letter in chars.iter_mut().filter_map(|o| o.letter.as_mut()) {
        let mut tone = Tone::default();
        for (i, _) in letter.taken.iter().enumerate().filter(|(_, t)| **t != [0.0; 3]) {
            let (x, y) = (letter.x + (i % letter.w.max(1)) as i64, letter.y + (i / letter.w.max(1)) as i64);
            let v = [0, 1, 2].map(|c: usize| ink[c].at(x, y));
            let at = usize::try_from(y * ink[0].w as i64 + x).ok();
            if v.iter().any(|v| *v > from)
                && let Some(taken) = at.and_then(|at| all.get(at))
            {
                tone.note(*taken, v);
            }
        }
        letter.tone = tone;
    }
}

/// The score from which the typeface of a line that other ink crosses is taken for its own.
const CROSSED: f64 = 0.955;
/// The score from which a line's typeface is thought to be the one, when other ink that crosses it is in the way yet.
const NEARLY: f64 = 0.8;
/// The score from which one that is like the line's, but not its own, says that its own may be among those seldom used.
const LIKELY: f64 = 0.9;

impl Row {
    /// The row on a page of which the picture it was found on starts at `corner`.
    fn moved(mut self, corner: [usize; 2]) -> Row {
        let [x, y] = corner.map(|v| v as f64);
        self.base += y;
        for old in &mut self.chars {
            old.pen = [old.pen[0] + x, old.pen[1] + y];
            if let Some(letter) = &mut old.letter {
                letter.pen = [letter.pen[0] + x, letter.pen[1] + y];
                (letter.x, letter.y) = (letter.x + corner[0] as i64, letter.y + corner[1] as i64);
            }
        }
        self
    }

    /// The row, whose ink takes `ink` from the paper where nothing crosses it: what is left of another colour on its letters isn't theirs.
    fn in_ink(mut self, ink: [f32; 3]) -> Row {
        let other = |colour: [f32; 3]| layers::hue(colour, ink) < layers::SAME;
        for letter in self.chars.iter_mut().filter_map(|old| old.letter.as_mut()) {
            if letter.tone.colour().is_some_and(other) {
                letter.tone = Tone::default();
            }
        }
        if other(self.colour) {
            let much = pixels::length(self.colour) / pixels::length(ink).max(1e-3);
            self.colour = ink.map(|v| v * much);
        }
        self
    }

    /// Its letters drawn in its typeface.
    fn sketch(&self) -> Option<Sketch> {
        let letters = self.chars.iter().filter(|o| o.letter.is_some()).map(|old| (old.c, old.pen, self.em_of(old.c), self.colour_at(old.pen[0])));
        Some(Sketch { face: self.face.clone()?, weight: self.weight, lens: self.lens, letters: letters.collect(), solid: self.colour })
    }

    /// The colour ink has at `x`: that of the letters around it, the nearest the most.
    fn colour_at(&self, x: f64) -> [f32; 3] {
        let reach = 4.0 * self.em.across.max(1.0);
        let mut near = Tone::default();
        for letter in self.chars.iter().filter_map(|o| o.letter.as_ref()) {
            near.add(letter.tone, (-0.5 * ((letter.pen[0] - x) / reach).powi(2)).exp());
        }
        near.colour().unwrap_or(self.colour)
    }
}

/// Cut a row's ink into letters: `share` says how much of a pixel's ink is each letter's, given
/// the letters of the pixel's word. Columns between words go to the nearer one.
fn cut(lifted: &pixels::Lifted, words: &[Word], pens: &[Vec<[f64; 2]>], share: &dyn Fn(usize, i64, i64) -> Vec<(usize, f32)>) -> Vec<Vec<Letter>> {
    let w = lifted.ink.w.max(1);
    let mut out = Vec::with_capacity(words.len());
    for (index, (word, pens)) in words.iter().zip(pens).enumerate() {
        let start = index.checked_sub(1).and_then(|i| words.get(i)).map_or(0.0, |b| 0.5 * (b.right + word.left)).round().max(0.0) as usize;
        let end = words.get(index + 1).map_or(w as f64, |n| 0.5 * (word.right + n.left)).round().clamp(0.0, w as f64) as usize;
        let mut cells: Vec<Vec<(i64, i64, [f32; 3])>> = vec![Vec::new(); word.chars.len()];
        for (y, row) in lifted.taken.chunks(w).enumerate() {
            for (x, taken) in row.iter().enumerate().take(end).skip(start).filter(|(_, t)| **t != [0.0; 3]) {
                for (k, part) in share(index, x as i64, y as i64) {
                    if let Some(cell) = cells.get_mut(k).filter(|_| part > 0.004) {
                        cell.push((x as i64, y as i64, taken.map(|v| v * part)));
                    }
                }
            }
        }
        let letters = word.chars.iter().zip(cells).zip(pens).map(|((c, cell), pen)| {
            let b =
                cell.iter().fold([i64::MAX, i64::MAX, i64::MIN, i64::MIN], |b, (x, y, _)| [b[0].min(*x), b[1].min(*y), b[2].max(*x), b[3].max(*y)]);
            if cell.is_empty() {
                return Letter { c: *c, x: 0, y: 0, w: 0, taken: Vec::new(), pen: *pen, tone: Tone::default(), clean: true };
            }
            let (width, height) = ((b[2] - b[0] + 1) as usize, (b[3] - b[1] + 1) as usize);
            let mut taken = vec![[0.0; 3]; width * height];
            for (x, y, v) in cell {
                taken[(y - b[1]) as usize * width + (x - b[0]) as usize] = v;
            }
            Letter { c: *c, x: b[0], y: b[1], w: width, taken, pen: *pen, tone: Tone::default(), clean: true }
        });
        out.push(letters.collect());
    }
    out
}

/// A row's letters in reading order, with the spaces between its words.
fn in_order(words: &[Word], letters: Vec<Vec<Letter>>, advance: impl Fn(&Letter) -> f64) -> Vec<Old> {
    let mut out: Vec<Old> = Vec::new();
    for (word, own) in letters.into_iter().zip(words) {
        if !own.joined
            && let Some(last) = out.last().and_then(|o| o.letter.as_ref())
        {
            out.push(Old { c: ' ', pen: [last.pen[0] + advance(last), last.pen[1]], letter: None, apart: false });
        }
        out.extend(word.into_iter().enumerate().map(|(i, l)| Old { c: l.c, pen: l.pen, letter: Some(l), apart: own.joined && i == 0 }));
    }
    out
}

fn middle(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied()
}

/// The usual space in a row, else `ordinary`.
fn usual_space(chars: &[Old], ordinary: f64) -> f64 {
    let gaps = chars.iter().zip(chars.iter().skip(1)).filter(|(a, _)| a.c == ' ').map(|(a, b)| b.pen[0] - a.pen[0]);
    middle(gaps.filter(|g| *g > 0.4 * ordinary && *g < 3.0 * ordinary).collect()).unwrap_or(ordinary)
}

/// The most of a letter's ink that may be under other ink for the letter to be copied elsewhere.
const MAX_HIDDEN: f64 = 0.12;

/// Mark the letters of which too much is under other ink: what is seen of them isn't all theirs.
fn guessed(letters: &mut [Vec<Letter>], lifted: &Lifted) {
    if lifted.hidden.is_empty() {
        return;
    }
    let w = lifted.ink.w;
    for letter in letters.iter_mut().flatten() {
        let (mut all, mut not) = (0.0, 0.0);
        for (i, taken) in letter.taken.iter().enumerate() {
            let (x, y) = (letter.x as usize + i % letter.w.max(1), letter.y as usize + i / letter.w.max(1));
            let amount = f64::from(taken.iter().map(|v| v.abs()).sum::<f32>());
            all += amount;
            not += if lifted.hidden[y * w + x] { amount } else { 0.0 };
        }
        letter.clean &= not <= MAX_HIDDEN * all;
    }
}

/// The most of a letter's ink that may be a neighbour's for the letter to be copied elsewhere.
const MAX_STRANGE: f64 = 0.03;

/// How much of `letter`'s ink isn't surely its own: ink its face has none at, and ink it shares.
fn strange(letter: &Letter, stamp: &faces::Stamp, part: impl Fn(i64, i64) -> f32) -> f64 {
    let (mut all, mut not) = (0.0, 0.0);
    for (i, taken) in letter.taken.iter().enumerate().filter(|(_, t)| **t != [0.0; 3]) {
        let (x, y) = (letter.x + (i % letter.w.max(1)) as i64, letter.y + (i / letter.w.max(1)) as i64);
        let amount = f64::from(taken.iter().map(|v| v.abs()).sum::<f32>());
        all += amount;
        if stamp.ink.at(x - stamp.x, y - stamp.y) < 0.01 || part(x, y) < 0.7 {
            not += amount;
        }
    }
    if all > 0.0 { not / all } else { 0.0 }
}

/// A row whose typeface was found: each letter's ink is what the typeface says is its. `own`: the typeface is the row's own,
/// whatever its ink looks like yet.
/// `known`: how it shows its ink and how letters are drawn, when that was found before; `near`: about how it shows its ink.
fn by_face(
    lifted: &pixels::Lifted,
    words: &[Word],
    fit: &Fit,
    own: bool,
    known: Option<&(Lens, Option<Guise>)>,
    near: Option<&Lens>,
) -> (Row, (Lens, Option<Guise>)) {
    let (w, h) = (lifted.ink.w, lifted.ink.h);
    let glyph = |c: char| fit.face.glyph(c).map(|g| faces::thickened(&g, fit.weight));
    // A little softer than the scan, so the faint edges are shared out too.
    let soft = fit.sigma.map(|s| s + 0.5);
    // Its letters side by side: a large one takes a while to draw.
    let all: Vec<(char, [f64; 2])> =
        words.iter().zip(&fit.pens).flat_map(|(word, pens)| word.chars.iter().copied().zip(pens.iter().copied())).collect();
    let outlines: Vec<Option<GlyphOutline>> = fit::spread(&all, |(c, _)| Some(glyph(*c)));
    let placed: Vec<(&GlyphOutline, [f64; 2])> = outlines.iter().zip(&all).filter_map(|(g, (_, pen))| Some((g.as_ref()?, *pen))).collect();
    let mut soft_stamps = fit::spread(&outlines.iter().zip(&all).collect::<Vec<_>>(), |(g, (_, pen))| {
        Some(g.as_ref().map_or_else(Default::default, |g| stamp(g, fit.em, *pen, soft)))
    })
    .into_iter();
    let stamps: Vec<Vec<faces::Stamp>> =
        words.iter().zip(&fit.pens).map(|(word, pens)| soft_stamps.by_ref().take(word.chars.len().min(pens.len())).collect()).collect();
    let share = |word: usize, x: i64, y: i64| -> Vec<(usize, f32)> {
        let Some(stamps) = stamps.get(word) else { return Vec::new() };
        let parts: Vec<(usize, f32)> = stamps.iter().enumerate().map(|(k, s)| (k, s.ink.at(x - s.x, y - s.y))).filter(|(_, v)| *v > 1e-4).collect();
        let sum: f32 = parts.iter().map(|(_, v)| v).sum();
        if sum > 0.01 {
            return parts.into_iter().map(|(k, v)| (k, v / sum)).collect();
        }
        let away = |s: &faces::Stamp| (s.x - x).max(x - (s.x + s.ink.w as i64 - 1)).max(0);
        stamps.iter().enumerate().filter(|(_, s)| s.ink.w > 0).min_by_key(|(_, s)| away(s)).map(|(k, _)| vec![(k, 1.0)]).unwrap_or_default()
    };
    let mut letters = cut(lifted, words, &fit.pens, &share);
    for ((letters, stamps), index) in letters.iter_mut().zip(&stamps).zip(0..) {
        for (k, (letter, stamp)) in letters.iter_mut().zip(stamps).enumerate() {
            letter.clean =
                strange(letter, stamp, |x, y| share(index, x, y).iter().find(|(i, _)| *i == k).map_or(0.0, |(_, part)| *part)) < MAX_STRANGE;
        }
    }
    guessed(&mut letters, lifted);
    // The colour that, times the drawn ink, comes closest to the scan's.
    let mut lens = known.map_or_else(|| fit::lens(&lifted.taken, (w, h), words, fit, near), |(lens, _)| *lens);
    let measured = lens;
    let drawn = fit::spread(&[0usize, 1, 2], |channel| {
        let mut drawn = Field::new(w, h);
        for (glyph, pen) in &placed {
            let s = lens.stamp(*channel, glyph, fit.em, *pen);
            for (y, line) in s.ink.v.chunks(s.ink.w.max(1)).enumerate() {
                line.iter().enumerate().for_each(|(x, v)| drawn.add(s.x + x as i64, s.y + y as i64, *v));
            }
        }
        Some(drawn)
    });
    let drawn: [Field; 3] = drawn.try_into().unwrap_or_else(|_| [0, 1, 2].map(|_: usize| Field::new(w, h)));
    let mut whole = Tone::default();
    for (i, taken) in lifted.taken.iter().enumerate() {
        whole.note(*taken, [0, 1, 2].map(|c: usize| drawn[c].v[i]));
    }
    let mut colour = whole.colour().unwrap_or_default();
    // A face that is only like the row's looks most like it when it is blurred too much: how soft
    // the ink is, how dark and how thick has to come from the ink itself.
    let guise = known.map_or_else(
        || {
            let cuts = if fit.score < CLOSE && !own { alone(&letters, &lifted.ink) } else { Vec::new() };
            if cuts.is_empty() { None } else { fit::guise(&fit.face, &cuts, fit.em, pixels::blur_of(&lifted.ink)) }
        },
        |(_, guise)| guise.clone(),
    );
    let look = (measured, guise.clone());
    if let Some(guise) = &guise {
        lens = Lens { blur: [[guise.blur; 2]; 3], curve: [1.0; 3], ..lens };
        colour = solid(lifted);
    }
    let advance = |l: &Letter| glyph(l.c).map_or(0.0, |g| g.width) * fit.em.across;
    let chars = in_order(words, letters, advance);
    let space = usual_space(&chars, glyph(' ').map_or(0.27, |g| g.width) * fit.em.across);
    let mut chars = chars;
    if guise.is_some() {
        tone(&mut chars, &[0, 1, 2].map(|_: usize| lifted.ink.clone()), &lifted.taken, 0.8);
    } else {
        tone(&mut chars, &drawn, &lifted.taken, 0.0);
    }
    let base = middle(chars.iter().map(|o| o.pen[1]).collect()).unwrap_or_default();
    let weight = guise.as_ref().map_or(fit.weight, |g| g.weight);
    let row = Row {
        chars,
        em: fit.em,
        guise,
        lens,
        weight,
        face: Some(fit.face.clone()),
        colour,
        sure: true,
        own_face: fit.score >= CLOSE,
        base,
        space,
        tracking: 0.0,
        lent: Vec::new(),
        widths: Widths::default(),
    };
    (row.spaced().measured(), look)
}

/// The character `at` of word `word`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Whose {
    word: usize,
    at: usize,
}

impl Whose {
    /// Which character of `word` it is, when it is one.
    fn of(self, word: usize) -> Option<usize> {
        (self.word == word).then_some(self.at)
    }
}

/// The share of a piece of ink that has to be in one character's columns for all of it to be that one's.
const MOSTLY: f32 = 0.65;

/// Which character each pixel of `line` belongs to where its ink hangs together: slanted letters reach over each other's columns, which
/// `by_column` tells for a word and a column. `None` where a piece is in several alike.
fn undivided(line: &Line, by_column: &dyn Fn(usize, i64) -> Option<usize>) -> Vec<Option<Whose>> {
    let (w, ink) = (line.ink.w.max(1), line.ink);
    let word_at = |x: usize| {
        let ends = line.words.iter().zip(line.words.iter().skip(1)).take_while(|(a, b)| x as f64 + 0.5 > 0.5 * (a.right + b.left));
        ends.count()
    };
    let columns: Vec<Option<Whose>> = (0..w).map(|x| Some(Whose { word: word_at(x), at: by_column(word_at(x), x as i64)? })).collect();
    let mut out: Vec<Option<Whose>> = vec![None; ink.v.len()];
    let mut edge = Vec::new();
    let strong: Vec<bool> = ink.v.iter().map(|v| *v > 0.25).collect();
    let mut divided = vec![false; ink.v.len()];
    for piece in layers::pieces(&strong, w) {
        let mut shares: Vec<(Whose, f32)> = Vec::new();
        for (whose, v) in piece.iter().filter_map(|i| Some((columns[i % w]?, ink.v[*i]))) {
            match shares.iter_mut().find(|(own, _)| *own == whose) {
                Some((_, sum)) => *sum += v,
                None => shares.push((whose, v)),
            }
        }
        let all: f32 = shares.iter().map(|(_, v)| v).sum();
        match shares.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).filter(|(_, v)| *v >= MOSTLY * all) {
            Some((whose, _)) => piece.into_iter().for_each(|i| {
                out[i] = Some(whose);
                edge.push(i);
            }),
            None => piece.into_iter().for_each(|i| divided[i] = true),
        }
    }
    // Its soft edge goes with it.
    for _ in 0..3 {
        let mut next = Vec::new();
        for i in edge {
            for n in [i.checked_sub(1), Some(i + 1), i.checked_sub(w), Some(i + w)].into_iter().flatten() {
                if n < out.len() && out[n].is_none() && !divided[n] {
                    out[n] = out[i];
                    next.push(n);
                }
            }
        }
        edge = next;
    }
    out
}

/// How many of a row's characters the recognition model has to read alike.
const MIN_READ: f64 = 0.7;

/// A row in a typeface nobody here has: the text recognition model says where each character is,
/// and the row is cut between them. `None` when the model doesn't read the row's text there. Gives what it read too; `known` is that
/// when it did before.
fn by_reading(
    page: &Picture,
    lifted: &pixels::Lifted,
    line: &Line,
    at: [f64; 4],
    near: Option<&Fit>,
    (known, crossed): (Option<&CharBoxes>, bool),
) -> Option<(Row, CharBoxes)> {
    let boxes = known.cloned().or_else(|| read_chars(page, at))?;
    let text: Vec<char> = line.words.iter().flat_map(|w| w.chars.iter().copied()).collect();
    let read: Vec<char> = boxes.iter().map(|b| b.0).collect();
    let same = kept(&read, &text);
    if (same.iter().flatten().count() as f64) < MIN_READ * text.len() as f64 || (known.is_none() && bent(line)) {
        return None;
    }
    let columns = profile(line.ink, 0..line.ink.w, 0..line.ink.h, true);
    let amount: Vec<f32> = (0..line.ink.w).map(|x| (0..line.ink.h).map(|y| line.ink.at(x as i64, y as i64)).sum()).collect();
    // The em, from how tall the text's letters are.
    let (high, low) = if text.iter().any(|c| is_cjk(*c)) { (0.86, -0.08) } else { halopdf_ocr::ink_extent(&text.iter().collect::<String>()) };
    let down = (line.bottom - line.top) / (high - low);
    let em = near.map_or(Em { across: down, down }, |f| f.em);
    let base = near.and_then(|f| f.pens.first()?.first()).map_or(line.bottom + low * down, |p| p[1]);
    let mut done = 0;
    let mut cuts: Vec<Vec<f64>> = Vec::with_capacity(line.words.len());
    for word in line.words {
        let centre = |k: usize| same.get(done + k).copied().flatten().and_then(|i| boxes.get(i)).map(|(_, b)| f64::from(0.5 * (b[0] + b[2])));
        let n = word.chars.len();
        let typical = (word.right - word.left) / n.max(1) as f64;
        let mut own = vec![word.left];
        for k in 1..n {
            let guess = match (centre(k - 1), centre(k)) {
                (Some(a), Some(b)) => 0.5 * (a + b),
                (Some(a), None) => a + 0.5 * typical,
                (None, Some(b)) => b - 0.5 * typical,
                (None, None) => word.left + k as f64 * typical,
            };
            // The thinnest ink near there is where one letter ends.
            // Between two narrow ones among wider ones that is close by, or it would be the middle of a 0.
            let reach = match (centre(k - 1), centre(k)) {
                (Some(a), Some(b)) if crossed => (0.25 * (b - a)).clamp(1.0, 0.35 * typical.max(3.0)),
                _ => 0.35 * typical,
            };
            let from = (guess - reach).max(own.last().copied().unwrap_or_default() + 1.0);
            let to = (guess + reach).min(word.right);
            let cost = |x: usize| f64::from(amount.get(x).copied().unwrap_or(0.0)) + 0.4 * ((x as f64 + 0.5 - guess) / typical.max(1.0)).abs();
            let best = (from.max(0.0) as usize..=to.max(0.0) as usize).min_by(|a, b| cost(*a).total_cmp(&cost(*b)));
            own.push(best.map_or(guess, |x| x as f64 + 0.5));
        }
        done += n;
        cuts.push(own);
    }
    let by_column = |word: usize, x: i64| Some(cuts.get(word)?.iter().skip(1).filter(|c| x as f64 + 0.5 > **c).count());
    let whole = if crossed { undivided(line, &by_column) } else { Vec::new() };
    let share = |word: usize, x: i64, y: i64| -> Vec<(usize, f32)> {
        let piece = usize::try_from(y * line.ink.w as i64 + x).ok().and_then(|i| (*whole.get(i)?)?.of(word));
        piece.or_else(|| by_column(word, x)).map(|k| vec![(k, 1.0)]).unwrap_or_default()
    };
    let face = near.map(|f| f.face.clone());
    // A letter's origin is left of its ink by its face's side bearing, or by a usual one.
    let bearing = |c: char| face.as_ref().and_then(|f| f.glyph(c)).map_or(0.06, |g| g.bbox[0]) * em.across;
    let pens: Vec<Vec<[f64; 2]>> = line
        .words
        .iter()
        .zip(&cuts)
        .map(|(word, cuts)| {
            let ends = cuts.iter().skip(1).copied().chain([word.right]);
            let ink = cuts.iter().zip(ends).map(|(from, to)| {
                let inside = from.max(0.0) as usize..(to.max(0.0) as usize).min(columns.len());
                inside.clone().find(|x| columns.get(*x).is_some_and(|v| *v > 0.25)).map_or(*from, |x| x as f64)
            });
            word.chars.iter().zip(ink).map(|(c, x)| [x - bearing(*c), base]).collect()
        })
        .collect();
    let mut letters = cut(lifted, line.words, &pens, &share);
    guessed(&mut letters, lifted);
    let blur = pixels::blur_of(line.ink);
    let cuts = alone(&letters, line.ink);
    let guise = face.as_ref().and_then(|face| fit::guise(face, &cuts, em, blur));
    let base = guise.as_ref().map_or(base, |g| g.base);
    if let (Some(face), Some(guise)) = (&face, &guise) {
        for letter in letters.iter_mut().flatten() {
            // The same ink, with its origin where a letter of the size found has it.
            let bearing = face.glyph(letter.c).map_or(0.06, |g| g.bbox[0]);
            letter.pen = [letter.pen[0] + bearing * (em.across - guise.em(letter.c).across), base];
        }
    }
    let colour = solid(lifted);
    let advance = |l: &Letter| face.as_ref().and_then(|f| f.glyph(l.c)).map_or(0.55, |g| g.width) * em.across;
    let mut chars = in_order(line.words, letters, advance);
    let ink = [0, 1, 2].map(|_: usize| lifted.ink.clone());
    tone(&mut chars, &ink, &lifted.taken, 0.8);
    let space = usual_space(&chars, 0.27 * em.across);
    let row = Row {
        chars,
        em,
        lens: Lens::plain([guise.as_ref().map_or(blur, |g| g.blur); 2]),
        weight: guise.as_ref().map(|g| g.weight).or(near.map(|f| f.weight)).unwrap_or_default(),
        guise,
        face,
        colour,
        sure: false,
        own_face: false,
        base,
        space,
        tracking: 0.0,
        lent: Vec::new(),
        widths: Widths::default(),
    };
    Some((row.spaced().measured(), boxes))
}

/// Which of the letters `was` each of `new` takes the place of, where as many square ones do as were there: between the letters that
/// stay, `stays`.
fn cells(was: &[char], new: &[char], stays: &[Option<usize>]) -> Vec<Option<usize>> {
    let mut out = vec![None; new.len()];
    let (mut from, mut old) = (0, 0);
    for at in 0..=new.len() {
        let end = if at == new.len() { Some(was.len()) } else { stays.get(at).copied().flatten() };
        let Some(end) = end else { continue };
        let square = |all: Option<&[char]>| all.is_some_and(|all| all.iter().all(|c| is_cjk(*c)));
        if end >= old && at - from == end - old && square(new.get(from..at)) && square(was.get(old..end)) {
            (from..at).zip(old..end).for_each(|(i, k)| out[i] = Some(k));
        }
        (from, old) = (at + 1, end + 1);
    }
    out
}

/// How far the middle of a row may be off the line between its ends (heights of the row).
const MAX_BENT: f64 = 0.3;

/// Whether the ink of `line` runs round a curve, as the text around a seal does, which was taken for a level row.
fn bent(line: &Line) -> bool {
    let (Some(first), Some(last)) = (line.words.first(), line.words.last()) else { return false };
    let (from, to, high) = (first.left.max(0.0), last.right.min(line.ink.w as f64), line.bottom - line.top);
    let parts = (((to - from) / high.max(1.0)) as usize).min(40);
    if parts < 5 {
        return false;
    }
    // Where the ink of each stretch as long as the row is high is down the page.
    let at = |k: usize| {
        let x = |k: usize| (from + (to - from) * k as f64 / parts as f64) as usize;
        let rows = (line.top - high).max(0.0) as usize..((line.bottom + high) as usize).min(line.ink.h);
        let ink = rows.map(|y| (y as f64, (x(k)..x(k + 1)).map(|x| f64::from(line.ink.at(x as i64, y as i64))).sum::<f64>()));
        let (sum, all) = ink.fold((0.0, 0.0), |(sum, all), (y, v)| (sum + y * v, all + v));
        (all > 0.0).then(|| (2.0 * (k as f64 + 0.5) / parts as f64 - 1.0, sum / all))
    };
    let points: Vec<(f64, f64)> = (0..parts).filter_map(at).collect();
    // The share of x² - 1/3, which is even over the whole row, in where they are.
    let (both, own) = points.iter().fold((0.0, 0.0), |(both, own), (x, y)| {
        let bow = x * x - 1.0 / 3.0;
        (both + bow * y, own + bow * bow)
    });
    let middle = points.iter().map(|(_, y)| y).sum::<f64>() / points.len().max(1) as f64;
    let mean = points.iter().map(|(x, _)| x * x - 1.0 / 3.0).sum::<f64>() * middle;
    ((both - mean) / own.max(1e-6)).abs() > MAX_BENT * high
}

/// What the strongest of a line's ink takes from the paper.
fn solid(lifted: &pixels::Lifted) -> [f32; 3] {
    let strongest = lifted
        .taken
        .iter()
        .zip(&lifted.ink.v)
        .filter(|(_, v)| **v > 0.8)
        .fold(([0.0f32; 3], 0.0f32), |(s, n), (t, _)| ([s[0] + t[0], s[1] + t[1], s[2] + t[2]], n + 1.0));
    strongest.0.map(|v| v / strongest.1.max(1.0))
}

/// Each letter's ink by itself, with a little room around it.
fn alone(letters: &[Vec<Letter>], ink: &Field) -> Vec<Cut> {
    const ROOM: i64 = 4;
    let cut = |l: &Letter| {
        let mut own = Field::new(l.w + 2 * ROOM as usize, l.taken.len() / l.w.max(1) + 2 * ROOM as usize);
        for (i, _) in l.taken.iter().enumerate().filter(|(_, t)| **t != [0.0; 3]) {
            let (x, y) = ((i % l.w.max(1)) as i64, (i / l.w.max(1)) as i64);
            own.add(x + ROOM, y + ROOM, ink.at(l.x + x, l.y + y));
        }
        Cut { c: l.c, ink: own, y: (l.y - ROOM) as f64 }
    };
    letters.iter().flatten().filter(|l| !l.taken.is_empty()).map(cut).collect()
}

/// Characters and where each is: left, top, right, bottom (pixels).
type CharBoxes = Vec<(char, [f32; 4])>;

/// Where the recognition model sees each character of the line in `at` (pixels of `page`).
fn read_chars(page: &Picture, at: [f64; 4]) -> Option<CharBoxes> {
    let engine = crate::ocr::recognizers(&crate::ocr::OcrSettings { engine: crate::ocr::EngineChoice::Ocrs, ..Default::default() }).ok()?;
    let rgba = page.px.iter().flat_map(|p| [p[0], p[1], p[2], 1.0].map(|v| (v * 255.0).round() as u8)).collect();
    let image = halopdf_ocr::OcrImage::new(page.w as u32, page.h as u32, rgba).ok()?;
    let read = crate::guard(|| engine.primary.char_boxes(&image, at.map(|v| v as f32))).ok()??;
    Some(read.into_iter().filter(|(c, _)| !c.is_whitespace()).collect())
}

#[cfg(test)]
#[path = "scan_text/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "scan_text/tests_along.rs"]
mod tests_along;
