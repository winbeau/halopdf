//! The page beneath an inline text editor, with the source glyphs removed on a COS clone; and,
//! the same way, the page beneath a dragged added item or the marks an Update replaces.

use std::sync::{Arc, Mutex, OnceLock};

use halopdf_cos::Object;
use halopdf_edit::text::{DraftRow, TextEditLayout};
use halopdf_geom::Tilted;
use halopdf_render::{PageInfo, PageRenderer, RenderConfig, RenderPool, RenderRequest, RenderedPage, Tile};

use crate::level_text::Level;
use crate::{Document, TextTurn, guard};

pub struct TextEditPreview {
    page: usize,
    bytes: Arc<Vec<u8>>,
    config: RenderConfig,
}

impl TextEditPreview {
    pub fn renderer(&self) -> RenderPool {
        RenderPool::new(self.bytes.clone(), 1, self.config.clone())
    }

    pub fn render_background(&self, scale: f32) -> Result<RenderedPage, String> {
        render_one(&self.bytes, &self.config, self.page, scale)
    }
}

/// A paragraph as a draft of it will be on the page ([`Document::text_draft`]).
pub struct DraftPreview {
    /// How it lies: for text that doesn't run level on the page turned for it, as [`crate::LevelText`] is.
    pub layout: TextEditLayout,
    /// How its rows lie on the page as it is seen: points from its left and top. Text that runs level there has the page's own
    /// coordinates.
    pub frame: Tilted,
    /// Its rows from top to bottom in the coordinates of `frame`, so a row's `top` is less than its `bottom`. None where the
    /// letters can't be told apart.
    pub rows: Vec<DraftRow>,
    /// A page as large, with only the paragraph on it.
    bytes: Arc<Vec<u8>>,
    config: RenderConfig,
    size: [f32; 2],
}

impl DraftPreview {
    /// The most device pixels a picture may have on a side: a tile of the renderer.
    const MAX_DRAWN: f32 = 4096.0;

    /// The paragraph at `scale` (device pixels per point) on nothing, and which of the page's pixels these are: those it may
    /// show on that are inside `within`. Fast enough for every letter that is typed.
    pub fn draw(&self, scale: f32, within: Option<Tile>) -> Option<(Tile, RenderedPage)> {
        let [left, bottom, right, top] = self.layout.draft_rect.map(|r| r.map(|v| v as f32))?;
        let (wide, high) = (right - left, top - bottom);
        let ends = self.rows.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, row| {
            let ends = [row.left, row.cells.last().map_or(row.left, |cell| cell[1])].map(|v| v as f32);
            [b[0].min(ends[0]), b[1].min(row.top as f32), b[2].max(ends[1]), b[3].max(row.bottom as f32)]
        });
        // Letters reach over the box of their row a little.
        let over = 0.5 * high.min(wide).clamp(4.0, 40.0);
        let mut area = [ends[0] - over, ends[1] - over, ends[2] + over, ends[3] + over];
        if self.frame != Tilted::default() {
            area = self.frame.part(area.map(f64::from)).bounds().map(|v| v as f32);
        }
        let [mut x0, mut y0, mut x1, mut y1] =
            [area[0].max(0.0), area[1].max(0.0), area[2].min(self.size[0]), area[3].min(self.size[1])].map(|v| v * scale);
        if let Some(Tile { x, y, w, h }) = within {
            (x0, y0) = (x0.max(x as f32), y0.max(y as f32));
            (x1, y1) = (x1.min(x as f32 + w as f32), y1.min(y as f32 + h as f32));
        }
        let [x0, y0, x1, y1] = [x0.floor(), y0.floor(), x1.ceil(), y1.ceil()];
        if !((1.0..=Self::MAX_DRAWN).contains(&(x1 - x0)) && (1.0..=Self::MAX_DRAWN).contains(&(y1 - y0))) {
            return None;
        }
        let tile = Tile { x: x0 as u32, y: y0 as u32, w: (x1 - x0) as u32, h: (y1 - y0) as u32 };
        let request = RenderRequest { page: 0, tile: Some(tile), scale, ..Default::default() };
        let out = guard(|| PageRenderer::new(self.bytes.clone(), self.config.clone()).render(request)).ok()?;
        out.error.is_none().then_some((tile, out))
    }
}

