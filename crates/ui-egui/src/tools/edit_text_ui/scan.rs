//! A phrase of a scanned page while it is typed in: the scan with the draft in it, set from the scan's own letters
//! ([`ScanText`]), and where the draft's characters are on the page. The phrase is read once, on a thread; until then
//! nothing is drawn over the page and applying the phrase waits, and a phrase whose letters can't be made out is covered as
//! before, which the user is told as soon as it is known.

use std::ops::Range;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use halopdf_engine::scan_text::{FirstRead, ScanRead, ScanText, SetText, Unread};
use halopdf_engine::{BlockStyle, DraftPreview, Edit, ScanDrawer, TextBlock, TextLine, TextTurn, Tilted};
use halopdf_render::Tile;
use halopdf_ui::primitives::textures::{CachedTexture, Revision, TextureState, TextureStore, TextureStoreOptions};

use super::latest::Latest;
use super::letters::Letters;
use super::{LineEditor, PageXform, Typed};
use crate::canvas::pictures::{AskedPictures, PagePicture, Pixels};

/// The document generation, the page and the paragraph a scan was read for.
pub(super) type ScanKey = (u64, usize, usize);

/// The store of the pictures of drafts: each lives from the first change of its text until the page is drawn with it.
fn store(ctx: &egui::Context) -> TextureStore<ScanKey> {
    TextureStore::in_context(ctx, "pdf-scan-draft", TextureStoreOptions::pages())
}

/// Whether the draft changes nothing but the text, which is what a scan can be redrawn with.
fn plain(ed: &LineEditor) -> bool {
    ed.style() == BlockStyle::default()
}

impl LineEditor {
    /// Whether the paragraph is text recognized on a scan, which the page shows as a picture.
    pub(crate) fn over_scan(&self) -> bool {
        self.source.as_ref().is_some_and(|(block, _)| block.invisible)
    }
}

/// A row of a set draft, in the coordinates [`Placed::frame`] gives.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ScanRow {
    /// Its chars in the draft, without the line break or space it ends at.
    pub(super) chars: Range<usize>,
    pub(super) top: f32,
    pub(super) bottom: f32,
    /// Where its text starts.
    pub(super) left: f32,
    /// The left, right, top and bottom of each of its chars: on a page scanned askew each stands a little higher or lower
    /// than the one before it, and the row's own top and bottom hold them all.
    pub(super) cells: Vec<[f32; 4]>,
}

impl ScanRow {
    /// Where column `column` starts; the end of the text past the last one.
    pub(super) fn x(&self, column: usize) -> f32 {
        self.cells.get(column).map(|c| c[0]).or_else(|| self.cells.last().map(|c| c[1])).unwrap_or(self.left)
    }

    /// The top and bottom of the caret at column `column`: those of the char before it, or of the first.
    pub(super) fn caret(&self, column: usize) -> [f32; 2] {
        self.cells.get(column.saturating_sub(1)).or_else(|| self.cells.last()).map_or([self.top, self.bottom], |c| [c[2], c[3]])
    }

    /// The column nearest `x`.
    fn column(&self, x: f32) -> usize {
        self.cells.iter().position(|c| x < (c[0] + c[1]) / 2.0).unwrap_or(self.cells.len())
    }

    /// The char offset nearest `x`.
    pub(super) fn at(&self, x: f32) -> usize {
        self.chars.start + self.column(x)
    }
}

/// What a draft looks like.
pub(super) enum Picture {
    /// Set in a scan's own letters.
    Scan(Box<SetText>),
    /// In the fonts of the page.
    Letters(Box<DraftPreview>),
}

/// Which characters of a text are those of the text it was a moment ago, by their offsets: the draft on screen can be behind what
/// has been typed, and its letters and the caret stay together until the next one is there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Carried {
    /// As many are the same at the start of the two, and as many at their ends.
    start: usize,
    end: usize,
    was: usize,
    now: usize,
}

impl Carried {
    fn between(was: &str, now: &str) -> Self {
        let lengths = (was.chars().count(), now.chars().count());
        if was == now {
            return Carried { start: lengths.0, end: 0, was: lengths.0, now: lengths.1 };
        }
        let start = was.chars().zip(now.chars()).take_while(|(a, b)| a == b).count();
        let most = lengths.0.min(lengths.1) - start;
        let end = was.chars().rev().zip(now.chars().rev()).take(most).take_while(|(a, b)| a == b).count();
        Carried { start, end, was: lengths.0, now: lengths.1 }
    }

    /// Where offset `at` of the text as it is now was.
    pub(super) fn before(self, at: usize) -> usize {
        Self::follow(at, self.start, self.end, (self.now, self.was))
    }

    /// Where offset `at` of the text as it was is now.
    pub(super) fn since(self, at: usize) -> usize {
        Self::follow(at, self.start, self.end, (self.was, self.now))
    }

    fn follow(at: usize, start: usize, end: usize, (from, to): (usize, usize)) -> usize {
        if at <= start {
            at
        } else if at + end >= from {
            (at + to).saturating_sub(from).max(start)
        } else {
            at.min(to.saturating_sub(end)).max(start)
        }
    }
}

/// A draft set on its page, with its rows by char offset.
pub(super) struct Placed {
    pub(super) draft: String,
    pub(super) picture: Picture,
    pub(super) rows: Vec<ScanRow>,
}

impl Placed {
    /// Whether the draft puts a part of the text past the edge of the page.
    pub(super) fn leaves_page(&self) -> bool {
        matches!(&self.picture, Picture::Letters(preview) if preview.layout.leaves_page())
    }

    /// `draft` set in the scan's letters, or `None` when it can't be.
    pub(super) fn of(reading: &ScanText, draft: &str) -> Option<Arc<Placed>> {
        let set = reading.compose(draft)?;
        let rows = rows_of(&set, draft);
        (!rows.is_empty()).then(|| Arc::new(Placed { draft: draft.to_owned(), picture: Picture::Scan(Box::new(set)), rows }))
    }

    /// How the rows lie in the page's view space. Those of level text have its coordinates.
    pub(super) fn frame(&self) -> Tilted {
        match &self.picture {
            Picture::Scan(set) => set.frame,
            Picture::Letters(preview) => preview.frame,
        }
    }

    /// Where a point given in the coordinates of its rows is in the page's view space.
    pub(super) fn on_page(&self, x: f32, y: f32) -> (f32, f32) {
        let [x, y] = self.frame().point([x, y].map(f64::from)).map(|v| v as f32);
        (x, y)
    }

    /// The coordinates its rows are in of a point of the page's view space.
    pub(super) fn own(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let [x, y] = self.frame().own([x, y].map(f64::from)).map(|v| v as f32);
        (x, y)
    }

    /// Its picture, drawn as `page`, the picture of its page, will show it once it is applied, so that nothing changes on screen
    /// then. Where that can't be drawn, zoomed in very far, it is the scan's own pixels. `size` is the page's, in points, and
    /// `drawer` draws over the scan of it.
    pub(super) fn picture(&self, size: [f32; 2], drawer: Option<&ScanDrawer>, page: PagePicture) -> Option<(egui::ColorImage, Place)> {
        let drawn = match &self.picture {
            Picture::Scan(set) => drawer.and_then(|drawer| drawer.draw(set, page.scale, page.tile)),
            Picture::Letters(preview) => preview.draw(page.scale, page.tile),
        };
        if let Some((tile, drawn)) = drawn {
            return Some((crate::canvas::texture_image([drawn.width as usize, drawn.height as usize], drawn.rgba), Place::Picture(page, tile)));
        }
        let Picture::Scan(set) = &self.picture else { return None };
        let pixels = [set.patch.width as usize, set.patch.height as usize];
        // A patch along a slant is clear where it leaves the page as it is.
        let image = match set.patch.rgb.len().checked_div(pixels[0] * pixels[1]) {
            Some(3) => egui::ColorImage::from_rgb(pixels, &set.patch.rgb),
            Some(4) => egui::ColorImage::from_rgba_unmultiplied(pixels, &set.patch.rgb),
            _ => return None,
        };
        let ([left, top, right, bottom], [w, h]) = (set.rect.map(|v| v as f32), size.map(|v| v.max(1.0)));
        Some((image, Place::Page([left / w, top / h, right / w, bottom / h])))
    }

    /// How the characters of `text`, typed since, go with those of the draft.
    pub(super) fn carried(&self, text: &str) -> Carried {
        Carried::between(&self.draft, text)
    }

