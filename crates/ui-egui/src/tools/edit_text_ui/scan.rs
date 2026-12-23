//! A phrase of a scanned page while it is typed in: the scan with the draft in it, set from the scan's own letters
//! ([`ScanText`]), and where the draft's characters are on the page. The phrase is read once, on a thread; until then
//! nothing is drawn over the page, and a phrase whose letters can't be made out is covered as before.

use std::ops::Range;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use craft::ui::primitives::textures::{CachedTexture, Revision, TextureState, TextureStore, TextureStoreOptions, reduce_image};
use halopdf_engine::scan_text::{FirstRead, ScanRead, ScanText, SetText};
use halopdf_engine::{BlockStyle, Edit};

use super::{LineEditor, PageXform};

/// The document generation, the page and the paragraph a scan was read for.
type ScanKey = (u64, usize, usize);

/// The store of the pictures that go over the scan: each lives from the first change of its phrase until the page is
/// drawn with it.
fn store(ctx: &egui::Context) -> TextureStore<ScanKey> {
    TextureStore::in_context(ctx, "pdf-scan-draft", TextureStoreOptions::pages())
}

/// Whether the draft changes nothing but the text, which is what a scan can be redrawn with.
fn plain(ed: &LineEditor) -> bool {
    ed.style() == BlockStyle::default()
}

fn over_scan(ed: &LineEditor) -> bool {
    ed.source.as_ref().is_some_and(|(block, _)| block.invisible)
}

/// A row of a set draft, in view space.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ScanRow {
    /// Its chars in the draft, without the line break or space it ends at.
    pub(super) chars: Range<usize>,
    pub(super) top: f32,
    pub(super) bottom: f32,
    /// Where its text starts.
    left: f32,
    /// The left and right of each of its chars.
    pub(super) cells: Vec<[f32; 2]>,
}

impl ScanRow {
    /// Where column `column` starts; the end of the text past the last one.
    pub(super) fn x(&self, column: usize) -> f32 {
        self.cells.get(column).map(|c| c[0]).or_else(|| self.cells.last().map(|c| c[1])).unwrap_or(self.left)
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

/// A draft set over the scan, with its rows by char offset.
#[derive(Debug)]
pub(super) struct Placed {
    draft: String,
    set: SetText,
    pub(super) rows: Vec<ScanRow>,
}

impl Placed {
    /// `draft` set in the scan's letters, or `None` when it can't be.
    pub(super) fn of(reading: &ScanText, draft: &str) -> Option<Arc<Placed>> {
        let set = reading.compose(draft)?;
        let rows = rows_of(&set, draft);
        (!rows.is_empty()).then(|| Arc::new(Placed { draft: draft.to_owned(), set, rows }))
    }

    /// The box round the rows, in view space: at least wide enough for a caret to be aimed at.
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

    /// The parts of the rows that `range` covers: left, right, top, bottom.
    pub(super) fn pieces(&self, range: &Range<usize>) -> Vec<[f32; 4]> {
        let covered = self.rows.iter().filter_map(|row| {
            let (start, end) = (range.start.max(row.chars.start), range.end.min(row.chars.end));
            (start < end).then(|| [row.x(start - row.chars.start), row.x(end - row.chars.start), row.top, row.bottom])
        });
        covered.collect()
    }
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
            cells: chars.iter().map(|c| [c.rect[0] as f32, c.rect[2] as f32]).collect(),
        });
    }
    rows
}

/// A set draft's picture over its page.
struct Patch {
    key: ScanKey,
    placed: Arc<Placed>,
    /// Where it goes, in the page's 0..1 coordinates.
    at: [f32; 4],
    shown: Option<(Revision, CachedTexture)>,
}

impl Patch {
    fn new(key: ScanKey, placed: Arc<Placed>, size: [f32; 2]) -> Self {
        let [left, top, right, bottom] = placed.set.rect.map(|v| v as f32);
        let [w, h] = size.map(|v| v.max(1.0));
        Patch { key, placed, at: [left / w, top / h, right / w, bottom / h], shown: None }
    }

    /// Puts the picture in the store when it isn't there, at about `scale` pixels per point: a scan has more pixels
    /// than the page shows, and the page's own raster averages them.
    fn upload(&mut self, ctx: &egui::Context, scale: f32) {
        let store = store(ctx);
        let (patch, rect) = (&self.placed.set.patch, self.placed.set.rect);
        let size = [patch.width as usize, patch.height as usize];
        let factor = (patch.width as f32 / ((rect[2] - rect[0]) as f32 * scale).max(1.0)).clamp(1.0, 64.0) as u32;
        let revision = Revision::of(&(&self.placed.draft, factor));
        if self.shown.is_some_and(|(r, _)| r == revision) && matches!(store.state(ctx, &self.key, revision), TextureState::Ready(_)) {
            return;
        }
        if size[0] * size[1] * 3 != patch.rgb.len() {
            return;
        }
        let image = egui::ColorImage::from_rgb(size, &patch.rgb);
        let image = if factor > 1 { reduce_image(&image, factor) } else { image };
        self.shown = Some((revision, store.put(ctx, self.key, revision, image)));
    }