/// Draws drafts of a scan's text as [`Document::draw_scan_draft`] does, away from the document. It can go to another thread.
pub struct ScanDrawer {
    size: [f32; 2],
    reading_colors: halopdf_render::ReadingColors,
    /// A blank page as large, opened for the first draft: such drafts are drawn over that, which is all there is to know of the page.
    blank: Mutex<Option<(crate::Session, crate::DocId)>>,
}

impl ScanDrawer {
    fn open(&self) -> Option<(crate::Session, crate::DocId)> {
        let page = halopdf_create::blank(f64::from(self.size[0]), f64::from(self.size[1]), 1).ok()?;
        let bytes = halopdf_cos::write_full(&page, &halopdf_cos::SaveOptions::default()).ok()?;
        let mut session = crate::Session::new();
        let id = session.open("", None, Arc::new(bytes), None).ok()?;
        session.set_reading_colors(id, self.reading_colors);
        Some((session, id))
    }

    pub fn draw(&self, set: &crate::scan_text::SetText, scale: f32, within: Option<Tile>) -> Option<(Tile, RenderedPage)> {
        guard(|| {
            let mut blank = self.blank.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if blank.is_none() {
                *blank = self.open();
            }
            let (session, id) = blank.as_ref()?;
            session.get(*id)?.draw_scan_draft(0, set, scale, within)
        })
        .ok()
        .flatten()
    }
}

/// Sets drafts of one paragraph of a document as it was when this was made. It can go to another thread, and turns the page of a
/// paragraph that doesn't run level once for all of them.
pub struct TextDrafter {
    cos: halopdf_cos::Document,
    page: usize,
    block: usize,
    own: Option<halopdf_edit::TextBlock>,
    info: PageInfo,
    config: RenderConfig,
    level: OnceLock<Option<Level>>,
}

impl TextDrafter {
    /// The page turned for the paragraph, when it doesn't run level.
    fn level(&self) -> Option<&Level> {
        self.level.get_or_init(|| Level::of(&self.cos, self.page, self.own.as_ref()?)).as_ref()
    }

    /// Whether the paragraph runs another way than level.
    fn is_turned(&self) -> bool {
        self.own.as_ref().is_some_and(|own| !TextTurn::of(&own.frame).is_none())
    }

    /// [`Document::text_edit_layout`].
    pub fn measure(&self, text: &str, style: &halopdf_edit::BlockStyle) -> Result<TextEditLayout, String> {
        guard(|| {
            // Text over a scan is measured that way too, though it is changed in its picture.
            if let Some(level) = self.level()
                && let Ok(layout) = halopdf_edit::text::text_edit_layout(&level.cos, self.page, level.block, text, &level.style(style))
            {
                return Ok(level.told(layout));
            }
            let layout = halopdf_edit::text::text_edit_layout(&self.cos, self.page, self.block, text, style).map_err(|e| e.to_string())?;
            // An upright box round slanted text isn't where it is on the page turned for it.
            Ok(if self.is_turned() { TextEditLayout { draft_rect: None, ..layout } } else { layout })
        })?
    }