    /// The box round the rows, in their coordinates: at least wide enough for a caret to be aimed at.
    pub(super) fn bounds(&self) -> [f32; 4] {
        self.rows.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, row| {
            let (left, right) = (row.x(0), row.x(row.cells.len()).max(row.x(0) + 0.3 * (row.bottom - row.top)));
            [b[0].min(left), b[1].min(row.top), b[2].max(right), b[3].max(row.bottom)]
        })
    }

    /// The row char `offset` is on. Where one row ends and the next starts at the same offset, `line` says which.
    pub(super) fn row_at(&self, offset: usize, line: Option<usize>) -> usize {
        let on = |row: &ScanRow| row.chars.start <= offset && offset <= row.chars.end;
        line.filter(|line| self.rows.get(*line).is_some_and(on))
            .or_else(|| self.rows.iter().rposition(|row| row.chars.start <= offset))
            .unwrap_or_default()
    }

    /// The row nearest `y`.
    pub(super) fn row_near(&self, y: f32) -> usize {
        let away = |row: &ScanRow| ((row.top + row.bottom) / 2.0 - y).abs();
        self.rows.iter().enumerate().min_by(|a, b| away(a.1).total_cmp(&away(b.1))).map_or(0, |(i, _)| i)
    }

    /// Whether the draft lies over other text of the page, which the phrase `source`, one of the page's `lines`, didn't:
    /// what [`halopdf_engine::Document::text_edit_layout`] tells of a draft that isn't over a scan. The boxes of `source` are those
    /// on the page as it is turned by `turn`.
    pub(super) fn runs_over(
        &self,
        info: &halopdf_render::PageInfo,
        turn: TextTurn,
        (source, lines): &(TextBlock, std::sync::Arc<Vec<TextLine>>),
    ) -> bool {
        let upright = |[x0, y0, x1, y1]: [f64; 4]| [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)].map(|v| v as f32);
        if !turn.is_none() {
            return self.runs_over_beside(info, turn, (source, lines));
        }
        let shown = |line: &TextLine| {
            let ([x0, y0], [x1, y1]) = (info.user_to_view_f64(line.rect[0], line.rect[1]), info.user_to_view_f64(line.rect[2], line.rect[3]));
            upright([x0, y0, x1, y1])
        };
        let (own, others): (Vec<_>, Vec<_>) =
            lines.iter().enumerate().filter(|(_, line)| !line.text.trim().is_empty()).partition(|(at, _)| source.lines.contains(at));
        let own: Vec<[f32; 4]> = own.into_iter().map(|(_, line)| shown(line)).collect();
        let rows: Vec<[f32; 4]> = self.rows.iter().map(|row| [row.x(0), row.top, row.x(row.cells.len()), row.bottom]).collect();
        others
            .into_iter()
            .map(|(_, line)| shown(line))
            .any(|other| rows.iter().any(|row| lies_over(*row, other)) && !own.iter().any(|row| lies_over(*row, other)))
    }

    /// [`Self::runs_over`] for text that doesn't run level. Text that lies over other text already is meant to, as a watermark is.
    fn runs_over_beside(&self, info: &halopdf_render::PageInfo, turn: TextTurn, (source, lines): (&TextBlock, &[TextLine])) -> bool {
        let on_page = |at: Tilted| at.mapped(|[x, y]| info.user_to_view_f64(x, y));
        let line = |line: &TextLine| {
            let [origin, along, down] = [line.tilted().origin, line.tilted().along, line.tilted().down].map(|v| turn.to_page(v));
            on_page(Tilted { origin, along, down, size: line.tilted().size })
        };
        let (own, others): (Vec<_>, Vec<_>) =
            lines.iter().enumerate().filter(|(_, line)| !line.text.trim().is_empty()).partition(|(at, _)| source.lines.contains(at));
        let own: Vec<Tilted> = own.iter().map(|(_, l)| line(l)).collect();
        // By more than the little that rows set close do, which is little of the smaller of the two.
        let high = own.iter().map(|row| row.size[1]).fold(f64::INFINITY, f64::min);
        let letters = |at: Tilted| at.grown(-1.0, -0.35 * at.size[1].min(high));
        let others: Vec<Tilted> = others.iter().map(|(_, l)| letters(line(l))).collect();
        let over = |rows: &[Tilted]| others.iter().any(|other| other.size[0] > 0.0 && rows.iter().any(|row| row.overlaps(other)));
        let rows: Vec<Tilted> =
            self.rows.iter().map(|row| self.frame().part([row.x(0), row.top, row.x(row.cells.len()), row.bottom].map(f64::from))).collect();
        over(&rows) && !over(&own)
    }

    /// The parts of the rows that `range` covers: left, right, top, bottom. Letters at one height are one part.
    pub(super) fn pieces(&self, range: &Range<usize>) -> Vec<[f32; 4]> {
        let mut pieces: Vec<[f32; 4]> = Vec::new();
        for row in &self.rows {
            let (start, end) = (range.start.max(row.chars.start), range.end.min(row.chars.end));
            let of_row = pieces.len();
            for column in start.saturating_sub(row.chars.start)..end.saturating_sub(row.chars.start) {
                let Some([left, _, top, bottom]) = row.cells.get(column).copied() else { continue };
                let right = row.x(column + 1);
                match pieces.get_mut(of_row..).and_then(<[_]>::last_mut) {
                    Some(last) if (last[2] - top).abs() < 0.05 * (bottom - top) => last[1] = right,
                    _ => pieces.push([left, right, top, bottom]),
                }
            }
        }
        pieces
    }
}

/// Whether two rows of text cover each other by more than the little that rows set close do.
fn lies_over(a: [f32; 4], b: [f32; 4]) -> bool {
    let (width, height) = (a[2].min(b[2]) - a[0].max(b[0]), a[3].min(b[3]) - a[1].max(b[1]));
    width > 1.0 && height > (a[3] - a[1]).min(b[3] - b[1]) * 0.35
}

/// The set draft's rows. A row without text starts right after the break that ends the one before it.
fn rows_of(set: &SetText, draft: &str) -> Vec<ScanRow> {
    let starts: Vec<usize> = draft.char_indices().map(|(at, _)| at).collect();
    let mut rows: Vec<ScanRow> = Vec::with_capacity(set.rows.len());
    for (index, [top, bottom, left]) in set.rows.iter().enumerate() {
        let chars: Vec<_> = set.chars.iter().filter(|c| c.row == index).collect();
        let after = rows.last().map_or(0, |row| row.chars.end + 1).min(starts.len());
        let start = chars.first().map_or(after, |c| starts.partition_point(|at| *at < c.range.start));
        rows.push(ScanRow {
            chars: start..start + chars.len(),
            top: *top as f32,
            bottom: *bottom as f32,
            left: *left as f32,
            cells: chars.iter().map(|c| [c.rect[0], c.rect[2], c.rect[1], c.rect[3]].map(|v| v as f32)).collect(),
        });
    }
    rows
}

/// A set draft's picture over its page.
pub(super) struct Patch {
    pub(super) key: ScanKey,
    pub(super) placed: Arc<Placed>,
    /// The page's size in points.
    pub(super) size: [f32; 2],
    pub(super) shown: Option<Shown>,
}

/// A patch's picture in the store.
#[derive(Clone, Copy)]
pub(super) struct Shown {
    revision: Revision,
    texture: CachedTexture,
    at: Place,
    /// How the page was shown when it was drawn, and whether it was drawn like that.
    page: PagePicture,
    made_for_page: bool,
}

impl Shown {
    /// Puts the picture `image`, which goes `at` a place of `page`, in the store.
    pub(super) fn put(ctx: &egui::Context, key: ScanKey, revision: Revision, (image, at): (egui::ColorImage, Place), page: PagePicture) -> Self {
        Shown { revision, texture: store(ctx).put(ctx, key, revision, image), at, page, made_for_page: matches!(at, Place::Picture(..)) }
    }

    /// Whether the store still has it.
    pub(super) fn is_there(&self, ctx: &egui::Context, key: &ScanKey) -> bool {
        matches!(store(ctx).state(ctx, key, self.revision), TextureState::Ready(_))
    }
}

/// Where a patch's picture goes.
#[derive(Clone, Copy)]
pub(super) enum Place {
    /// Over these pixels of the page's own picture, which it was drawn like.
    Picture(PagePicture, Tile),
    /// In the page's 0..1 coordinates: left, top, right, bottom.
    Page([f32; 4]),
}

impl Patch {
    pub(super) fn new(key: ScanKey, placed: Arc<Placed>, size: [f32; 2]) -> Self {
        Patch { key, placed, size, shown: None }
    }

    /// Puts the picture of an applied draft in the store when it isn't there any more, or the page is shown otherwise.
    pub(super) fn upload(&mut self, ctx: &egui::Context, doc: &halopdf_engine::Document, page: PagePicture) {
        let revision = Revision::of(&(&self.placed.draft, page.scale.to_bits(), page.tile));
        let there = |shown: Shown| matches!(store(ctx).state(ctx, &self.key, shown.revision), TextureState::Ready(_));
        let as_is = |shown: &Shown| shown.page.pixels() == page.pixels() || !shown.made_for_page;
        if self.shown.is_some_and(|shown| as_is(&shown) && there(shown)) {
            return;
        }
        let made = self.placed.picture(self.size, doc.scan_drawer(self.key.1).as_ref(), page);
        self.shown = made.map(|(image, at)| Shown::put(ctx, self.key, revision, (image, at), page));
    }

    /// Where its picture goes with the page at `xf` on screen.
    fn place(&self, xf: &PageXform, pixels_per_point: f32) -> Option<(egui::TextureId, PageXform, [f32; 4])> {
        let Shown { texture, at, .. } = self.shown?;
        let (xf, at) = match at {
            Place::Picture(page, tile) => page.place(xf, pixels_per_point, tile),
            Place::Page(at) => (*xf, at),
        };
        Some((texture.id, xf, at))
    }

    pub(super) fn paint(&self, painter: &egui::Painter, xf: &PageXform) {
        if let Some((texture, xf, [left, top, right, bottom])) = self.place(xf, painter.pixels_per_point()) {
            xf.paint_image(painter, texture, left, top, right, bottom);
        }
    }

    /// Its picture on the page at `xf`.
    pub(super) fn shape(&self, xf: &PageXform, pixels_per_point: f32) -> Option<egui::Shape> {
        let (texture, xf, [left, top, right, bottom]) = self.place(xf, pixels_per_point)?;
        if xf.rot != 0 {
            return Some(egui::Shape::mesh(xf.image_mesh(texture, left, top, right, bottom)));
        }
        let rect = egui::Rect::from_min_max(xf.norm_to_screen(left, top), xf.norm_to_screen(right, bottom));
        let all = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
        Some(egui::Shape::image(texture, rect, all, egui::Color32::WHITE))
    }
}

/// What is known of the scan under the open phrase.
#[derive(Default)]
enum Reading {
    /// It isn't text over a scan, or its letters can't be made out.
    #[default]
    None,
    Pending(Receiver<ScanRead>),
    /// What is known, and where more is told once the rest of the page has been looked at.
    Ready(Arc<ScanText>, Option<Receiver<ScanRead>>),
}

/// The scan as the editor's pass sees it.
#[derive(Default)]
pub(super) struct OpenScan {
    /// The draft, set, or the last one that was, while the next is on its way.
    pub(super) placed: Option<Arc<Placed>>,
    /// The scan is still being read, or its first draft set.
    pub(super) waiting: bool,
    /// The scan can't be redrawn with the draft: it goes over a cover instead, as the applied edit will.
    pub(super) covers: bool,
    /// The scan can't be redrawn with the draft, and a cover would hide other text: it can't be had, and why.
    pub(super) refused: Option<&'static str>,
}

impl OpenScan {
    /// The page itself shows the draft, or will in a moment: no cover and no text go over it.
    pub(super) fn redraws(&self) -> bool {
        self.waiting || self.placed.is_some() || self.refused.is_some()
    }
}

/// Why the text of a scan stays as it is, in the user's language.
pub(super) fn why_unread(why: Unread) -> &'static str {
    match why {
        Unread::NoScan => tl!("This text isn't part of a scanned picture."),
        Unread::TooLong => tl!("This text is too long to be changed on the scan."),
        Unread::Curved => tl!("Text that runs round a curve can't be changed."),
        Unread::Unclear => tl!("The letters here can't be made out clearly enough to change them."),
        Unread::NoLetter => tl!("No font on this computer has a letter of the new text."),
    }
}

/// Why letters of a scan can't have another format.
pub(crate) fn format_stays() -> &'static str {
    tl!("Other text crosses this line of the scan, and in another format it would hide that.")
}