    fn paint(&self, painter: &egui::Painter, xf: &PageXform) {
        let Some((_, texture)) = self.shown else { return };
        let [left, top, right, bottom] = self.at;
        xf.paint_image(painter, texture.id, left, top, right, bottom);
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
    /// What sets the draft, when it can be set at all.
    pub(super) reading: Option<Arc<ScanText>>,
    /// The draft, set.
    pub(super) placed: Option<Arc<Placed>>,
    /// The scan is still being read.
    pub(super) waiting: bool,
}

impl OpenScan {
    /// The page itself shows the draft, or will in a moment: no cover and no text go over it.
    pub(super) fn redraws(&self) -> bool {
        self.waiting || self.placed.is_some()
    }
}

/// The scan under the open phrase and its draft's picture, and the pictures of applied phrases whose page is still
/// being drawn again.
#[derive(Default)]
pub(super) struct ScanDraft {
    key: Option<ScanKey>,
    reading: Reading,
    /// The last draft set, and how (`None`: it can't be).
    set: Option<(String, Option<Arc<Placed>>)>,
    /// The open phrase's picture, once its text has changed.
    patch: Option<Patch>,
    settled: Vec<Patch>,
    /// Pictures to let go of at the next [`Self::prepare`].
    spent: Vec<ScanKey>,
    /// The page's size in points.
    size: [f32; 2],
}

impl ScanDraft {
    pub(super) fn pending(&self) -> bool {
        matches!(self.reading, Reading::Pending(_))
    }