    /// [`Document::text_draft`].
    pub fn draft(&self, text: &str, style: &halopdf_edit::BlockStyle) -> Result<DraftPreview, String> {
        guard(|| {
            let (info, page) = (&self.info, self.page);
            let turned = self.level().filter(|_| self.own.as_ref().is_some_and(|own| !own.invisible)).and_then(|level| {
                let mut draft = halopdf_edit::text::text_draft(&level.cos, page, level.block, text, &level.style(style)).ok()?;
                // It is drawn on a page that isn't turned.
                draft.content.drain(..=draft.content.windows(2).position(|op| op == b"cm")? + 1);
                draft.layout = level.told(draft.layout);
                Some((draft, level.turn))
            });
            let (draft, turn) = match turned {
                Some(turned) => turned,
                None => {
                    let draft = halopdf_edit::text::text_draft(&self.cos, page, self.block, text, style).map_err(|e| e.to_string())?;
                    (draft, TextTurn::default())
                }
            };
            let source = halopdf_model::page_at(&self.cos, page).ok_or("there is no such page")?;
            // A page of the same boxes, so that the paragraph is at the same pixels.
            let mut alone = halopdf_create::blank(100.0, 100.0, 1).map_err(|e| e.to_string())?;
            let resources = halopdf_organize::import_value(&mut alone, &draft.document, &Object::Dict(draft.resources)).map_err(|e| e.to_string())?;
            let content = alone.add(Object::Stream(halopdf_cos::Stream::flate(Default::default(), &draft.content)));
            let own = halopdf_model::page_at(&alone, 0).ok_or("the draft has no page")?.obj;
            alone
                .update_dict(own, |d| {
                    for key in [b"MediaBox".as_slice(), b"CropBox", b"Rotate", b"UserUnit"] {
                        if let Some(value) = source.dict.get(key) {
                            d.set(key.to_vec(), Object::clone(&self.cos.resolve(value)));
                        }
                    }
                    d.set(b"Resources".to_vec(), resources);
                    d.set(b"Contents".to_vec(), Object::Ref(content));
                })
                .map_err(|e| e.to_string())?;
            let bytes = Arc::new(halopdf_cos::write_full(&alone, &halopdf_cos::SaveOptions::default()).map_err(|e| e.to_string())?);
            let level = turn.is_none() && info.rotation % 360 == 0;
            let ([start, _, _, head], own) = (draft.layout.source_rect, turn.placed(draft.layout.source_rect));
            let on_page = own.mapped(|[x, y]| info.user_to_view_f64(x, y));
            let unit = on_page.size[0] / own.size[0].max(1e-9);
            let point = |x: f64, y: f64| if level { info.user_to_view_f64(x, y) } else { [(x - start) * unit, (head - y) * unit] };
            let seen = |row: DraftRow| {
                let [left, top] = point(row.left, row.top);
                let [_, bottom] = point(row.left, row.bottom);
                let cells = row.cells.iter().map(|cell| cell.map(|x| point(x, row.bottom)[0])).collect();
                DraftRow { cells, left, bottom, top, ..row }
            };
            let frame = if level { Tilted::default() } else { on_page };
            let rows = draft.rows.into_iter().map(seen).collect();
            Ok(DraftPreview { layout: draft.layout, frame, rows, bytes, config: self.config.clone(), size: [info.width, info.height] })
        })?
    }
}

/// A document's pages without its marks of one kind ([`Document::without_marks`]).
pub struct UnmarkedPages {
    bytes: Arc<Vec<u8>>,
    config: RenderConfig,
    /// Parsed on the first [`Self::render_page`], once (a copy that can't be parsed isn't tried
    /// again), and kept: parsing costs about as much as reading the document.
    parsed: Option<PageRenderer>,
    /// How many times it was parsed.
    #[cfg(test)]
    builds: u64,
}

impl UnmarkedPages {
    pub fn renderer(&self) -> RenderPool {
        RenderPool::new(self.bytes.clone(), 1, self.config.clone())
    }

    /// `page` at `scale`, on this thread.
    pub fn render_page(&mut self, page: usize, scale: f32) -> Result<RenderedPage, String> {
        if !scale.is_finite() || scale <= 0.0 {
            return Err("preview scale must be finite and positive".into());
        }
        if self.parsed.is_none() {
            self.parsed = Some(PageRenderer::new(self.bytes.clone(), self.config.clone()));
            #[cfg(test)]
            {
                self.builds += 1;
            }
        }
        let Some(renderer) = self.parsed.as_mut() else { return Err("the document could not be parsed".into()) };
        let out = guard(|| renderer.render(RenderRequest { page, scale, ..Default::default() }));
        let out = match out {
            Ok(out) => out,
            Err(e) => {
                // A panic may have left it half-way: parse afresh next time.
                self.parsed = None;
                return Err(e);
            }
        };
        if let Some(e) = &out.error {
            return Err(e.clone());
        }
        Ok(out)
    }

    /// How many times [`Self::render_page`] has parsed the document.
    #[cfg(test)]
    pub(crate) fn parser_builds(&self) -> u64 {
        self.builds
    }
}

/// `page` of `bytes` at `scale`, on this thread.
pub(crate) fn render_one(bytes: &Arc<Vec<u8>>, config: &RenderConfig, page: usize, scale: f32) -> Result<RenderedPage, String> {
    if !scale.is_finite() || scale <= 0.0 {
        return Err("preview scale must be finite and positive".into());
    }
    guard(|| {
        let mut renderer = PageRenderer::new(bytes.clone(), config.clone());
        let out = renderer.render(RenderRequest { page, scale, ..Default::default() });
        if let Some(e) = &out.error {
            return Err(e.clone());
        }
        Ok(out)
    })?
}

