//! The sheet preview of the Print dialog: the laid-out sheet as `PrintSheet` rows, its pager and the page pictures it
//! asks `Thumbnails<PrintPage>` for.

use std::collections::HashMap;

use egui::{Pos2, Rect, Vec2, pos2, vec2};
use halopdf_engine::print::Sheet;
use halopdf_system_print::ui::{PrintSheet, SheetPage};
use halopdf_ui::patterns::form_dialogs::{PagerUnit, PanePager};
use halopdf_ui::primitives::{Priority, TextureState, ThumbRequest, ThumbSource, Thumbnails};
use halopdf_ui::runtime::env::Label;

use super::draft::{Handling, PrintDraft};
use super::preview_rasters;
use crate::canvas::pictures::PrintPage;

fn lbl(text: impl AsRef<str>) -> Label {
    Label::from(text.as_ref().to_owned())
}

/// What the layout of this pass says, for [`build`].
#[derive(Clone, Copy)]
pub(super) struct SheetInput<'a> {
    /// The draft; `d.sheet` is already clamped to `sheets`.
    pub d: &'a PrintDraft,
    /// The document's page sizes.
    pub sizes: &'a [(f64, f64)],
    /// The document's page labels.
    pub labels: &'a [String],
    /// The laid-out sheets.
    pub sheets: &'a [Sheet],
    /// The page box the preview drew last pass, in physical pixels; `None` before it is drawn.
    pub paper_px: Option<[u32; 2]>,
}

/// The preview for the sheet `d.sheet` of `sheets`, and the pager under it.
///
/// `why_not` is what stops the job when the dialog says it nowhere else: it stands in the sheet's place, as an empty
/// sheet does when the dialog says it beside the settings to blame. Pages on the shown sheet are asked for first, the
/// neighbours' after.
pub(super) fn build(
    input: SheetInput<'_>,
    why_not: Option<&str>,
    thumbs: &Thumbnails<PrintPage>,
    source: &dyn ThumbSource<PrintPage>,
    ctx: &egui::Context,
) -> (PrintSheet, Option<PanePager>) {
    let SheetInput { d, sizes: _, labels: _, sheets, paper_px: _ } = input;
    let count = sheets.len();
    let shown = if count == 0 { 0 } else { d.sheet + 1 };
    let pager = PanePager { shown, count, shown_label: None, back: d.sheet > 0, next: d.sheet + 1 < count, unit: PagerUnit::Sheet };
    let paper = vec2(d.paper_size().0 as f32, d.paper_size().1 as f32);
    let sheet = match (why_not, sheets.get(d.sheet)) {
        (Some(why), _) => PrintSheet::message(paper, lbl(why), Label::default()),
        (None, None) => PrintSheet::pages(paper, Vec::new(), Label::default()),
        (None, Some(shown)) => shown_sheet(input, shown, thumbs, source, ctx),
    };
    (sheet, Some(pager))
}

fn shown_sheet(
    input: SheetInput<'_>,
    shown: &Sheet,
    thumbs: &Thumbnails<PrintPage>,
    source: &dyn ThumbSource<PrintPage>,
    ctx: &egui::Context,
) -> PrintSheet {
    let SheetInput { d, sizes, labels, paper_px, .. } = input;
    let ppp = ctx.pixels_per_point();
    let on_sheet: Vec<usize> = shown.placed.iter().map(|p| p.page).collect();
    // The preview drew its page box in physical pixels; the rasters are sized from it in points.
    let pane = paper_px.map(|[w, h]| vec2(w as f32 / ppp, h as f32 / ppp));
    let rasters = preview_rasters(d, sizes, labels, ppp, ctx.input(|i| i.max_texture_side) as f32, pane);
    let mut states: HashMap<usize, TextureState> = HashMap::new();
    for (page, scale) in rasters {
        let Some(&size) = sizes.get(page) else { continue };
        let priority = if on_sheet.contains(&page) { Priority::VISIBLE } else { Priority::NEAR };
        let request = ThumbRequest::for_cell(size.0.max(size.1) as f32 * scale / ppp, ppp);
        let state = thumbs.state(ctx, source, &PrintPage { page, grayscale: d.grayscale }, &request, priority);
        states.entry(page).or_insert(state);
    }

    // Sheet space runs up from the bottom-left corner; paper points run down from the top-left.
    let height = shown.size.1;
    let to_paper = |x: f64, y: f64| -> Pos2 { pos2(x as f32, (height - y) as f32) };
    let pages = shown
        .placed
        .iter()
        .filter_map(|pl| {
            let &(dw, dh) = sizes.get(pl.page)?;
            if !(dw > 0.0 && dh > 0.0) {
                return None;
            }
            let [x0, y0, x1, y1] = pl.clip;
            // The picture's top-left, top-right, bottom-right and bottom-left, turned with the placement.
            let corners = [(x0, y1), (x1, y1), (x1, y0), (x0, y0)].map(|(x, y)| {
                let (sx, sy) = pl.matrix.apply(x, y);
                to_paper(sx, sy)
            });
            let mut page = SheetPage::new(corners, (pl.page + 1).to_string());
            if let Some(texture) = states.get(&pl.page).and_then(TextureState::shown) {
                // Texture y runs down from the page top.
                let uv = Rect::from_min_max(pos2((x0 / dw) as f32, (1.0 - y1 / dh) as f32), pos2((x1 / dw) as f32, (1.0 - y0 / dh) as f32));
                page = page.picture(texture.id, uv);
            }
            Some(page)
        })
        .collect();

    let paper = Vec2::new(shown.size.0 as f32, shown.size.1 as f32);
    let (w, h) = shown.size;
    let dims = d.units.size(w, h);
    let paper_name = d.paper_name();
    let paper_label = tl!(paper_name.as_str());
    let size_summary = if paper_label.is_empty() || paper_label.contains('(') { dims } else { format!("{paper_label} ({dims})") };
    let readout = if d.handling == Handling::Size
        && let Some(p) = shown.placed.first()
    {
        let scale = p.matrix.0[0].hypot(p.matrix.0[1]) * 100.0;
        lbl(format!("{size_summary} · {scale:.0}%"))
    } else {
        lbl(size_summary)
    };
    let borders = shown.borders.iter().map(|b| Rect::from_two_pos(to_paper(b[0], b[1]), to_paper(b[2], b[3]))).collect();
    let cuts = shown.lines.iter().map(|l| [to_paper(l[0], l[1]), to_paper(l[2], l[3])]).collect();
    PrintSheet::pages(paper, pages, readout).borders(borders).cuts(cuts)
}