/// The engine's reason `why` for a scan to stay as it is, in the user's language.
pub(super) fn refusal(why: &str) -> Option<&'static str> {
    let unread = [Unread::NoScan, Unread::TooLong, Unread::Curved, Unread::Unclear, Unread::NoLetter];
    let read = unread.into_iter().find(|unread| unread.message() == why).map(why_unread);
    read.or_else(|| (why == halopdf_engine::SCAN_FORMAT_STAYS).then(format_stays))
}

/// A draft and its picture, set away from the interface.
struct Drafted {
    key: ScanKey,
    /// Which wish it is the answer to.
    turn: u64,
    text: String,
    placed: Option<Arc<Placed>>,
    picture: Option<(egui::ColorImage, Place)>,
    page: PagePicture,
}

/// What the page is to show: a draft, set by the reading at this address, and how the page is drawn when it is a change.
#[derive(Clone, PartialEq)]
struct Wish {
    text: String,
    reading: usize,
    page: Option<Pixels>,
}

/// The scan under the open phrase and its draft's picture, and the pictures of applied phrases whose page is still
/// being drawn again.
#[derive(Default)]
pub(super) struct ScanDraft {
    /// How the pictures of the pages under all this are drawn.
    pub(super) pages: AskedPictures,
    key: Option<ScanKey>,
    reading: Reading,
    /// What draws over the page of the open phrase.
    drawer: Option<Arc<ScanDrawer>>,
    /// The last draft set, and how (`None`: it can't be).
    set: Option<(String, Option<Arc<Placed>>)>,
    /// What is asked for, and how many times something was.
    wish: Option<Wish>,
    turn: u64,
    work: Latest<Drafted>,
    /// The text as it was when the scan could last be redrawn with it, and that draft.
    good: Option<(Typed, Arc<Placed>)>,
    /// Why what was typed didn't stay, and the text there is instead.
    told: Option<(&'static str, String)>,
    /// The open phrase's picture, once its text has changed.
    patch: Option<Patch>,
    settled: Vec<Patch>,
    /// Pictures to let go of at the next [`Self::prepare`].
    spent: Vec<ScanKey>,
    /// The page's size in points.
    size: [f32; 2],
    /// When the reading began, by the interface's clock.
    asked: f64,
    /// The draft of a paragraph that isn't over a scan.
    pub(super) letters: Letters,
}

/// How long a reading goes on, in seconds, before the user is told of it: most are done by then.
const TOLD_AFTER: f64 = 0.3;

impl ScanDraft {
    pub(super) fn pending(&self) -> bool {
        matches!(self.reading, Reading::Pending(_))
    }

    /// Whether the reading of the open phrase has gone on for long enough to be told of.
    pub(super) fn slow(&self, ctx: &egui::Context) -> bool {
        self.pending() && ctx.input(|i| i.time) - self.asked >= TOLD_AFTER
    }

    /// Whether applying `ed` has to wait for its scan: the engine would read it then, or set the draft, and hold up the interface.
    pub(super) fn holds(&self, ed: &LineEditor) -> bool {
        ed.over_scan() && plain(ed) && ed.text != ed.original && self.reads(ed) && (self.pending() || self.is_behind(ed))
    }

    /// Whether the draft of `ed` is still being set.
    fn is_behind(&self, ed: &LineEditor) -> bool {
        matches!(self.reading, Reading::Ready(..)) && self.set.as_ref().is_none_or(|(text, _)| *text != ed.text)
    }

    /// Whether the phrase of `ed` is the one read.
    fn reads(&self, ed: &LineEditor) -> bool {
        self.key.is_some_and(|(_, page, block)| (page, block) == (ed.page, ed.block))
    }

    /// The pass's step, before anything is painted: reads the scan under a phrase that opened, sets a draft that
    /// changed and brings its picture up to date.
    pub(super) fn prepare(&mut self, ctx: &egui::Context, doc: &halopdf_engine::Document, editor: Option<&LineEditor>, scale: f32) {
        for key in self.spent.drain(..).chain(self.letters.spent.drain(..)) {
            store(ctx).forget(ctx, &key);
        }
        let pages = self.pages.clone();
        self.letters.prepare(ctx, doc, editor, &|page| pages.of(page).unwrap_or_else(|| PagePicture::whole(scale)));
        for patch in &mut self.settled {
            let page = self.pages.of(patch.key.1).unwrap_or_else(|| PagePicture::whole(scale));
            patch.upload(ctx, doc, page);
        }
        let editor = editor.filter(|ed| ed.over_scan());
        let key = editor.map(|ed| (doc.edit_generation(), ed.page, ed.block));
        if self.key != key {
            if let Some(old) = self.close() {
                store(ctx).forget(ctx, &old);
            }
            self.key = key;
            if let Some((_, page, block)) = key
                && let Some(info) = doc.info.pages.get(page)
            {
                self.size = [info.width, info.height];
                self.asked = ctx.input(|i| i.time);
                self.reading = doc.scan_text_job(page, block).map_or(Reading::None, read);
                self.drawer = doc.scan_drawer(page).map(Arc::new);
            }
        }
        let (Some(ed), Some(key)) = (editor, key) else { return };
        self.listen(ctx);
        let Reading::Ready(reading, _) = &self.reading else { return };
        if !plain(ed) {
            return;
        }
        let page = self.pages.of(key.1).unwrap_or_else(|| PagePicture::whole(scale));
        let lost = self.patch.as_ref().and_then(|patch| patch.shown).is_some_and(|shown| !shown.is_there(ctx, &key));
        let wish = Wish { text: ed.text.clone(), reading: Arc::as_ptr(reading).addr(), page: (ed.text != ed.original).then_some(page.pixels()) };
        if self.wish.as_ref() == Some(&wish) && !lost {
            return;
        }
        self.turn += 1;
        // Only shown otherwise, it is set already.
        let same = |known: &Wish| known.text == wish.text && known.reading == wish.reading;
        let known = self.set.clone().filter(|(text, _)| self.wish.as_ref().is_some_and(same) && *text == wish.text).map(|(_, placed)| placed);
        let (reading, drawer, size, turn) = (Arc::clone(reading), self.drawer.clone(), self.size, self.turn);
        let (text, changed) = (wish.text.clone(), wish.page.is_some());
        self.wish = Some(wish);
        self.work.ask(ctx, move || {
            let placed = known.unwrap_or_else(|| Placed::of(&reading, &text));
            let picture = placed.as_ref().filter(|_| changed).and_then(|placed| placed.picture(size, drawer.as_deref(), page));
            Drafted { key, turn, text, placed, picture, page }
        });
        let done = self.work.hear_soon(ctx);
        self.take(ctx, done);
    }

    /// Takes the draft that was set since. The one before it stays on screen until then.
    fn take(&mut self, ctx: &egui::Context, done: Option<Drafted>) {
        if let Some(Drafted { key, turn, text, placed, picture, page }) = done.filter(|done| self.key == Some(done.key)) {
            match (&placed, picture) {
                (Some(placed), Some(picture)) => {
                    let shown = Some(Shown::put(ctx, key, Revision::new(turn), picture, page));
                    self.patch = Some(Patch { shown, ..Patch::new(key, Arc::clone(placed), self.size) });
                }
                // The text is as it was again.
                (Some(_), None) => self.spent.extend(self.patch.take().map(|patch| patch.key)),
                (None, _) => {}
            }
            self.set = Some((text, placed));
        }
        // One that broke off can't be set.
        if let Some(wish) = self.wish.as_ref().filter(|_| !self.work.is_busy())
            && self.set.as_ref().is_none_or(|(text, _)| *text != wish.text)
        {
            self.set = Some((wish.text.clone(), None));
        }
    }

    /// Hears what the reading has found so far, and which drafts have been set.
    pub(super) fn listen(&mut self, ctx: &egui::Context) {
        let done = self.work.hear(ctx);
        self.take(ctx, done);
        let wait = |ms: u64| ctx.request_repaint_after(std::time::Duration::from_millis(ms));
        self.reading = match std::mem::take(&mut self.reading) {
            Reading::Pending(answer) => match answer.try_recv() {
                Ok(Some(reading)) => {
                    wait(16);
                    Reading::Ready(reading, Some(answer))
                }
                Ok(None) | Err(TryRecvError::Disconnected) => Reading::None,
                Err(TryRecvError::Empty) => {
                    wait(16);
                    Reading::Pending(answer)
                }
            },
            Reading::Ready(known, Some(answer)) => match answer.try_recv() {
                // The draft is set anew with the letters found.
                Ok(Some(better)) => Reading::Ready(better, None),
                Ok(None) | Err(TryRecvError::Disconnected) => Reading::Ready(known, None),
                Err(TryRecvError::Empty) => {
                    wait(100);
                    Reading::Ready(known, Some(answer))
                }
            },
            other => other,
        };
    }

    /// Whether anything about the open text is still being worked out.
    pub(super) fn is_busy(&self) -> bool {
        self.pending() || self.work.is_busy() || self.letters.is_busy()
    }

    /// Before the pass of the editor `ed`: a text that the scan can't be redrawn with doesn't stay where it can't be typed over
    /// the scan either. The last one that it could be is there again, and the user is told why.
    pub(super) fn settle(&mut self, doc: &halopdf_engine::Document, ed: &mut LineEditor) {
        if !ed.over_scan() || !self.reads(ed) || !plain(ed) || self.pending() {
            return;
        }
        let known = self.set.as_ref().filter(|(text, _)| *text == ed.text).map(|(_, placed)| placed.clone());
        let why = match (&self.reading, known) {
            (Reading::Ready(..), None) => return,
            (Reading::Ready(..), Some(Some(placed))) => {
                self.good = Some((ed.typed(), placed));
                return;
            }
            (Reading::Ready(..), Some(None)) => Unread::NoLetter,
            _ => doc.scan_text_refusal(ed.page, ed.block).unwrap_or(Unread::Unclear),
        };
        if self.may_cover(doc, ed) {
            // It goes over a cover, not into the picture.
            self.spent.extend(self.patch.take().map(|patch| patch.key));
        } else if ed.text != ed.original {
            match self.good.clone() {
                Some((typed, placed)) => {
                    ed.take_back(typed);
                    self.set = Some((ed.text.clone(), Some(placed)));
                }
                None => {
                    ed.take_back_all();
                    self.set = None;
                }
            }
            self.wish = None;
            self.refuse(why_unread(why), ed);
        }
    }

    /// Whether `ed`, which the scan can't be redrawn with, goes over a cover: nothing crosses it, neither by the words that were
    /// recognized nor by the ink.
    fn may_cover(&self, doc: &halopdf_engine::Document, ed: &LineEditor) -> bool {
        let by_ink = match &self.reading {
            Reading::Ready(reading, _) => reading.is_plain(),
            _ => doc.scan_text_refusal(ed.page, ed.block).is_none(),
        };
        ed.alone && by_ink
    }