    /// The pass's step, before anything is painted: reads the scan under a phrase that opened, sets a draft that
    /// changed and brings its picture up to date.
    pub(super) fn prepare(&mut self, ctx: &egui::Context, doc: &halopdf_engine::Document, editor: Option<&LineEditor>, scale: f32) {
        for key in self.spent.drain(..) {
            store(ctx).forget(ctx, &key);
        }
        for patch in &mut self.settled {
            patch.upload(ctx, scale);
        }
        let editor = editor.filter(|ed| over_scan(ed));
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
                self.reading = doc.scan_text_job(page, block).map_or(Reading::None, read);
            }
        }
        let (Some(ed), Some(key)) = (editor, key) else { return };
        self.listen(ctx);
        if !plain(ed) || ed.text == ed.original {
            return;
        }
        match self.placed(&ed.text) {
            Some(placed) => {
                let same = self.patch.as_ref().is_some_and(|patch| Arc::ptr_eq(&patch.placed, &placed));
                if !same {
                    // The texture on screen stays until the new picture takes its place.
                    let shown = self.patch.take().and_then(|patch| patch.shown);
                    self.patch = Some(Patch { shown, ..Patch::new(key, placed, self.size) });
                }
                if let Some(patch) = &mut self.patch {
                    patch.upload(ctx, scale);
                }
            }
            None => self.spent.extend(self.patch.take().map(|patch| patch.key)),
        }
    }

    /// Hears what the reading has found so far.
    fn listen(&mut self, ctx: &egui::Context) {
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
                Ok(Some(better)) => {
                    // The draft is set anew with the letters found.
                    if !Arc::ptr_eq(&known, &better) {
                        self.set = None;
                    }
                    Reading::Ready(better, None)
                }
                Ok(None) | Err(TryRecvError::Disconnected) => Reading::Ready(known, None),
                Err(TryRecvError::Empty) => {
                    wait(100);
                    Reading::Ready(known, Some(answer))
                }
            },
            other => other,
        };
    }

    /// `text` set over the scan; `None` when it can't be, or not yet.
    fn placed(&mut self, text: &str) -> Option<Arc<Placed>> {
        let Reading::Ready(reading, _) = &self.reading else { return None };
        if self.set.as_ref().is_none_or(|(known, _)| known != text) {
            self.set = Some((text.to_owned(), Placed::of(reading, text)));
        }
        self.set.as_ref().and_then(|(_, placed)| placed.clone())
    }

    /// The scan for the editor `ed` in this pass.
    pub(super) fn open(&mut self, ed: &LineEditor) -> OpenScan {
        if !over_scan(ed) || !plain(ed) {
            return OpenScan::default();
        }
        // An editor opened after the pass's [`Self::prepare`] has its scan read from the next one on.
        let known = self.key.is_some_and(|(_, page, block)| (page, block) == (ed.page, ed.block));
        if !known || self.pending() {
            return OpenScan { waiting: true, ..Default::default() };
        }
        let placed = self.placed(&ed.text);
        let Reading::Ready(reading, _) = &self.reading else { return OpenScan::default() };
        OpenScan { reading: Some(Arc::clone(reading)), placed, waiting: false }
    }

    /// The editor set `text` itself during its pass.
    pub(super) fn keep(&mut self, text: &str, placed: Option<Arc<Placed>>) {
        if self.set.as_ref().is_none_or(|(known, _)| known != text) {
            self.set = Some((text.to_owned(), placed));
        }
    }

    /// Whether the page needs nothing under the draft of `ed`: the scan is redrawn, or about to be.
    pub(super) fn stands_in(&self, ed: &LineEditor) -> bool {
        let ours = self.key.is_some_and(|(_, page, block)| (page, block) == (ed.page, ed.block));
        ours && plain(ed) && (self.pending() || self.patch.is_some())
    }

    /// Forgets the open phrase. Returns its picture's key when it had one.
    fn close(&mut self) -> Option<ScanKey> {
        self.key = None;
        self.reading = Reading::None;
        self.set = None;
        self.patch.take().map(|patch| patch.key)
    }

    /// An edit was applied. The open phrase's own keeps its picture up until its page is drawn again; the pictures of
    /// earlier ones stay through it too, and any other edit ends them all.
    pub(super) fn committed(&mut self, edit: &Edit) {
        let settled = match edit {
            Edit::EditTextBlock { page, block, text, style } => {
                let key = self.key.filter(|(_, p, b)| (p, b) == (page, block) && *style == BlockStyle::default());
                key.and_then(|key| Some((key, self.placed(text)?)))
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
        self.spent.extend(self.settled.iter().map(|patch| patch.key).filter(|key| key.1 == page));
        self.settled.retain(|patch| patch.key.1 != page);
    }

    /// Paints the pictures that go over the scan on `page`.
    pub(super) fn paint(&self, painter: &egui::Painter, xf: &PageXform, page: usize, editor: Option<&LineEditor>) {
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
        self.patch.as_ref().and_then(|patch| patch.shown).map(|(_, texture)| texture.id)
    }
}

/// Runs the reading `job` away from the interface.
#[cfg(not(target_arch = "wasm32"))]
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

/// Runs the reading `job`; there is no thread to run it on.
#[cfg(target_arch = "wasm32")]
fn read(job: impl FnOnce(FirstRead<'_>) -> ScanRead + Send + 'static) -> Reading {
    let (send, answer) = channel();
    let last = job(&mut |known| {
        let _ = send.send(Some(known));
    });
    let _ = send.send(last);
    Reading::Pending(answer)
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

    /// Typing in a phrase of a scan shows the scan with the new text in it: a picture over the page, with the caret
    /// going along its letters.
    #[test]
    fn typing_over_a_scan_redraws_the_scan() {
        let (rgba, words) = letters(&["Reading", "margins", "aside"]);
        let mut app = crate::HaloPdfApp::for_unit_tests();
        let png = halopdf_engine::export::encode_png(SIZE[0] as u32, SIZE[1] as u32, &rgba).unwrap();
        let bytes = app.session.create_from_images(&[("scan.png".into(), png)]).unwrap();
        app.open_bytes(&egui::Context::default(), "scan.pdf", None, bytes.as_ref().clone()).unwrap();
        let id = app.views[0].id;
        app.session.apply(id, Edit::AddOcrText { page: 0, words }).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(vec2(1400.0, 900.0)).build_eframe(move |cc| {
            crate::HaloPdfApp::install_runtime(&cc.egui_ctx);
            app
        });
        h.run_steps(4);
        let ctx = h.ctx.clone();
        assert!(h.state_mut().execute(&ctx, "edit.edit_text"));
        h.run_steps(2);
        let screen = |h: &App, x: f32, y: f32| -> Pos2 {
            let r = h.state().views[0].page_screen_rect(0).unwrap();
            let k = r.width() / SIZE[0] as f32;
            pos2(r.left() + x * k, r.top() + y * k)
        };
        let click = |h: &mut App, at: Pos2| {
            h.hover_at(at);
            h.run_steps(2);
            for pressed in [true, false] {
                h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
            }
            h.run_steps(2);
        };
        let at = screen(&h, 100.0, 135.0);
        click(&mut h, at);
        assert!(h.state().views[0].session.line_editor.is_some(), "the phrase opens");
        fn scan(h: &App) -> &ScanDraft {
            &h.state().views[0].session.text_background.scan
        }
        for _ in 0..3000 {
            if !scan(&h).pending() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
            h.run_steps(1);
        }
        assert!(matches!(scan(&h).reading, Reading::Ready(..)), "the letters are made out");
        h.run_steps(2);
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

    /// Rows with nothing in them, and a space that no row has, keep the offsets of the rows round them.
    #[test]
    fn rows_know_their_chars() {
        let cell =
            |at: usize, row: usize| halopdf_engine::scan_text::SetChar { range: at..at + 1, row, rect: [at as f64, 0.0, at as f64 + 1.0, 1.0] };
        let set = |draft: &str, chars: Vec<_>, rows: usize| {
            let patch = halopdf_engine::scan_text::ScanPatch { width: 0, height: 0, rgb: Arc::from([]), matrix: [0.0; 6] };
            let set = SetText { patch, rect: [0.0; 4], words: Vec::new(), chars, rows: (0..rows).map(|r| [r as f64, r as f64 + 1.0, 0.0]).collect() };
            let rows = rows_of(&set, draft);
            Placed { draft: draft.into(), set, rows }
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