impl Document {
    /// Background for retyping an added text item, without changing its saved content.
    pub fn added_text_preview(&self, page: usize, index: usize) -> Result<TextEditPreview, String> {
        guard(|| {
            if !self.added().iter().filter(|a| a.page == page).nth(index).is_some_and(|a| matches!(a.content, crate::AddedContent::Text(_))) {
                return Err("the selected added item is not text".into());
            }
            let editor = self.editor.as_ref().ok_or("the document can't be read")?;
            let mut cos = editor.cos.clone();
            halopdf_edit::delete_content(&mut cos, page, index).map_err(|e| e.to_string())?;
            let bytes = Arc::new(halopdf_cos::write_incremental(&cos, &halopdf_cos::SaveOptions::default()).map_err(|e| e.to_string())?);
            Ok(TextEditPreview { page, bytes, config: self.config.clone() })
        })?
    }

    /// Measure a draft without changing bytes, dirty state, or undo history. The boxes of text that doesn't run level are those
    /// it has on the page turned for it, as [`crate::LevelText`] has.
    pub fn text_edit_layout(
        &self,
        page: usize,
        block: usize,
        text: &str,
        style: &halopdf_edit::BlockStyle,
    ) -> Result<halopdf_edit::text::TextEditLayout, String> {
        self.text_drafter(page, block)?.measure(text, style)
    }

    /// Paragraph `block` of `page` as the page will have it once `text`, formatted by `style`, is applied: where its letters go
    /// and how it looks. Changes nothing.
    pub fn text_draft(&self, page: usize, block: usize, text: &str, style: &halopdf_edit::BlockStyle) -> Result<DraftPreview, String> {
        self.text_drafter(page, block)?.draft(text, style)
    }

    /// What sets drafts of paragraph `block` of `page`, away from the document.
    pub fn text_drafter(&self, page: usize, block: usize) -> Result<TextDrafter, String> {
        let editor = self.editor.as_ref().ok_or("the document can't be read")?;
        let info = self.info.pages.get(page).ok_or("there is no such page")?.clone();
        let own = guard(|| editor.text_blocks(page).ok()?.get(block).cloned())?;
        let config = RenderConfig {
            reading_colors: self.config.reading_colors,
            system_fonts: self.config.system_fonts,
            transparent: true,
            ..RenderConfig::default()
        };
        Ok(TextDrafter { cos: editor.cos.clone(), page, block, own, info, config, level: OnceLock::new() })
    }

    /// What draws drafts over the scan of `page`, away from the document.
    pub fn scan_drawer(&self, page: usize) -> Option<ScanDrawer> {
        let size = self.info.pages.get(page).map(|page| [page.width, page.height])?;
        Some(ScanDrawer { size, reading_colors: self.config.reading_colors, blank: Mutex::new(None) })
    }