    /// What was typed isn't in the text of `ed`, for the reason `why`.
    pub(super) fn refuse(&mut self, why: &'static str, ed: &LineEditor) {
        self.told = Some((why, ed.text.clone()));
    }

    /// Why what was typed last isn't there, until something is.
    pub(super) fn refused(&self, ed: &LineEditor) -> Option<&'static str> {
        self.told.as_ref().filter(|(_, text)| *text == ed.text).map(|(why, _)| *why)
    }

    /// The scan for the editor `ed` in this pass.
    pub(super) fn open(&self, doc: &halopdf_engine::Document, ed: &LineEditor) -> OpenScan {
        let cannot = |why: &dyn Fn() -> &'static str| match self.may_cover(doc, ed) {
            true => OpenScan { covers: true, ..Default::default() },
            false => OpenScan { refused: Some(why()), ..Default::default() },
        };
        if !ed.over_scan() || !plain(ed) && ed.alone {
            return OpenScan::default();
        }
        if !plain(ed) {
            return OpenScan { refused: Some(format_stays()), ..Default::default() };
        }
        // An editor opened after the pass's [`Self::prepare`] has its scan read from the next one on.
        if !self.reads(ed) || self.pending() {
            return OpenScan { waiting: true, ..Default::default() };
        }
        if matches!(self.reading, Reading::None) {
            return cannot(&|| why_unread(doc.scan_text_refusal(ed.page, ed.block).unwrap_or(Unread::Unclear)));
        }
        match &self.set {
            Some((text, None)) if *text == ed.text => cannot(&|| why_unread(Unread::NoLetter)),
            Some((_, Some(placed))) => OpenScan { placed: Some(Arc::clone(placed)), ..Default::default() },
            _ => OpenScan { waiting: true, ..Default::default() },
        }
    }

    /// Whether the page needs nothing under the draft of `ed`: the scan is redrawn, or about to be.
    pub(super) fn stands_in(&self, ed: &LineEditor) -> bool {
        self.reads(ed) && plain(ed) && (self.pending() || self.patch.is_some() || self.is_behind(ed))
    }

    /// Forgets the open phrase. Returns its picture's key when it had one.
    fn close(&mut self) -> Option<ScanKey> {
        (self.key, self.reading, self.drawer, self.set, self.wish) = (None, Reading::None, None, None, None);
        (self.good, self.told) = (None, None);
        self.patch.take().map(|patch| patch.key)
    }

    /// An edit was applied. The open phrase's own keeps its picture up until its page is drawn again; the pictures of
    /// earlier ones stay through it too, and any other edit ends them all.
    pub(super) fn committed(&mut self, edit: &Edit) {
        match edit {
            Edit::EditTextBlock { page, block, .. } => self.letters.committed(*page, *block),
            _ => self.letters.committed(usize::MAX, usize::MAX),
        }
        let settled = match edit {
            Edit::EditTextBlock { page, block, text, style } => {
                let key = self.key.filter(|(_, p, b)| (p, b) == (page, block) && *style == BlockStyle::default());
                key.and_then(|key| Some((key, self.set.clone().filter(|(known, _)| known == text)?.1?)))
            }
            _ => {
                self.spent.extend(self.settled.drain(..).map(|patch| patch.key));
                None
            }
        };
        let old = self.patch.take();
        match settled {
            Some((key, placed)) => {
                let shown = old.and_then(|patch| patch.shown);
                self.settled.push(Patch { shown, ..Patch::new(key, placed, self.size) });
            }
            None => self.spent.extend(old.map(|patch| patch.key)),
        }
        self.close();
    }

    /// The raster of `page` is of the document as it is now.
    pub(super) fn page_received(&mut self, page: usize) {
        self.letters.page_received(page);
        self.spent.extend(self.settled.iter().map(|patch| patch.key).filter(|key| key.1 == page));
        self.settled.retain(|patch| patch.key.1 != page);
    }

    /// Paints the pictures of drafts on `page`.
    pub(super) fn paint(&self, painter: &egui::Painter, xf: &PageXform, page: usize, editor: Option<&LineEditor>) {
        self.letters.paint(painter, xf, page, editor);
        for patch in self.settled.iter().filter(|patch| patch.key.1 == page) {
            patch.paint(painter, xf);
        }
        if let Some(patch) = &self.patch
            && editor.is_some_and(|ed| ed.page == page && ed.text != ed.original && self.stands_in(ed))
        {
            patch.paint(painter, xf);
        }
    }

    #[cfg(test)]
    fn texture(&self) -> Option<egui::TextureId> {
        self.patch.as_ref().and_then(|patch| patch.shown).map(|shown| shown.texture.id)
    }
}