    /// Whether something is drawn close to `at`, a point of `page` as it is seen (points from its left and top), that is darker
    /// than the paper around it.
    pub fn shows_ink_at(&self, page: usize, at: [f32; 2]) -> bool {
        /// How large the part looked at is, in points either way, and how close the ink has to be.
        const AROUND: f32 = 16.0;
        const CLOSE: f32 = 5.0;
        const SCALE: f32 = 2.0;
        /// How much darker than paper, of 255: more than paper differs from itself where it was scanned.
        const DARKER: f32 = 28.0;
        let Some(info) = self.info.pages.get(page) else { return false };
        let ends = [[at[0], info.width], [at[1], info.height]].map(|[at, most]| {
            let [from, to] = [at - AROUND, at + AROUND].map(|v| v.clamp(0.0, most) * SCALE);
            [from.floor() as u32, to.ceil() as u32]
        });
        let [[x0, x1], [y0, y1]] = ends;
        if x1 <= x0 || y1 <= y0 {
            return false;
        }
        let tile = Tile { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
        let request = RenderRequest { page, tile: Some(tile), scale: SCALE, ..Default::default() };
        let Ok(drawn) = guard(|| PageRenderer::new(self.display.clone(), self.config.clone()).render(request)) else { return false };
        let light = |p: &[u8; 4]| 0.299 * f32::from(p[0]) + 0.587 * f32::from(p[1]) + 0.114 * f32::from(p[2]);
        let pixels: Vec<f32> = drawn.rgba.as_chunks::<4>().0.iter().map(light).collect();
        let mut sorted = pixels.clone();
        sorted.sort_by(f32::total_cmp);
        // Letters leave more of their surroundings light than dark.
        let Some(paper) = sorted.get(sorted.len() * 3 / 4) else { return false };
        let close = |i: usize| {
            let (x, y) = (i as u32 % drawn.width.max(1) + x0, i as u32 / drawn.width.max(1) + y0);
            (x as f32 / SCALE - at[0]).hypot(y as f32 / SCALE - at[1]) <= CLOSE
        };
        pixels.iter().enumerate().any(|(i, light)| paper - light > DARKER && close(i))
    }

    /// Embedded source faces for a text editor, bounded and validated as sfnt programs.
    /// This is read-only; no source font is installed or exported.
    pub fn text_editor_fonts(&self, page: usize) -> Vec<halopdf_edit::text::TextEditorFont> {
        self.editor.as_ref().and_then(|e| halopdf_edit::text::text_editor_fonts(&e.cos, page).ok()).unwrap_or_default()
    }

    /// Preparing the background never changes working bytes, dirty state or undo history.
    pub fn text_edit_preview(&self, page: usize, block: usize) -> Result<TextEditPreview, String> {
        self.text_edit_preview_job(page, block)?()
    }

    /// [`Self::text_edit_preview`] as a job for another thread.
    pub fn text_edit_preview_job(
        &self,
        page: usize,
        block: usize,
    ) -> Result<impl FnOnce() -> Result<TextEditPreview, String> + Send + 'static, String> {
        let (mut cos, config) = (self.editor.as_ref().ok_or("the document can't be read")?.cos.clone(), self.config.clone());
        Ok(move || {
            guard(|| {
                halopdf_edit::clear_block(&mut cos, page, block).map_err(|e| e.to_string())?;
                let bytes = Arc::new(halopdf_cos::write_incremental(&cos, &halopdf_cos::SaveOptions::default()).map_err(|e| e.to_string())?);
                Ok(TextEditPreview { page, bytes, config })
            })?
        })
    }

    /// The page beneath an added item while it is dragged: `index` counts the page's added
    /// items, as `Edit::DeleteContent` does. Read-only, like [`Self::text_edit_preview`].
    pub fn added_content_preview(&self, page: usize, index: usize) -> Result<TextEditPreview, String> {
        guard(|| {
            let editor = self.editor.as_ref().ok_or("the document can't be read")?;
            let mut cos = editor.cos.clone();
            halopdf_edit::delete_content(&mut cos, page, index).map_err(|e| e.to_string())?;
            let bytes = Arc::new(halopdf_cos::write_incremental(&cos, &halopdf_cos::SaveOptions::default()).map_err(|e| e.to_string())?);
            Ok(TextEditPreview { page, bytes, config: self.config.clone() })
        })?
    }

    /// The document without its marks of `kind`, on every page: what Update replaces them on, so
    /// its preview doesn't draw the new marks over the old ones (or tint the old background).
    /// Made once for all the pages a dialog steps through, as cloning and writing the document
    /// costs about a save. `None` when the document has none, and the thumbnails already are
    /// those pages. Read-only, like [`Self::text_edit_preview`].
    pub fn without_marks(&self, kind: crate::MarkKind) -> Result<Option<UnmarkedPages>, String> {
        if !self.marks().contains(&kind) {
            return Ok(None);
        }
        self.unmarked_by(false, |cos| {
            let n = halopdf_model::pages(cos).len();
            halopdf_edit::remove_marks(cos, &(0..n).collect::<Vec<_>>(), kind)
        })
    }

    /// The pages under the one header and footer recorded with `old`: without it and without what
    /// is drawn after it on its pages, with every other mark under it. Update of that header and
    /// footer puts the new one in its place (#5785), so its preview draws the draft on these and
    /// [`Self::over_header_footer`] over the draft. `None` when nothing records `old`. Read-only,
    /// like [`Self::without_marks`].
    pub fn without_header_footer(&self, old: &halopdf_edit::HeaderFooter) -> Result<Option<UnmarkedPages>, String> {
        if !self.marks().contains(&crate::MarkKind::HeaderFooter) {
            return Ok(None);
        }
        // A header and footer gone since the dialog read it removes nothing here: the thumbnail is the page.
        self.unmarked_by(false, |cos| halopdf_edit::under_header_footer(cos, old).or(Ok(0)))
    }