/// Runs the reading `job` away from the interface.
fn read(job: impl FnOnce(FirstRead<'_>) -> ScanRead + Send + 'static) -> Reading {
    let (send, answer) = channel();
    let started = std::thread::Builder::new().name("scan-text".into()).spawn(move || {
        // The editor may have closed meanwhile.
        let last = job(&mut |known| {
            let _ = send.send(Some(known));
        });
        let _ = send.send(last);
    });
    if started.is_ok() { Reading::Pending(answer) } else { Reading::None }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Pos2, pos2, vec2};
    use halopdf_engine::ocr::PlacedWord;

    type App = egui_kittest::Harness<'static, crate::HaloPdfApp>;

    const SIZE: [usize; 2] = [900, 300];
    const EM: f64 = 48.0;
    const BASE: f64 = 150.0;

    /// Whether `at` is in the ink of `contours`, by winding number.
    fn inside(contours: &[Vec<[f64; 2]>], at: [f64; 2]) -> bool {
        let edges = contours.iter().flat_map(|c| c.iter().zip(c.iter().cycle().skip(1)));
        let turns: i32 = edges
            .map(|(a, b)| {
                let side = (b[0] - a[0]) * (at[1] - a[1]) - (at[0] - a[0]) * (b[1] - a[1]);
                i32::from(a[1] <= at[1] && b[1] > at[1] && side > 0.0) - i32::from(a[1] > at[1] && b[1] <= at[1] && side < 0.0)
            })
            .sum();
        turns != 0
    }

    /// A picture of `words` in Inter, and the words as OCR places them on a page of one point per pixel.
    fn letters(words: &[&str]) -> (Vec<u8>, Vec<PlacedWord>) {
        let [w, h] = SIZE;
        let mut ink = vec![0u32; w * h];
        let mut placed = Vec::new();
        let mut pen = 60.0;
        for word in words {
            let from = pen;
            for c in word.chars() {
                let glyph = halopdf_fonts::glyph_at(halopdf_fonts::INTER_REGULAR, 0, &[], c).unwrap();
                let (x0, x1) = ((pen + (glyph.bbox[0] * EM)).floor() as usize, (pen + (glyph.bbox[2] * EM)).ceil() as usize);
                for y in (BASE - EM) as usize..(BASE + 0.4 * EM) as usize {
                    for x in x0..=x1 {
                        for sub in 0..16 {
                            let (sx, sy) = (x as f64 + f64::from(sub % 4) / 4.0 + 0.125, y as f64 + f64::from(sub / 4) / 4.0 + 0.125);
                            ink[y * w + x] += u32::from(inside(&glyph.contours, [(sx - pen) / EM, (BASE - sy) / EM]));
                        }
                    }
                }
                pen += glyph.width * EM;
            }
            let (high, low) = halopdf_ocr::ink_extent(word);
            placed.push(PlacedWord {
                text: (*word).into(),
                origin: [from, h as f64 - BASE + low * EM],
                across: [pen - from, 0.0],
                up: [0.0, (high - low) * EM],
                confidence: None,
                source: "ocrs".into(),
            });
            pen += 0.28 * EM;
        }
        let rgba = ink.iter().flat_map(|v| [(245 - v.min(&16) * 14) as u8; 3].into_iter().chain([255])).collect::<Vec<u8>>();
        (rgba, placed)
    }

    /// The middle of the word that [`slanted_letters`] turns, from the top left of the picture.
    const TURNED_AT: [f64; 2] = [600.0, 150.0];

    /// A picture of "Reading" and, climbing by `degrees`, "margins", with the two as OCR places them.
    fn slanted_letters(degrees: f64) -> (Vec<u8>, Vec<PlacedWord>) {
        let (mut rgba, mut words) = letters(&["Reading"]);
        let word = "margins";
        let (high, low) = halopdf_ocr::ink_extent(word);
        let glyphs: Vec<_> = word.chars().map(|c| halopdf_fonts::glyph_at(halopdf_fonts::INTER_REGULAR, 0, &[], c).unwrap()).collect();
        let long = glyphs.iter().map(|glyph| glyph.width * EM).sum::<f64>();
        let (sin, cos) = degrees.to_radians().sin_cos();
        let reach = (0.5 * long + 0.5 * EM) as i64;
        for (dx, dy) in (-reach..reach).flat_map(|x| (-reach..reach).map(move |y| (x, y))) {
            let inked = (0..16).filter(|sub| {
                let (x, y) = (dx as f64 + f64::from(sub % 4) / 4.0 + 0.125, dy as f64 + f64::from(sub / 4) / 4.0 + 0.125);
                // Along the word from its start, and up from its baseline.
                let (mut along, up) = (0.5 * long + x * cos - y * sin, -(x * sin + y * cos) + 0.5 * (high + low) * EM);
                glyphs.iter().any(|glyph| {
                    let on = (0.0..glyph.width * EM).contains(&along) && inside(&glyph.contours, [along / EM, up / EM]);
                    along -= glyph.width * EM;
                    on
                })
            });
            let (x, y) = (TURNED_AT[0] as i64 + dx, TURNED_AT[1] as i64 + dy);
            let inked = inked.count() as u8;
            if inked > 0 && (0..SIZE[0] as i64).contains(&x) && (0..SIZE[1] as i64).contains(&y) {
                let at = 4 * (y as usize * SIZE[0] + x as usize);
                rgba[at..at + 3].fill(245 - inked * 14);
            }
        }
        let turn = |[x, y]: [f64; 2]| [x * cos - y * sin, x * sin + y * cos];
        let (across, up) = (turn([long, 0.0]), turn([0.0, (high - low) * EM]));
        let middle = [TURNED_AT[0], SIZE[1] as f64 - TURNED_AT[1]];
        let origin = [0, 1].map(|i| middle[i] - 0.5 * (across[i] + up[i]));
        words.push(PlacedWord { text: word.into(), origin, across, up, confidence: None, source: "ocrs".into() });
        (rgba, words)
    }

    const PRINTED: [&str; 3] = ["Reading", "margins", "aside"];

    /// An app with the picture of [`PRINTED`] open as a scan, `placed` its recognized words, kept in `/scans/scan.pdf`.
    fn scanned(files: Arc<halopdf_host::ScriptedFiles>, placed: impl FnOnce(Vec<PlacedWord>) -> Vec<PlacedWord>) -> App {
        let (rgba, words) = letters(&PRINTED);
        scan_of(files, &rgba, placed(words))
    }

    /// An app with the picture `rgba` open as a scan with the recognized `words`, kept in `/scans/scan.pdf`.
    fn scan_of(files: Arc<halopdf_host::ScriptedFiles>, rgba: &[u8], words: Vec<PlacedWord>) -> App {
        let host = halopdf_host::Host::builder(halopdf_host::AppInfo { id: "halopdf", name: "HaloPDF", version: "0" }).files(files).build();
        let mut app = crate::HaloPdfApp::for_unit_tests_on(Arc::new(host));
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        let png = halopdf_engine::export::encode_png(SIZE[0] as u32, SIZE[1] as u32, rgba).unwrap();
        let bytes = app.session.create_from_images(&[("scan.png".into(), png)]).unwrap();
        let mut made = halopdf_engine::Session::new();
        let id = made.open("scan.pdf", None, bytes, None).unwrap();
        made.apply(id, Edit::AddOcrText { page: 0, words }).unwrap();
        let bytes = made.save_bytes(id).unwrap().to_vec();
        app.open_bytes(&egui::Context::default(), "scan.pdf", Some("/scans/scan.pdf".into()), bytes).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(vec2(1400.0, 900.0)).build_eframe(move |cc| {
            crate::HaloPdfApp::install_runtime(&cc.egui_ctx);
            app
        });
        h.run_steps(4);
        let ctx = h.ctx.clone();
        assert!(h.state_mut().execute(&ctx, "edit.edit_text"));
        h.run_steps(2);
        h
    }

    fn files() -> Arc<halopdf_host::ScriptedFiles> {
        Arc::new(halopdf_host::ScriptedFiles::new())
    }

    fn scan(h: &App) -> &ScanDraft {
        &h.state().views[0].session.text_background.scan
    }

    fn screen(h: &App, x: f32, y: f32) -> Pos2 {
        let r = h.state().views[0].page_screen_rect(0).unwrap();
        let k = r.width() / SIZE[0] as f32;
        pos2(r.left() + x * k, r.top() + y * k)
    }

    fn click(h: &mut App, at: Pos2) {
        h.hover_at(at);
        h.run_steps(2);
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
            h.run_steps(1);
        }
        h.run_steps(2);
    }

    /// Opens the phrase with a click at (`x`, `y`) of the picture.
    fn open_phrase(h: &mut App, x: f32, y: f32) {
        let at = screen(h, x, y);
        click(h, at);
        assert!(h.state().views[0].session.line_editor.is_some(), "the phrase opens");
    }

    /// Holds the reading of the phrase that is open back until the returned sender says how it ends.
    fn hold_reading(h: &mut App) -> std::sync::mpsc::Sender<ScanRead> {
        let (send, answer) = channel();
        h.state_mut().views[0].session.text_background.scan.reading = Reading::Pending(answer);
        send
    }

    /// What reading the open phrase gives, read here.
    fn read_now(h: &App) -> ScanRead {
        let view = &h.state().views[0];
        let ed = view.session.line_editor.as_ref().unwrap();
        h.state().session.get(view.id).unwrap().scan_text_job(ed.page, ed.block).unwrap()(&mut |_| ())
    }

    fn until_read(h: &mut App) {
        for _ in 0..3000 {
            if !scan(h).pending() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
            h.run_steps(1);
        }
        assert!(!scan(h).pending(), "the scan is read");
        h.run_steps(2);
    }

    fn typed(h: &mut App, text: &str) {
        for c in text.chars() {
            h.event(egui::Event::Text(c.into()));
            h.run_steps(1);
        }
    }

    /// The text of the page's first paragraph, as the document has it.
    fn on_page(h: &App) -> String {
        let doc = h.state().session.get(h.state().views[0].id).unwrap();
        doc.text_blocks(0).first().map(|block| block.text.clone()).unwrap_or_default()
    }

    /// The sides of the outlines of four corners that are drawn, on the page or round a row of it.
    fn frames(h: &App) -> Vec<[f32; 2]> {
        fn walk(shape: &egui::Shape, out: &mut Vec<[f32; 2]>) {
            match shape {
                egui::Shape::Vec(all) => all.iter().for_each(|shape| walk(shape, out)),
                egui::Shape::Path(path) if path.closed && path.points.len() == 4 => {
                    out.push([path.points[0].distance(path.points[1]), path.points[1].distance(path.points[2])]);
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        let page = h.state().views[0].page_screen_rect(0).unwrap();
        for clipped in h.output().shapes.iter().filter(|clipped| page.expand(1.0).contains_rect(clipped.clip_rect)) {
            walk(&clipped.shape, &mut out);
        }
        out
    }

    fn says(h: &App, note: &str) -> bool {
        use egui_kittest::kittest::Queryable;
        h.query_all_by_label(note).next().is_some()
    }

    const READING: &str = "Reading the scan…";
    const TYPED_OVER: &str = "This line can't be redrawn to match the scan. The new text will be typed over it.";

    /// Typing in a phrase of a scan shows the scan with the new text in it: a picture over the page, with the caret
    /// going along its letters.
    #[test]
    fn typing_over_a_scan_redraws_the_scan() {
        let mut h = scanned(files(), |words| words);
        let id = h.state().views[0].id;
        open_phrase(&mut h, 100.0, 135.0);
        until_read(&mut h);
        assert!(!says(&h, TYPED_OVER) && !says(&h, READING), "there is nothing to tell");
        assert!(matches!(scan(&h).reading, Reading::Ready(..)), "the letters are made out");
        assert!(scan(&h).set.as_ref().is_some_and(|(_, placed)| placed.is_some()), "the text as it is places the caret");
        assert_eq!(scan(&h).texture(), None, "and draws nothing");

        // Where the caret is, from the set draft's rows.
        let caret = |h: &App| {
            let offset = h.state().views[0].session.line_editor.as_ref().unwrap().selection.unwrap().caret;
            let placed = scan(h).set.as_ref().unwrap().1.clone().unwrap();
            let row = &placed.rows[placed.row_at(offset, None)];
            row.x(offset - row.chars.start)
        };
        let painted = |h: &App| {
            let texture = scan(h).texture().expect("the draft has its picture");
            h.output().shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Mesh(mesh) if mesh.texture_id == texture))
        };
        let mut before = caret(&h);
        for text in ["g", "a", "d"] {
            h.event(egui::Event::Text(text.into()));
            h.run_steps(3);
            let now = caret(&h);
            assert!(now > before, "typing {text:?} moves the caret from {before} to {now}");
            assert!(painted(&h), "the redrawn scan is on the page");
            before = now;
        }
        // Applied, the picture stays up until the page is drawn with it, and then goes.
        // One event a frame: a whole key press takes several, and the page can be drawn by its end.
        let modifiers = egui::Modifiers::COMMAND;
        h.event(egui::Event::ModifiersChanged(modifiers));
        h.run_steps(1);
        h.event(egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers });
        h.run_steps(1);
        assert!(h.state().views[0].session.line_editor.is_none(), "the text is applied");
        let kept = scan(&h).settled.iter().any(|patch| patch.shown.is_some());
        assert!(kept, "its picture outlives the editor");
        for _ in 0..500 {
            h.run_steps(1);
            if scan(&h).settled.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        h.run_steps(2);
        assert!(scan(&h).settled.is_empty() && scan(&h).spent.is_empty(), "the page has the text itself");
        let doc = h.state().session.get(id).unwrap();
        let block = &doc.text_blocks(0)[0];
        assert!(block.invisible && block.text.contains("gad"), "the text stays a layer over the scan: {:?}", block.text);
    }

    /// The page looks the same before and after a typed draft is applied, where it shows its whole picture, where it is so
    /// large that only the part in view is drawn, and in a turned view.
    #[test]
    fn applying_a_draft_changes_nothing_on_screen() {
        for (zoom, turn) in [("90", 0), ("330", 0), ("90", 270), ("330", 90)] {
            let mut h = scanned(files(), |words| words);
            let ctx = h.ctx.clone();
            h.state_mut().set_option(&ctx, "zoom", zoom).unwrap();
            h.state_mut().views[0].view.rotation = turn;
            h.run_steps(4);
            let place = |h: &App, x: f32, y: f32| {
                let view = &h.state().views[0];
                let placed = view.session.placed.iter().find(|p| p.page == 0).unwrap();
                PageXform::of(placed, turn, (SIZE[0] as f32, SIZE[1] as f32)).norm_to_screen(x / SIZE[0] as f32, y / SIZE[1] as f32)
            };
            let at = place(&h, 100.0, 135.0);
            click(&mut h, at);
            assert!(h.state().views[0].session.line_editor.is_some(), "{zoom}%, turned {turn}: the phrase opens at {at:?}");
            until_read(&mut h);
            typed(&mut h, "gad");
            let set = scan(&h).set.as_ref().and_then(|(_, placed)| placed.clone()).unwrap();
            let settle = |h: &mut App| {
                for _ in 0..25 {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                    h.run_steps(1);
                }
            };
            h.event(egui::Event::PointerGone);
            settle(&mut h);
            assert!(scan(&h).texture().is_some(), "{zoom}%, turned {turn}: the draft is drawn");
            let typing = h.render().unwrap();
            let modifiers = egui::Modifiers::COMMAND;
            h.event(egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers });
            settle(&mut h);
            assert!(h.state().views[0].session.line_editor.is_none() && scan(&h).settled.is_empty(), "the page has the text itself");
            let applied = h.render().unwrap();
            // The letters, without the caret among them and the frames round them.
            let mut compared = 0;
            let Picture::Scan(scan) = &set.picture else { panic!("the page is a scan") };
            for [left, top, right, bottom] in scan.chars.iter().map(|c| c.rect.map(|v| v as f32)) {
                let inset = 0.12 * (right - left);
                let area = egui::Rect::from_two_pos(place(&h, left + inset, top + 4.0), place(&h, right - inset, bottom - 4.0));
                let area = area.intersect(egui::Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 850.0)));
                for y in area.min.y.ceil() as u32..area.max.y.max(0.0) as u32 {
                    for x in area.min.x.ceil() as u32..area.max.x.max(0.0) as u32 {
                        let (a, b) = (typing.get_pixel(x, y).0, applied.get_pixel(x, y).0);
                        assert!(a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 2), "{zoom}%, turned {turn}: {a:?} became {b:?} at {x}, {y}");
                        compared += 1;
                    }
                }
            }
            assert!(compared > 2000, "{zoom}%, turned {turn}: only {compared} pixels are in view");
        }
    }

    /// Applying a phrase whose scan is still being read doesn't hold up the interface: the phrase stays open, says why,
    /// and is applied when the scan is read, looking as it does when applied later.
    #[test]
    fn a_phrase_left_before_its_scan_is_read_is_applied_when_it_is() {
        type Leave = fn(&mut App);
        let leave: [(&str, Leave); 2] = [
            ("a click on the page", |h| {
                let at = screen(h, 450.0, 280.0);
                click(h, at);
            }),
            ("the key", |h| {
                let modifiers = egui::Modifiers::COMMAND;
                h.event(egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers });
                h.run_steps(2);
            }),
        ];
        for (how, leave) in leave {
            let mut h = scanned(files(), |words| words);
            open_phrase(&mut h, 100.0, 135.0);
            let known = read_now(&h);
            let send = hold_reading(&mut h);
            typed(&mut h, "gad");
            leave(&mut h);
            assert!(h.state().views[0].session.line_editor.is_some(), "{how}: it stays open");
            assert!(says(&h, READING), "{how}: and says what it waits for");
            assert!(!on_page(&h).contains("gad"), "{how}: the document waits");
            send.send(known).unwrap();
            h.run_steps(4);
            assert!(h.state().views[0].session.line_editor.is_none(), "{how}: it is applied");
            assert!(on_page(&h).contains("gad"), "{how}: {}", on_page(&h));
            let doc = h.state().session.get(h.state().views[0].id).unwrap();
            assert!(doc.text_blocks(0)[0].invisible, "{how}: redrawn in the scan, not typed over it");
        }
    }

    /// A line can't be drawn into a scan yet: the buttons are off and say why, also to their keys.
    #[test]
    fn a_phrase_of_a_scan_takes_no_lines_and_says_why() {
        use egui_kittest::kittest::{NodeT as _, Queryable as _};
        let mut h = scanned(files(), |words| words);
        open_phrase(&mut h, 100.0, 135.0);
        until_read(&mut h);
        for name in ["Underline", "Strikethrough"] {
            let buttons: Vec<_> = h.query_all_by_role_and_label(egui::accesskit::Role::Button, name).collect();
            assert!(!buttons.is_empty() && buttons.iter().all(|button| button.accesskit_node().is_disabled()), "{name}");
        }
        let depth = |h: &App| h.state().session.docs()[0].undo_depth();
        let before = depth(&h);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::U);
        h.run_steps(4);
        assert!(says(&h, "Text on a scan can't be underlined or struck through yet"), "the key says why");
        assert_eq!(depth(&h), before);
    }

    /// A click elsewhere on the scan, which is a picture as large as the page, applies the phrase and does nothing else; nor does
    /// the next one select the picture, which is the page. A right-click still does.
    #[test]
    fn a_click_on_the_scan_leaves_the_phrase() {
        let mut h = scanned(files(), |words| words);
        open_phrase(&mut h, 100.0, 135.0);
        until_read(&mut h);
        typed(&mut h, "gad");
        let at = screen(&h, 450.0, 280.0);
        click(&mut h, at);
        assert!(on_page(&h).contains("gad"), "{}", on_page(&h));
        let session = &h.state().views[0].session;
        assert!(session.line_editor.is_none() && session.image_selection.is_none());
        click(&mut h, at);
        assert!(h.state().views[0].session.image_selection.is_none() && !says(&h, UNREAD), "there is nothing on the paper");
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: Default::default() });
            h.run_steps(2);
        }
        assert!(h.state().views[0].session.image_selection.is_some(), "for its menu");
    }

    const UNREAD: &str = "No text was recognized here.";

    /// A click on a word that wasn't recognized says so and selects nothing; its button has that part of the page read again.
    #[test]
    fn a_click_on_a_word_that_was_not_recognized_says_so() {
        use egui_kittest::kittest::Queryable;
        let mut h = scanned(files(), |mut words| {
            words.pop();
            words
        });
        let (over, beside) = (screen(&h, 560.0, 138.0), screen(&h, 450.0, 280.0));
        click(&mut h, over);
        assert!(says(&h, UNREAD) && h.state().views[0].session.image_selection.is_none() && h.state().views[0].session.line_editor.is_none());
        let unread = h.state().views[0].session.unread.expect("what was clicked");
        let [left, top, right, bottom] = unread.part((SIZE[0] as f32, SIZE[1] as f32));
        assert!((left, right) == (0.0, SIZE[0] as f32) && top < BASE as f32 - 40.0 && bottom > BASE as f32 + 10.0, "all of its row");
        // A click on the paper takes the note away.
        click(&mut h, beside);
        assert!(!says(&h, UNREAD));
        click(&mut h, over);
        h.get_by_label("Recognize this part again").click();
        h.run_steps(3);
        assert!(!says(&h, UNREAD), "it is being read, or the reason why not is told");
    }

    /// Save asked for while the scan is still being read is done once it is: the file has the new text. Meanwhile
    /// nothing is written.
    #[test]
    fn save_waits_for_the_scan_and_then_saves() {
        let path = std::path::Path::new("/scans/scan.pdf");
        let store = files();
        let mut h = scanned(store.clone(), |words| words);
        open_phrase(&mut h, 100.0, 135.0);
        let known = read_now(&h);
        let send = hold_reading(&mut h);
        typed(&mut h, "gad");
        let ctx = h.ctx.clone();
        h.state_mut().execute(&ctx, "file.save");
        h.state_mut().execute(&ctx, "file.save");
        h.run_steps(3);
        assert!(store.file(path).is_none(), "nothing is written yet");
        assert!(says(&h, READING));
        send.send(known).unwrap();
        h.run_steps(6);
        let saved = store.file(path).expect("the file is saved");
        let mut session = halopdf_engine::Session::new();
        let id = session.open("scan.pdf", None, Arc::new(saved), None).unwrap();
        assert!(session.get(id).unwrap().text_blocks(0)[0].text.contains("gad"));
        assert!(!h.state().session.get(h.state().views[0].id).unwrap().dirty);
        assert!(h.state().after_scan.is_empty());
    }

    /// Another tool taken in hand meanwhile is in hand once the phrase is applied; Escape drops the phrase and what
    /// waited for it.
    #[test]
    fn another_tool_waits_for_the_scan_and_escape_drops_what_waits() {
        let mut h = scanned(files(), |words| words);
        open_phrase(&mut h, 100.0, 135.0);
        let known = read_now(&h);
        let send = hold_reading(&mut h);
        typed(&mut h, "gad");
        let ctx = h.ctx.clone();
        assert!(h.state_mut().execute(&ctx, "view.hand_tool"));
        h.run_steps(3);
        assert_eq!(h.state().quick_tool, crate::QuickTool::EditText, "the text stays in its editor");
        send.send(known).unwrap();
        h.run_steps(4);
        assert_eq!(h.state().quick_tool, crate::QuickTool::Hand);
        assert!(on_page(&h).contains("gad"));

        let mut h = scanned(files(), |words| words);
        open_phrase(&mut h, 100.0, 135.0);
        let send = hold_reading(&mut h);
        typed(&mut h, "gad");
        let ctx = h.ctx.clone();
        h.state_mut().execute(&ctx, "file.save");
        h.run_steps(2);
        h.state_mut().views[0].session.line_editor = None;
        send.send(None).unwrap();
        h.run_steps(4);
        assert!(h.state().after_scan.is_empty() && !on_page(&h).contains("gad"));
    }

    const UNCLEAR: &str = "The letters here can't be made out clearly enough to change them.";

    /// A level line that nothing crosses is typed over where the scan can't be redrawn, and says so as soon as it opens: here its
    /// words were recognized where the picture has none.
    #[test]
    fn a_line_that_cannot_be_redrawn_says_so_when_it_opens() {
        let lower = |words: Vec<PlacedWord>| words.into_iter().map(|w| PlacedWord { origin: [w.origin[0], w.origin[1] - 100.0], ..w }).collect();
        let mut h = scanned(files(), lower);
        open_phrase(&mut h, 100.0, 235.0);
        until_read(&mut h);
        let text = h.state().views[0].session.line_editor.as_ref().unwrap().text.clone();
        assert!(says(&h, TYPED_OVER), "{text:?}");
        // The new text shows over its cover, as it will be applied.
        typed(&mut h, "gad");
        assert!(says(&h, TYPED_OVER) && scan(&h).texture().is_none());
    }

    /// Where a cover would hide other text, a line that the scan can't be redrawn with is there to select and copy, and what is
    /// typed is refused with the reason: nothing on the page changes, nor in the document.
    #[test]
    fn a_line_that_would_hide_others_takes_no_typing() {
        // Where the picture has nothing.
        let steep = |words: Vec<PlacedWord>| {
            let turn = |[x, y]: [f64; 2]| [x * 0.940 - y * 0.342, x * 0.342 + y * 0.940];
            let lower = |[x, y]: [f64; 2]| [x, y - 100.0];
            words.into_iter().map(|w| PlacedWord { across: turn(w.across), up: turn(w.up), origin: lower(w.origin), ..w }).collect::<Vec<_>>()
        };
        // The same level, with a word along a slant across them.
        let crossed = |words: Vec<PlacedWord>| {
            let mut words: Vec<_> = words.into_iter().map(|w| PlacedWord { origin: [w.origin[0], w.origin[1] - 100.0], ..w }).collect();
            let (long, high) = (words[0].across[0], words[0].up[1]);
            words.push(PlacedWord {
                text: "SPECIMEN".into(),
                origin: [160.0, 20.0],
                across: [0.8 * long, 0.6 * long],
                up: [-0.6 * high, 0.8 * high],
                confidence: None,
                source: "ocrs".into(),
            });
            words
        };
        type Place = fn(Vec<PlacedWord>) -> Vec<PlacedWord>;
        let cases: [(&str, Place, [f32; 2]); 2] = [("slanted", steep, [100.0, 221.0]), ("crossed", crossed, [80.0, 235.0])];
        for (case, place, [x, y]) in cases {
            let mut h = scanned(files(), place);
            let state = |h: &App| {
                let doc = &h.state().session.docs()[0];
                (doc.bytes.clone(), doc.undo_depth(), doc.edit_generation())
            };
            let before = state(&h);
            open_phrase(&mut h, x, y);
            until_read(&mut h);
            let text = h.state().views[0].session.line_editor.as_ref().unwrap().text.clone();
            let doc = &h.state().session.docs()[0];
            let why =
                (doc.may_be_typed_over(0, 0), doc.scan_text_refusal(0, 0), scan(&h).set.as_ref().map(|(text, set)| (text.clone(), set.is_some())));
            assert!(says(&h, UNCLEAR) && !says(&h, TYPED_OVER), "{case}: {text:?} says why: {why:?}");
            h.event(egui::Event::PointerGone);
            h.run_steps(3);
            let shown = h.render().unwrap();
            typed(&mut h, "gad");
            h.key_press(egui::Key::Backspace);
            h.event(egui::Event::Paste("pasted".into()));
            h.run_steps(3);
            let ed = h.state().views[0].session.line_editor.as_ref().unwrap();
            assert!(ed.text == text && !ed.has_changes(), "{case}: {:?}", ed.text);
            assert!(says(&h, UNCLEAR) && scan(&h).texture().is_none(), "{case}");
            // The words that are printed there: the note beside the line can have another tone, and a caret blinks in it.
            let (page, now) = (h.state().views[0].page_screen_rect(0).unwrap(), h.render().unwrap());
            let letters = egui::Rect::from_min_max(screen(&h, 60.0, 100.0), screen(&h, 560.0, 165.0)).intersect(page);
            let other = |x: u32, y: u32| shown.get_pixel(x, y) != now.get_pixel(x, y);
            let changed = (letters.min.y as u32..letters.max.y as u32)
                .flat_map(|y| (letters.min.x as u32..letters.max.x as u32).map(move |x| (x, y)))
                .filter(|(x, y)| other(*x, *y))
                .count();
            assert!(changed < 200, "{case}: {changed} pixels changed, which no caret has");
            // It can be selected, for Copy.
            h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            h.run_steps(2);
            let selected = h.state().views[0].session.line_editor.as_ref().and_then(|ed| ed.selection).unwrap();
            assert_eq!(selected.range(), 0..text.chars().count(), "{case}");
            let modifiers = egui::Modifiers::COMMAND;
            h.event(egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers });
            h.run_steps(4);
            assert!(state(&h) == before, "{case}: the document is as it was");
        }
    }

    /// In a line that a watermark crosses, a letter that can't be drawn in the picture doesn't stay. What was typed before it does,
    /// and typing goes on from there.
    #[test]
    fn a_letter_that_cannot_be_drawn_does_not_stay_in_a_crossed_line() {
        const NONE: &str = "No font on this computer has a letter of the new text.";
        let crossed = |mut words: Vec<PlacedWord>| {
            words.push(PlacedWord {
                text: "SPECIMEN".into(),
                origin: [160.0, 90.0],
                across: [160.0, 120.0],
                up: [-18.0, 24.0],
                confidence: None,
                source: "ocrs".into(),
            });
            words
        };
        let mut h = scanned(files(), crossed);
        open_phrase(&mut h, 80.0, 135.0);
        until_read(&mut h);
        let text = |h: &App| h.state().views[0].session.line_editor.as_ref().unwrap().text.clone();
        typed(&mut h, "g");
        h.run_steps(2);
        let good = text(&h);
        assert!(good.contains('g') && !says(&h, NONE) && scan(&h).texture().is_some(), "{good:?}");
        typed(&mut h, "\u{E123}");
        h.run_steps(3);
        assert_eq!(text(&h), good);
        assert!(says(&h, NONE) && scan(&h).texture().is_some(), "the last good picture stays");
        typed(&mut h, "a");
        h.run_steps(3);
        assert!(text(&h).contains("ga") && !says(&h, NONE), "{:?}", text(&h));
        let ctx = h.ctx.clone();
        h.state_mut().execute(&ctx, "edit.undo");
        h.run_steps(3);
        assert!(!text(&h).contains('\u{E123}'), "{:?}", text(&h));
    }

    /// The box round a line of a scan can end before its last letter does. A click on that letter opens the line all the same.
    #[test]
    fn a_click_on_the_last_letter_of_a_line_opens_it() {
        let short = |mut words: Vec<PlacedWord>| {
            let last = words.last_mut().unwrap();
            last.across[0] -= 14.0;
            words
        };
        let mut h = scanned(files(), short);
        let word = letters(&PRINTED).1.pop().unwrap();
        let end = (word.origin[0] + word.across[0] - 14.0) as f32;
        let k = h.state().views[0].page_screen_rect(0).unwrap().width() / SIZE[0] as f32;
        for past in [4.0, 6.0] {
            let at = screen(&h, end + past / k, 138.0);
            click(&mut h, at);
            assert!(h.state().views[0].session.line_editor.is_some(), "{past} pixels past the box");
            h.state_mut().views[0].session.line_editor = None;
            let away = screen(&h, 450.0, 280.0);
            h.hover_at(away);
            h.run_steps(3);
        }
    }

    /// The draft on screen can be some keys behind the text. Its letters and the caret go with those of the text that are the same.
    #[test]
    fn a_draft_some_keys_behind_has_its_letters_in_the_right_places() {
        let typed = Carried::between("one two", "one red two");
        assert_eq!([0, 4, 6, 8, 11].map(|at| typed.before(at)), [0, 4, 4, 4, 7], "what was typed is where it goes in");
        assert_eq!([0, 3, 4, 7].map(|at| typed.since(at)), [0, 3, 4, 11]);
        let gone = Carried::between("one red two", "one two");
        assert_eq!([4, 7].map(|at| gone.before(at)), [4, 11]);
        assert_eq!([5, 11].map(|at| gone.since(at)), [4, 7]);
        let same = Carried::between("one", "one");
        assert_eq!([0, 1, 3].map(|at| (same.before(at), same.since(at))), [(0, 0), (1, 1), (3, 3)]);
        for (was, now) in [("", "a"), ("a", ""), ("aaa", "aaaa"), ("ab", "ba")] {
            let carried = Carried::between(was, now);
            assert!((0..=now.len()).all(|at| carried.before(at) <= was.len()) && (0..=was.len()).all(|at| carried.since(at) <= now.len()));
        }
    }

    /// Words along a slant are redrawn along it, so nothing is said of typing over them.
    #[test]
    fn a_line_along_a_slant_is_redrawn_and_says_nothing() {
        let slanted = |words: Vec<PlacedWord>| {
            let turn = |[x, y]: [f64; 2]| [x * 0.996 - y * 0.087, x * 0.087 + y * 0.996];
            words.into_iter().map(|w| PlacedWord { across: turn(w.across), up: turn(w.up), ..w }).collect::<Vec<_>>()
        };
        let mut h = scanned(files(), slanted);
        open_phrase(&mut h, 100.0, 135.0);
        until_read(&mut h);
        assert!(!says(&h, TYPED_OVER));
        typed(&mut h, "gad");
        assert!(!says(&h, TYPED_OVER) && scan(&h).texture().is_some(), "the scan is redrawn");
    }

    /// Recognized words that run along a slant, up the page or upside down open where they are, with the caret among their letters,
    /// and are redrawn along it as they are typed in. What lies beside them in the upright box round them isn't theirs.
    #[test]
    fn slanted_recognized_words_open_where_they_are() {
        for degrees in [2.0_f64, 15.0, -35.0, 90.0, 180.0] {
            let (rgba, words) = slanted_letters(degrees);
            let (sin, cos) = degrees.to_radians().sin_cos();
            let long = words[1].across[0].hypot(words[1].across[1]);
            // `along` of the word's length from its middle, and `down` points below that.
            let spot = |along: f64, down: f64| {
                let [x, y] = [along * long, -down];
                [TURNED_AT[0] + x * cos - y * sin, TURNED_AT[1] - x * sin - y * cos].map(|v| v as f32)
            };
            let mut h = scan_of(files(), &rgba, words.clone());
            let mut carets = Vec::new();
            for along in [-0.3, 0.0, 0.3] {
                let [x, y] = spot(along, 0.0);
                open_phrase(&mut h, x, y);
                until_read(&mut h);
                let ed = h.state().views[0].session.line_editor.as_ref().unwrap();
                assert_eq!(ed.text, "margins", "{degrees}");
                let climbs = -f64::from(ed.slant.angle().to_degrees());
                assert!(((climbs - degrees + 180.0).rem_euclid(360.0) - 180.0).abs() < 0.5, "{degrees}: its frame climbs by {climbs}");
                carets.push(ed.selection.unwrap().caret);
            }
            assert!(carets.windows(2).all(|pair| pair[0] < pair[1]), "{degrees}: {carets:?}");
            // The frame is round its row, before and after letters are typed: no higher than the rows are apart.
            let k = h.state().views[0].page_screen_rect(0).unwrap().width() / SIZE[0] as f32;
            let highest = |h: &App| frames(h).into_iter().map(|[long, high]| long.min(high)).fold(0.0, f32::max) / k;
            assert!((30.0..80.0).contains(&highest(&h)), "{degrees}: {}", highest(&h));
            typed(&mut h, "i");
            h.run_steps(2);
            assert!(h.state().views[0].session.line_editor.as_ref().unwrap().text.matches('i').count() == 2, "{degrees}: it is typed");
            assert!(scan(&h).texture().is_some() && !says(&h, TYPED_OVER), "{degrees}: the scan is redrawn");
            assert!((30.0..80.0).contains(&highest(&h)), "{degrees}, typed in: {}", highest(&h));
            if degrees == -35.0 {
                let mut h = scan_of(files(), &rgba, words);
                let [x, y] = spot(0.3, -55.0);
                let at = screen(&h, x, y);
                click(&mut h, at);
                assert!(h.state().views[0].session.line_editor.is_none(), "beside the word");
            }
        }
    }

    /// A draft that is set along a slant has its rows in the coordinates of its frame.
    #[test]
    fn a_draft_along_a_slant_is_in_the_coordinates_of_its_frame() {
        let (sin, cos) = 30.0_f64.to_radians().sin_cos();
        let frame = Tilted { origin: [100.0, 50.0], along: [cos, sin], down: [-sin, cos], size: [40.0, 12.0] };
        let chars = (0..4).map(|at| {
            let x = 10.0 * at as f64;
            halopdf_engine::scan_text::SetChar { range: at..at + 1, row: 0, rect: [x, 0.0, x + 10.0, 12.0] }
        });
        let patch = halopdf_engine::scan_text::ScanPatch { width: 0, height: 0, rgb: Arc::from([]), matrix: [0.0; 6] };
        let set = SetText { patch, rect: [0.0; 4], words: Vec::new(), frame, chars: chars.collect(), rows: vec![[0.0, 12.0, 0.0]] };
        let rows = rows_of(&set, "abcd");
        let placed = Placed { draft: "abcd".into(), picture: Picture::Scan(Box::new(set)), rows };
        let (x, y) = placed.on_page(20.0, 6.0);
        let [on_x, on_y] = frame.point([20.0, 6.0]).map(|v| v as f32);
        assert!((x - on_x).abs() < 1e-3 && (y - on_y).abs() < 1e-3);
        let (own_x, own_y) = placed.own((x, y));
        assert!((own_x - 20.0).abs() < 1e-3 && (own_y - 6.0).abs() < 1e-3);
        assert_eq!((placed.rows[0].at(own_x), placed.bounds()), (2, [0.0, 0.0, 40.0, 12.0]));
    }

    /// Text of a scan that lies on its side doesn't open for typing, which would run its lines into each other: the page
    /// is turned first, with the buttons beside the text, which takes away the words recognized on their side.
    #[test]
    fn a_scan_on_its_side_is_turned_before_its_text_is_typed() {
        use egui_kittest::kittest::Queryable;
        const TURN: &str = "Turn the page upright first, then edit its text.";
        let down = |words: Vec<PlacedWord>| {
            let turn = |[x, y]: [f64; 2]| [y, -x];
            words.into_iter().take(1).map(|w| PlacedWord { across: turn(w.across), up: turn(w.up), origin: [100.0, 250.0], ..w }).collect::<Vec<_>>()
        };
        // As the recognizer places it: the box of the word on its side, as if its letters ran across it.
        let boxed = |words: Vec<PlacedWord>| {
            let place = |w: PlacedWord| PlacedWord { across: [w.up[1], 0.0], up: [0.0, w.across[0]], origin: [100.0, 50.0], ..w };
            words.into_iter().take(1).map(place).collect::<Vec<_>>()
        };
        let opened = |h: &App| h.state().views[0].session.line_editor.is_some();
        let page = |h: &App| h.state().session.get(h.state().views[0].id).unwrap().info.pages[0].rotation;
        type Place = fn(Vec<PlacedWord>) -> Vec<PlacedWord>;
        let cases: [(&str, Place, &str, u16); 3] =
            [("down", down, "Rotate page left", 270), ("down", down, "Rotate page right", 90), ("boxed", boxed, "Rotate page left", 270)];
        for (how, place, button, turned) in cases {
            let mut h = scanned(files(), place);
            let at = screen(&h, 115.0, 120.0);
            click(&mut h, at);
            assert!(!opened(&h) && says(&h, TURN), "{how}: it asks instead of opening");
            h.get_by_label(button).click();
            h.run_steps(3);
            assert_eq!(page(&h), turned, "{how}");
            assert!(!says(&h, TURN) && !on_page(&h).contains(PRINTED[0]), "{how}: the words are to be read again: {:?}", on_page(&h));
            // One step takes both back.
            let ctx = h.ctx.clone();
            h.state_mut().undo(&ctx);
            while page(&h) != 0 {
                h.state_mut().undo(&ctx);
            }
            assert!(on_page(&h).contains(PRINTED[0]), "{how}: {:?}", on_page(&h));
        }

        // Another tool takes the question away.
        let mut h = scanned(files(), down);
        let at = screen(&h, 115.0, 120.0);
        click(&mut h, at);
        let ctx = h.ctx.clone();
        assert!(h.state_mut().execute(&ctx, "view.select_tool"));
        h.run_steps(2);
        assert!(h.state_mut().execute(&ctx, "edit.edit_text"));
        h.run_steps(2);
        assert!(!opened(&h) && !says(&h, TURN));
    }

    /// A phrase that is redrawn says so when it runs over the words after it, as any paragraph does.
    #[test]
    fn a_redrawn_phrase_that_runs_over_other_text_says_so() {
        const OVER: &str = "This text runs over the text below or beside it.";
        // "aside" stands so far off that it is a phrase of its own.
        let apart = |mut words: Vec<PlacedWord>| {
            words[2].origin[0] += 90.0;
            words
        };
        let mut h = scanned(files(), apart);
        open_phrase(&mut h, 100.0, 135.0);
        until_read(&mut h);
        assert!(!says(&h, OVER));
        typed(&mut h, "g");
        assert!(!says(&h, OVER), "it still fits");
        typed(&mut h, "gadding margin");
        h.run_steps(2);
        assert!(scan(&h).texture().is_some(), "the scan is redrawn");
        assert!(says(&h, OVER));
    }

    /// On a page scanned askew the words' boxes are higher than their letters. The draft typed over such a line stays
    /// readable: its letters are as large as the words are wide, not as their boxes are high.
    #[test]
    fn a_draft_in_boxes_too_high_keeps_its_letters_apart() {
        for high in [1.0, 1.6, 2.2] {
            let mut h = scanned(files(), |words| {
                let turn = |[x, y]: [f64; 2]| [x * 0.996 - y * 0.087, x * 0.087 + y * 0.996];
                words.into_iter().map(|w| PlacedWord { across: turn(w.across), up: turn([0.0, high * w.up[1]]), ..w }).collect()
            });
            open_phrase(&mut h, 100.0, 135.0);
            typed(&mut h, "gad");
            let ed = h.state().views[0].session.line_editor.as_ref().unwrap();
            let galley = super::super::editor_galley(&h.ctx, ed, &Default::default(), &ed.text, 1.2, f32::INFINITY);
            let glyphs = galley.rows.iter().flat_map(|row| row.row.glyphs.windows(2));
            for pair in glyphs {
                let (step, wide) = (pair[1].pos.x - pair[0].pos.x, pair[0].advance_width);
                assert!(step > 0.7 * wide, "boxes {high} times as high: {:?} is {wide} wide and the next starts after {step}", pair[0].chr);
            }
        }
    }

    /// Vertical writing has boxes higher than wide as well, but lies no way: a turn wouldn't help, and typed in as it stands
    /// it could not be read, so a click says that it can't be edited. A page read earlier may be either, which the question
    /// about turning it says.
    #[test]
    fn vertical_writing_says_that_it_cannot_be_edited() {
        const TURN: &str = "Turn the page upright first, then edit its text.";
        const UNLESS: &str = "Turn the page upright first, then edit its text. If the text is written from top to bottom, it can't be edited yet.";
        const VERTICAL: &str = "Vertical text on a scan can't be edited yet. A text box can put new text over it.";
        let column = |words: Vec<PlacedWord>| {
            let place =
                |w: PlacedWord| PlacedWord {
                    text: "竖排的文字".into(), across: [w.up[1], 0.0], up: [0.0, w.across[0]], origin: [100.0, 50.0], ..w
                };
            words.into_iter().take(1).map(place).collect::<Vec<_>>()
        };
        for (known, says_so) in [(Some(true), VERTICAL), (Some(false), TURN), (None, UNLESS)] {
            let mut h = scanned(files(), column);
            h.state_mut().views[0].session.stacked = known.map(|stacked| (0, stacked)).into_iter().collect();
            let at = screen(&h, 115.0, 120.0);
            click(&mut h, at);
            assert!(h.state().views[0].session.line_editor.is_none(), "{known:?}: nothing opens");
            for text in [TURN, UNLESS, VERTICAL] {
                assert_eq!(says(&h, text), text == says_so, "{known:?}: {text}");
            }
            assert_eq!(on_page(&h), "竖排的文字", "{known:?}: the page is as it was");
        }
    }

    /// On a page scanned askew the caret is as high as the letter it stands at, and the selection climbs with the letters.
    #[test]
    fn the_caret_and_the_selection_of_a_slanted_row_follow_its_letters() {
        let placed = |step: f64| {
            let chars = (0..4).map(|at| {
                let (x, y) = (10.0 * at as f64, step * at as f64);
                halopdf_engine::scan_text::SetChar { range: at..at + 1, row: 0, rect: [x, y, x + 10.0, y + 12.0] }
            });
            let patch = halopdf_engine::scan_text::ScanPatch { width: 0, height: 0, rgb: Arc::from([]), matrix: [0.0; 6] };
            let set = SetText {
                patch,
                rect: [0.0; 4],
                words: Vec::new(),
                frame: Default::default(),
                chars: chars.collect(),
                rows: vec![[0.0, 12.0 + 3.0 * step, 0.0]],
            };
            let rows = rows_of(&set, "abcd");
            Placed { draft: "abcd".into(), picture: Picture::Scan(Box::new(set)), rows }
        };
        let (level, slanted) = (placed(0.0), placed(3.0));
        assert_eq!(slanted.rows[0].caret(0), [0.0, 12.0]);
        assert_eq!(slanted.rows[0].caret(4), [9.0, 21.0], "at the end, as high as the last letter");
        assert_eq!(slanted.pieces(&(1..3)), [[10.0, 20.0, 3.0, 15.0], [20.0, 30.0, 6.0, 18.0]]);
        assert_eq!(level.pieces(&(1..3)), [[10.0, 30.0, 0.0, 12.0]], "level letters are one part");
    }

    /// Rows with nothing in them, and a space that no row has, keep the offsets of the rows round them.
    #[test]
    fn rows_know_their_chars() {
        let cell =
            |at: usize, row: usize| halopdf_engine::scan_text::SetChar { range: at..at + 1, row, rect: [at as f64, 0.0, at as f64 + 1.0, 1.0] };
        let set = |draft: &str, chars: Vec<_>, rows: usize| {
            let patch = halopdf_engine::scan_text::ScanPatch { width: 0, height: 0, rgb: Arc::from([]), matrix: [0.0; 6] };
            let set = SetText {
                patch,
                rect: [0.0; 4],
                words: Vec::new(),
                frame: Default::default(),
                chars,
                rows: (0..rows).map(|r| [r as f64, r as f64 + 1.0, 0.0]).collect(),
            };
            let rows = rows_of(&set, draft);
            Placed { draft: draft.into(), picture: Picture::Scan(Box::new(set)), rows }
        };
        let gap = set("a\n\nb", vec![cell(0, 0), cell(3, 2)], 3);
        assert_eq!(gap.rows.iter().map(|r| r.chars.clone()).collect::<Vec<_>>(), [0..1, 2..2, 3..4]);
        assert_eq!([0, 1, 2, 3, 4].map(|at| gap.row_at(at, None)), [0, 0, 1, 2, 2]);
        let split = set("a b", vec![cell(0, 0), cell(2, 1)], 2);
        assert_eq!([0, 1, 2, 3, 9].map(|at| split.row_at(at, None)), [0, 0, 1, 1, 1]);
        assert_eq!(split.pieces(&(0..3)).len(), 2, "a piece a row");
        let none = set("", Vec::new(), 1);
        assert_eq!((none.rows[0].chars.clone(), none.rows[0].x(5)), (0..0, 0.0));
    }
}