    /// What is drawn after the header and footer recorded with `old` on its pages, alone on
    /// transparent pages: what Update keeps over the one replacing it. `None` when nothing is.
    /// Read-only, like [`Self::without_marks`].
    pub fn over_header_footer(&self, old: &halopdf_edit::HeaderFooter) -> Result<Option<UnmarkedPages>, String> {
        if !self.marks().contains(&crate::MarkKind::HeaderFooter) {
            return Ok(None);
        }
        self.unmarked_by(true, |cos| halopdf_edit::over_header_footer(cos, old))
    }

    /// A copy of the document with `remove` applied, for the preview, on `transparent` pages:
    /// `None` when it removed nothing.
    fn unmarked_by(
        &self,
        transparent: bool,
        remove: impl FnOnce(&mut halopdf_cos::Document) -> Result<usize, halopdf_edit::EditError>,
    ) -> Result<Option<UnmarkedPages>, String> {
        guard(|| {
            let editor = self.editor.as_ref().ok_or("the document can't be read")?;
            let mut cos = editor.cos.clone();
            if remove(&mut cos).map_err(|e| e.to_string())? == 0 {
                return Ok(None);
            }
            let bytes = Arc::new(halopdf_cos::write_incremental(&cos, &halopdf_cos::SaveOptions::default()).map_err(|e| e.to_string())?);
            Ok(Some(UnmarkedPages {
                bytes,
                config: RenderConfig { transparent, ..self.config.clone() },
                parsed: None,
                #[cfg(test)]
                builds: 0,
            }))
        })?
    }

    /// Every page on a transparent sheet, as a mark placed behind the page content would find
    /// it: without the marks of `without` when it names a kind (what Update replaces), and with
    /// the white backdrops a background replaces taken away when `replace_backdrops`. Clear
    /// where a page paints nothing, so a preview can draw the mark over white paper and these
    /// pages over it. Read-only, like [`Self::text_edit_preview`].
    pub fn pages_on_glass(&self, without: Option<crate::MarkKind>, replace_backdrops: bool) -> Result<UnmarkedPages, String> {
        guard(|| {
            let editor = self.editor.as_ref().ok_or("the document can't be read")?;
            let mut cos = editor.cos.clone();
            let all: Vec<usize> = (0..halopdf_model::pages(&cos).len()).collect();
            if let Some(kind) = without {
                halopdf_edit::remove_marks(&mut cos, &all, kind).map_err(|e| e.to_string())?;
            }
            if replace_backdrops {
                // A background that paints nothing, added as OK adds one: the backdrops go the same way.
                let clear = halopdf_edit::Background { opacity: 0.0, replace_backdrop: true, ..Default::default() };
                halopdf_edit::add_background(&mut cos, &all, &clear, false).map_err(|e| e.to_string())?;
            }
            let bytes = Arc::new(halopdf_cos::write_incremental(&cos, &halopdf_cos::SaveOptions::default()).map_err(|e| e.to_string())?);
            Ok(UnmarkedPages {
                bytes,
                config: RenderConfig { transparent: true, ..self.config.clone() },
                parsed: None,
                #[cfg(test)]
                builds: 0,
            })
        })?
    }

    /// An added item alone, on a transparent page: what follows the pointer while it is dragged,
    /// so the page under its first place doesn't come along. Read-only, like
    /// [`Self::added_content_preview`].
    pub fn added_content_alone(&self, page: usize, index: usize) -> Result<TextEditPreview, String> {
        guard(|| {
            let editor = self.editor.as_ref().ok_or("the document can't be read")?;
            let mut cos = editor.cos.clone();
            halopdf_edit::isolate_content(&mut cos, page, index).map_err(|e| e.to_string())?;
            let bytes = Arc::new(halopdf_cos::write_incremental(&cos, &halopdf_cos::SaveOptions::default()).map_err(|e| e.to_string())?);
            Ok(TextEditPreview { page, bytes, config: RenderConfig { transparent: true, ..self.config.clone() } })
        })?
    }
}
